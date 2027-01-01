use super::*;
impl Content<'_> {
    pub(super) fn driving(&self, r: &Value, a: &Value) -> Option<View> {
        let mut v = View::default();
        let demo = a["demo"] == true;
        let l = |ru, en| self.lang(ru, en);
        let mph = self.scene.units["speed"] == "mph";
        let speed = |x: Option<f64>| fmt(x.map(|n| if mph { n / 1.609344 } else { n }), 0);
        let distance = |x: f64| match pos(&r["trackLengthM"]) {
            Some(m) => format!("{:+.0} m", x * m),
            None => format!("{:+.2}%", x * 100.),
        };
        let zones = list(&a["zones"]);
        let reference = list(&a["reference"]);
        let marker = || -> Option<f64> {
            if !demo
                && (r["trackName"].as_str()?.is_empty() || self.opts["circuit"] != r["trackName"])
            {
                return None;
            }
            Some(self.n("mark") / 100.)
        };
        match self.key {
            "delta-trace" => {
                let d = list(&a["delta"]);
                let last = d.iter().rev().find_map(num)?;
                v.curve(d.iter().map(num).collect(), delta(last));
                v.add(l("Дельта", "Delta"), timing(last), delta(last));
            }
            "assist-trace" => {
                for (i, (tag, c)) in [("TC", MINT), ("ABS", WARN)].iter().enumerate() {
                    let events = list(&a["assist"][i]);
                    for interval in events {
                        v.bars.push((
                            num(&interval[0])? as f32 / 10000.,
                            num(&interval[1])? as f32 / 10000.,
                            i,
                            *c,
                        ));
                    }
                    let received = if i == 0 {
                        self.data.tc_active
                    } else {
                        self.data.abs_active
                    };
                    v.add(
                        *tag,
                        if received.is_some() || !events.is_empty() {
                            events.len().to_string()
                        } else {
                            "—".to_string()
                        },
                        *c,
                    );
                }
            }
            "brake-point" => {
                for (i, (now, best)) in zones.iter().zip(reference).enumerate().rev() {
                    if let Some((x, y)) = num(&now["brake"])
                        .zip(num(&best["brake"]))
                        .filter(|(x, y)| (x - y).abs() < 0.015)
                    {
                        v.add(
                            format!("S{} · {:.1}%", i + 1, 100. * x),
                            distance(x - y),
                            if x < y { BLUE } else { WARN },
                        );
                    }
                }
            }
            "brake-release" => {
                let samples = list(&a["release"]);
                let time = num(&samples.last()?[0])? - num(&samples.first()?[0])?;
                v.curve(samples.iter().map(|x| num(&x[1])).collect(), RED);
                v.curve(
                    samples.iter().map(|x| num(&x[2]).map(f64::abs)).collect(),
                    BLUE,
                );
                v.add(
                    l("Тормоз / руль", "Brake / steer"),
                    format!("{time:.0} ms"),
                    self.ink,
                );
            }
            "throttle-exit" => {
                for (i, z) in zones.iter().enumerate().rev() {
                    if let Some(time) = num(&z["full"]) {
                        let base = reference.get(i).and_then(|b| num(&b["full"]));
                        v.add(
                            format!("S{} · ↓{}", i + 1, z["lifts"]),
                            format!(
                                "{:.2} / {} s",
                                time / 1000.,
                                fmt(base.map(|b| b / 1000.), 2)
                            ),
                            self.accent,
                        );
                    }
                }
            }
            "pedal-transition" => {
                let t = pos(&a["pedals"][2])?;
                for (i, (tag, c)) in [(l("Накат", "Coast"), BLUE), (l("Вместе", "Overlap"), WARN)]
                    .iter()
                    .enumerate()
                {
                    let ms = num(&a["pedals"][i])?;
                    v.add(
                        *tag,
                        format!("{:.2}s · {:.0}%", ms / 1000., 100. * ms / t),
                        *c,
                    );
                }
                for span in list(&a["transitions"]) {
                    if pos(&span[2])? >= 70. {
                        let x = num(&span[1])? as f32 / 20.;
                        let i = usize::from(span[0] == 2);
                        v.bars.push((x, x + 0.048, i, [BLUE, WARN][i]));
                    }
                }
            }
            "shift-log" => {
                let time = list(&a["rpms"])
                    .iter()
                    .filter(|x| num(&x[0]).is_some_and(|r| r >= self.n("rpmTarget")))
                    .filter_map(|x| num(&x[1]))
                    .sum::<f64>();
                if !list(&a["rpms"]).is_empty() {
                    v.add(
                        format!("≥ {} rpm", self.n("rpmTarget")),
                        format!("{:.2} s", time / 1000.),
                        WARN,
                    );
                }
                for x in list(&a["shifts"]).iter().rev().take(4) {
                    v.add(
                        format!("↑ {}", x[0]),
                        format!("{} → {}", x[1], x[2]),
                        self.ink,
                    );
                }
            }
            "steering-corrections" => {
                let mut corrections: Vec<_> = zones
                    .iter()
                    .enumerate()
                    .filter_map(|(i, x)| Some((pos(&x["corrections"])? as u32, i)))
                    .collect();
                corrections.sort_by_key(|x| std::cmp::Reverse(x.0));
                for (n, i) in corrections.into_iter().take(5) {
                    v.add(
                        format!("S{} · {}–{}%", i + 1, i * 5, i * 5 + 5),
                        n.to_string(),
                        self.accent,
                    );
                }
            }
            "pit-entry" | "corner-notes" => {
                let mark = marker()?;
                let remaining = (mark - self.num("progress")?).rem_euclid(1.);
                if self.key == "pit-entry" {
                    let excess = self.num("speedKmh")? - self.n("speed");
                    v.add("PIT", format!("≈ {}", distance(remaining)), self.ink);
                    v.add(
                        format!("{} km/h", self.n("speed")),
                        format!("{excess:+.0} km/h"),
                        delta(excess),
                    );
                } else {
                    let direction = if self.option("right") == true {
                        "→"
                    } else {
                        "←"
                    };
                    let name =
                        self.opts["corner"]
                            .as_str()
                            .unwrap_or(if demo { "T 12" } else { "T" });
                    v.add(
                        format!("{direction} {name}"),
                        distance(remaining),
                        self.accent,
                    );
                    if let Some(note) = self.opts["note"]
                        .as_str()
                        .or_else(|| demo.then_some(l("Поздний апекс", "Late apex")))
                    {
                        v.add(l("Заметка", "Note"), note, self.ink);
                    }
                }
            }
            "time-loss" => {
                let mut losses: Vec<_> = zones
                    .iter()
                    .zip(reference)
                    .enumerate()
                    .filter_map(|(i, (now, best))| {
                        let loss = pos(&now["duration"])? - pos(&best["duration"])?;
                        (loss > 0.).then_some((loss, i))
                    })
                    .collect();
                losses.sort_by(|x, y| y.0.total_cmp(&x.0));
                for (n, i) in losses.into_iter().take(3) {
                    v.add(
                        format!("S{} · {}–{}%", i + 1, i * 5, i * 5 + 5),
                        timing(n),
                        RED,
                    );
                }
            }
            "racing-line" => {
                let z = self.n("zone").max(1.) as usize - 1;
                let mut ends = vec![];
                for (key, col) in [("refLine", BLUE), ("line", self.accent)] {
                    let points: Vec<_> = list(&a[key])
                        .iter()
                        .filter_map(|pt| {
                            let k = pt[0].as_u64()? as usize;
                            (k / 20 == z).then_some((k, num(&pt[1])? as f32, num(&pt[2])? as f32))
                        })
                        .collect();
                    if points.len() < 12 || points.windows(2).any(|p| p[1].0 != p[0].0 + 1) {
                        return None;
                    }
                    ends.push(*points.last()?);
                    v.paths
                        .push((points.iter().map(|&(_, x, y)| Some((x, y))).collect(), col));
                }
                if ends[0].0 != ends[1].0 {
                    return None;
                }
                let d = (ends[0].1 - ends[1].1).hypot(ends[0].2 - ends[1].2);
                v.add(
                    format!("S{} · {}", z + 1, l("Выход", "Exit")),
                    format!("{d:.1} m"),
                    self.accent,
                );
            }
            "corner-speed" => {
                let z = self.n("zone").max(1.) as usize - 1;
                let now = zones.get(z)?;
                let best = reference.get(z)?;
                pos(&now["entry"])?;
                pos(&best["entry"])?;
                v.add(
                    format!("S{} · {}", z + 1, if mph { "mph" } else { "km/h" }),
                    l("Сейчас / эталон", "Now / reference"),
                    self.muted,
                );
                for (k, name) in [
                    ("entry", l("Вход", "Entry")),
                    ("min", l("Минимум", "Minimum")),
                    ("exit", l("Выход", "Exit")),
                ] {
                    v.add(
                        name,
                        format!("{} / {}", speed(num(&now[k])), speed(num(&best[k]))),
                        self.ink,
                    );
                }
                v.add(
                    l("Передача", "Gear"),
                    format!("{} / {}", now["gear"], best["gear"]),
                    BLUE,
                );
            }
            "speed-trap" => {
                let i = (marker()? * 100.).round().min(99.) as usize;
                if let Some(current) = num(&a["current"][i]) {
                    v.add(l("Сейчас", "Now"), speed(Some(current)), self.accent);
                }
                if let Some(top) = num(&a["top"][i]) {
                    v.add(l("Лучшее", "Best"), speed(Some(top)), MINT);
                }
                for sample in list(&a["speeds"]).iter().rev().take(3) {
                    v.add(
                        format!("L{}", sample[0]),
                        speed(num(&sample[1][i])),
                        self.ink,
                    );
                }
            }
            "grid-check" => {
                v.add(l("Передача", "Gear"), fmt(self.num("gear"), 0), self.accent);
                for (k, tag) in [
                    ("steering", l("Руль", "Steering")),
                    ("throttle", l("Газ", "Throttle")),
                    ("brake", l("Тормоз", "Brake")),
                    ("clutch", l("Сцепление", "Clutch")),
                ] {
                    v.add(
                        tag,
                        format!("{}%", fmt(self.num(k).map(|x| x * 100.), 0)),
                        self.ink,
                    );
                }
            }
            "pace-fuel" => {
                for lap in list(&r["history"]).iter().rev() {
                    if let Some((time, fuel)) = pos(&lap["timeMs"])
                        .zip(pos(&lap["fuelLiters"]))
                        .filter(|_| lap["valid"] == true)
                    {
                        v.add(
                            format!("L{}", lap["lap"]),
                            format!("{:.2}s · {fuel:.2} L", time / 1000.),
                            self.accent,
                        );
                    }
                }
            }
            _ => return None,
        }
        v.ready()
    }
}
