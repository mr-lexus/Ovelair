use super::*;
const WHEELS: [&str; 4] = ["FL", "FR", "RL", "RR"];
impl Content<'_> {
    pub(super) fn vehicle(&self, _r: &Value, a: &Value) -> Option<View> {
        let mut v = View::default();
        let kpa = self.scene.units["pressure"] == "kpa";
        let pressure = |x: f64| {
            if kpa {
                format!("{:+.1} kPa", x * 6.894757)
            } else {
                format!("{x:+.1} psi")
            }
        };
        let s = self.s();
        let l = |ru, en| self.lang(ru, en);
        match self.key {
            "pressure-target" | "tyre-warmup" | "pressure-drop" => {
                let laps = list(&a["tyres"]);
                for (i, tag) in WHEELS.iter().enumerate() {
                    let Some(p) = pos(&s["pressurePsi"][i]) else {
                        v.add(*tag, "—", self.muted);
                        continue;
                    };
                    let diff = self.n("psi") - p;
                    if self.key == "pressure-target" {
                        v.add(
                            *tag,
                            pressure(diff),
                            if diff.abs() <= 0.15 {
                                MINT
                            } else if diff > 0. {
                                BLUE
                            } else {
                                WARN
                            },
                        );
                        continue;
                    }
                    let data = || -> Option<(String, u32)> {
                        let now = laps.last()?;
                        let prev = laps.get(laps.len().checked_sub(2)?)?;
                        let current = pos(&now[i][0])?;
                        let last = pos(&prev[i][0])?;
                        let c = num(&s["tyreTempC"][i])?;
                        let core = num(&now[i][1])?;
                        if self.key == "tyre-warmup" {
                            let stable = (current - last).abs() < 0.2
                                && (core - num(&prev[i][1])?).abs() < 3.;
                            let range =
                                c >= self.n("lower") && c <= self.n("upper") && diff.abs() <= 0.4;
                            let tag = if stable {
                                l("стаб.", "steady")
                            } else {
                                l("меняется", "changing")
                            };
                            Some((
                                format!("{c:.0}°C · {tag}"),
                                if stable && range {
                                    MINT
                                } else if range {
                                    WARN
                                } else {
                                    BLUE
                                },
                            ))
                        } else {
                            let base = laps[..laps.len() - 2]
                                .iter()
                                .filter_map(|x| {
                                    let temp = num(&x[i][1])?;
                                    (temp > 60.
                                        && (temp - core).abs() <= 5.
                                        && (temp - c).abs() <= 7.)
                                        .then(|| pos(&x[i][0]))?
                                })
                                .reduce(f64::max)?;
                            let alert = base - current >= self.n("drop")
                                && base - last >= self.n("drop")
                                && base - p >= self.n("drop");
                            Some((pressure(p - base), if alert { RED } else { self.ink }))
                        }
                    };
                    let (msg, color) = data().unwrap_or_else(|| ("—".into(), self.muted));
                    v.add(*tag, msg, color);
                }
            }
            "set-log" => {
                for run in list(&a["runs"]).iter().rev().take(2) {
                    let p = &run["pressure"];
                    let c = &run["temperature"];
                    let factor = if kpa { 6.894757 } else { 1. };
                    let unit = if kpa { "kPa" } else { "psi" };
                    v.add(
                        run["id"].as_str()?,
                        format!("{} L", run["laps"]),
                        self.accent,
                    );
                    v.add(
                        format!("{}–{}°C", fmt(num(&c[0]), 0), fmt(num(&c[1]), 0)),
                        format!(
                            "{}–{} {unit}",
                            fmt(num(&p[0]).map(|x| x * factor), 1),
                            fmt(num(&p[1]).map(|x| x * factor), 1)
                        ),
                        self.ink,
                    );
                }
            }
            "brake-heat" => {
                v.add(
                    l("Диск", "Disc"),
                    l("Выше / остывание", "Above / cooling"),
                    self.muted,
                );
                for (i, tag) in WHEELS.iter().enumerate() {
                    let limit = (self.n(if i < 2 { "frontC" } else { "rearC" }) / 10.) as usize;
                    let wheel = &a["heat"][i];
                    if list(&wheel[0]).is_empty() || num(&s["brakeTempC"][i]).is_none() {
                        v.add(*tag, "—", self.muted);
                        continue;
                    }
                    let elapsed = list(&wheel[0])
                        .iter()
                        .skip(limit)
                        .filter_map(num)
                        .sum::<f64>()
                        / 1000.;
                    v.add(
                        *tag,
                        format!("{elapsed:.1} / {} s", seconds(&wheel[1][limit])),
                        if elapsed > 0. { WARN } else { self.ink },
                    );
                }
            }
            "slip-zones" => {
                v.add(
                    l("Оценка", "Estimate"),
                    l("Блок. / букс.", "Lock / spin"),
                    self.muted,
                );
                for (i, tag) in WHEELS.iter().enumerate() {
                    let mut totals = [0.; 2];
                    let mut zone = None;
                    if num(&s["slipRatio"][i]).is_none() {
                        v.add(*tag, "—", self.muted);
                        continue;
                    }
                    for x in list(&a["slip"][i]) {
                        if num(&x[2])? >= self.n("slip") {
                            totals[x[1].as_u64()?.min(1) as usize] += num(&x[3])? / 1000.;
                            zone = Some(num(&x[0])? + 1.);
                        }
                    }
                    v.add(
                        format!("{tag} · S{}", fmt(zone, 0)),
                        format!("{:.2} / {:.2} s", totals[0], totals[1]),
                        if zone.is_some() { WARN } else { self.ink },
                    );
                }
            }
            "travel-zones" => {
                for (i, tag) in WHEELS.iter().enumerate() {
                    let x = &a["travel"][i];
                    let peaks: Vec<_> = list(&x[2])
                        .iter()
                        .enumerate()
                        .filter(|(_, mm)| num(mm).is_some_and(|v| v > self.n("travel")))
                        .map(|(z, _)| (z + 1).to_string())
                        .collect();
                    let sections = peaks.iter().take(3).cloned().collect::<Vec<_>>().join(",");
                    v.add(
                        format!("{tag}  {sections}"),
                        format!("{}–{} mm", fmt(num(&x[0]), 0), fmt(num(&x[1]), 0)),
                        if peaks.is_empty() { self.ink } else { WARN },
                    );
                }
            }
            "setup-log" => {
                for x in list(&a["setup"]).iter().rev().take(5) {
                    v.add(
                        format!("L{} · {} s", x[0], fmt(num(&x[1]).map(|v| v / 1000.), 0)),
                        format!(
                            "{}  {} → {}",
                            x[2].as_str()?,
                            x[3].as_str()?,
                            x[4].as_str()?
                        ),
                        self.accent,
                    );
                }
            }
            "weather-change" => {
                for (i, (tag, key)) in [
                    (l("Воздух", "Air"), "airTempC"),
                    (l("Трасса", "Track"), "roadTempC"),
                ]
                .into_iter()
                .enumerate()
                {
                    let now = self.num(key)?;
                    let base = num(&a["ambient"][i])?;
                    v.add(tag, format!("{now:.1}°C · {:+.1}", now - base), self.ink);
                }
                if self.is_ac() {
                    v.add(
                        l("Ветер", "Wind"),
                        format!("{} m/s", fmt(self.num("windMs"), 1)),
                        BLUE,
                    );
                } else if let Some(rain) = s["rain"].as_str() {
                    v.add(l("Дождь", "Rain"), self.tr(rain), BLUE);
                }
                for event in list(&a["climate"]).iter().rev().take(2) {
                    v.add(
                        format!("L{}", event[0]),
                        self.tr(event[1].as_str()?),
                        self.accent,
                    );
                }
            }
            _ => return None,
        }
        v.ready()
    }
}
