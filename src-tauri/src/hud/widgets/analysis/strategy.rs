use super::*;
fn fuel_balance(now: f64, need: f64, reserve: f64) -> f64 {
    now - need - reserve
}
fn mean(v: &Value) -> Option<f64> {
    let laps = list(v);
    (laps.len() >= 2).then(|| laps.iter().filter_map(pos).sum::<f64>() / laps.len() as f64)
}
impl Content<'_> {
    pub(super) fn strategy_analysis(&self, r: &Value, a: &Value) -> Option<View> {
        let s = self.s();
        let demo = a["demo"] == true;
        let l = |ru, en| self.lang(ru, en);
        let mut v = View::default();
        let rows = list(&r["standings"]);
        let rivals = &a["rivals"];
        let hist = list(&r["history"]);
        let driver = || rows.iter().find(|d| d["player"] == true);
        let stat = |d: &Value| &rivals[d["id"].to_string()];
        let distance = || {
            num(&r["estimatedLaps"])
                .or_else(|| Some(num(&r["remainingLaps"])? - self.num("progress")?))
        };
        let reserve = self.n("reserve");
        let fuel = || self.num("fuelLiters");
        let use_l = || pos(&s["fuelPerLap"]);
        let lap = || self.num("lap");
        let gap = |d: &Value| -> Option<f64> {
            (d["lapDiff"] == 0 && d["inPit"] == false)
                .then_some((num(&d["gapMs"])? - num(&driver()?["gapMs"])?) / 1000.)
        };
        match self.key {
            "side-lights" => {
                let mut lights = [false; 2];
                for car in s["radar"].as_array()? {
                    let x = num(&car["x"])?;
                    if x.abs() <= self.n("side") && num(&car["y"])?.abs() <= 4.8 {
                        lights[usize::from(x > 0.)] = true;
                    }
                }
                v.lights = Some(lights);
                v.add(l("Слева", "Left"), l("Справа", "Right"), self.ink);
            }
            "closing-speed" => {
                let i = usize::from(self.option("rear") == true);
                let c = &a["closing"][i];
                let rate = num(&c[1])?;
                v.add(
                    format!(
                        "{}  ·  ID {}",
                        if i == 0 {
                            l("Впереди", "Ahead")
                        } else {
                            l("Сзади", "Behind")
                        },
                        c[0]
                    ),
                    format!("{rate:+.1} m/s"),
                    delta(rate),
                );
            }
            "battle-pack" => {
                let player = rows.iter().position(|d| d["player"] == true)?;
                let near = |i: usize| -> Option<f64> {
                    let diff = gap(rows.get(i + 1)?)? - gap(&rows[i])?;
                    (diff >= 0.).then_some(diff)
                };
                let (mut first, mut last) = (player, player);
                while first > 0 && near(first - 1).is_some_and(|x| x <= self.n("interval")) {
                    first -= 1;
                }
                while near(last).is_some_and(|x| x <= self.n("interval")) {
                    last += 1;
                }
                if first == last
                    && near(last).is_none()
                    && (first == 0 || near(first - 1).is_none())
                {
                    return None;
                }
                v.add(
                    l("Группа", "Pack"),
                    format!("P{} – P{}", rows[first]["position"], rows[last]["position"]),
                    self.accent,
                );
                v.add(
                    l("Впереди", "Ahead"),
                    fmt(first.checked_sub(1).and_then(near), 2),
                    BLUE,
                );
                v.add(l("Сзади", "Behind"), fmt(near(last), 2), WARN);
            }
            "pace-spread" => {
                let k = if self.option("best") == true {
                    "bestLapMs"
                } else {
                    "lastLapMs"
                };
                let mut times: Vec<_> =
                    rows.iter().filter_map(|d| Some((pos(&d[k])?, d))).collect();
                times.sort_by(|x, y| x.0.total_cmp(&y.0));
                let base = times.first()?.0;
                let max = times.last()?.0;
                for (time, d) in &times {
                    let x = ((time - base) / (max - base).max(1.)) as f32;
                    let me = d["player"] == true;
                    v.bars.push((
                        x,
                        x + if me { 0.02 } else { 0.008 },
                        usize::from(me),
                        if me {
                            self.accent
                        } else if d["inPit"] == true {
                            WARN
                        } else {
                            BLUE
                        },
                    ));
                }
                v.add(
                    format!("{}  ·  {} s", times.len(), seconds(&times[0].1[k])),
                    format!("{:.3} s", max / 1000.),
                    self.ink,
                );
                if let Some(t) = driver().and_then(|d| pos(&d[k])) {
                    v.add(l("Вы", "You"), timing(t - base), self.accent);
                }
            }
            "gap-chart" | "position-chart" => {
                let own = pos(&driver()?["position"])?;
                let field = if self.key == "gap-chart" { 2 } else { 1 };
                let mut targets: Vec<_> = rows
                    .iter()
                    .filter(|d| {
                        d["player"] == true
                            || self.n("car") == 0.
                            || num(&d["number"]) == Some(self.n("car"))
                    })
                    .collect();
                targets.sort_by_key(|r| (num(&r["position"]).unwrap_or(999.) - own).abs() as u32);
                for (d, c) in targets.into_iter().zip([self.accent, BLUE, WARN]) {
                    let mut path = vec![];
                    let mut prev = None;
                    let trace = list(&stat(d)["trace"]);
                    for point in trace {
                        let lap = num(&point[0])?;
                        if prev.is_some_and(|x| x != lap - 1.) {
                            path.push(None)
                        }
                        let dot = num(&point[field]).map(|y| (lap as f32, -y as f32));
                        path.push(dot);
                        if point[3] == true && dot.is_some() {
                            v.paths.push((vec![dot], RED));
                        }
                        prev = Some(lap);
                    }
                    if path.iter().flatten().count() > 0 {
                        v.paths.push((path, c));
                        if field == 2 && d["player"] == true {
                            continue;
                        }
                        let val = &trace.last()?[field];
                        v.add(
                            label(d),
                            if field == 1 {
                                format!("P{}", fmt(num(val), 0))
                            } else {
                                timing(num(val)?)
                            },
                            c,
                        );
                    }
                }
            }
            "catch-time" => {
                let me = driver()?;
                let target = rows
                    .iter()
                    .find(|d| num(&d["position"]) == num(&me["position"]).map(|p| p - 1.))?;
                let gain = (mean(&stat(target)["pace"])? - mean(&stat(me)["pace"])?) / 1000.;
                let g = -gap(target)?;
                if g <= 0. {
                    return None;
                }
                v.add(label(target), format!("{gain:+.2} s/L"), delta(-gain));
                if gain > 0. {
                    let laps = g / gain;
                    v.add(
                        l("До сближения", "To catch"),
                        format!("{laps:.1} L"),
                        if distance().is_some_and(|d| d < laps) {
                            WARN
                        } else {
                            MINT
                        },
                    );
                    v.add(l("Осталось", "Remaining"), fmt(distance(), 1), self.ink);
                }
            }
            "clear-track" => {
                let front = pos(&s["gapAheadMs"])? / 1000.;
                let back = pos(&s["gapBehindMs"])? / 1000.;
                for (tag, x, limit) in [
                    (l("Впереди", "Ahead"), front, self.n("front")),
                    (l("Сзади", "Behind"), back, self.n("back")),
                ] {
                    v.add(tag, format!("{x:.2} / {limit:.1} s"), delta(limit - x));
                }
                if self.num("progress")? > 0.8 {
                    v.add(
                        l("Интервал", "Gap"),
                        if front >= self.n("front") && back >= self.n("back") {
                            "OK"
                        } else {
                            "!"
                        },
                        self.accent,
                    );
                }
            }
            "qualifying-exit" => {
                if !demo && r["sessionType"] != "qualifying" {
                    return None;
                }
                let left = pos(&s["sessionMs"])? / 1000. - self.n("out") - self.n("margin");
                v.add(
                    l("До выезда", "Leave in"),
                    format!("{left:+.0} s"),
                    delta(-left),
                );
            }
            "target-position" => {
                if !demo && r["sessionType"] != "qualifying" {
                    return None;
                }
                let target = rows
                    .iter()
                    .find(|d| num(&d["position"]) == Some(self.n("rank")))?;
                let gap = pos(&s["bestLapMs"])? - pos(&target["bestLapMs"])?;
                v.add(
                    format!("P{} · {}", self.n("rank"), label(target)),
                    timing(gap),
                    delta(gap),
                );
            }
            "race-feed" => {
                for e in list(&a["feed"]).iter().rev().take(5) {
                    v.add(
                        format!("L{} · {}", e[0], e[1].as_str()?),
                        self.tr(e[2].as_str()?),
                        self.ink,
                    );
                }
            }
            "laps-led" => {
                let mut leaders: Vec<_> = rows
                    .iter()
                    .filter_map(|d| Some((pos(&stat(d)["led"])? as i32, d)))
                    .collect();
                leaders.sort_by_key(|e| -e.0);
                if leaders.is_empty() {
                    return None;
                }
                v.add(
                    l("Наблюдалось", "Observed"),
                    l("Круги / серия", "Laps / streak"),
                    self.muted,
                );
                for (n, d) in leaders {
                    v.add(
                        label(d),
                        format!("{n} / {}", stat(d)["longest"]),
                        self.accent,
                    );
                }
            }
            "pace-plan" => {
                let mut total = 0.;
                let mut skipped = 0;
                let mut points = vec![];
                for item in hist {
                    let x = pos(&item["timeMs"]).filter(|_| item["valid"] == true);
                    if let Some(t) = x {
                        total += t - self.n("pace") * 1000.;
                        points.push(Some(total));
                    } else {
                        points.push(None);
                        skipped += 1;
                    }
                }
                if skipped == hist.len() {
                    return None;
                }
                v.curve(points, self.accent);
                v.add(
                    format!("{} L · −{skipped}", hist.len()),
                    timing(total),
                    delta(total),
                );
            }
            "clean-run" => {
                let (mut n, mut best) = (0, 0);
                hist.last()?;
                for item in hist {
                    if item["valid"] == true && pos(&item["timeMs"]).is_some() {
                        n += 1;
                        best = best.max(n)
                    } else {
                        n = 0
                    }
                }
                v.add(
                    l("Серия", "Streak"),
                    format!("{n} / {}", self.n("goal")),
                    self.accent,
                );
                v.add(l("Рекорд", "Best"), best.to_string(), self.ink);
            }
            "extra-lap" => {
                if !r["totalLaps"].is_null() && !demo {
                    return None;
                }
                let laps = (pos(&s["sessionMs"])? / pos(&r["averageLapMs"])? + num(&a["leader"])?)
                    .ceil()
                    + lap()?
                    - 1.;
                v.add(
                    l("Финиш ≈", "Finish ≈"),
                    format!("L{laps} / L{}", laps + 1.),
                    self.ink,
                );
                v.add(
                    l("Ещё круг", "Extra lap"),
                    format!("+{:.2} L", use_l()?),
                    WARN,
                );
            }
            "stint-compare" => {
                for (i, d) in list(&a["runs"]).iter().enumerate().rev().take(2) {
                    let count = pos(&d["measured"])?;
                    v.add(
                        format!(
                            "{}R{} · {} L",
                            if d["partial"] == true { "≈" } else { "" },
                            i + 1,
                            d["laps"]
                        ),
                        format!("{:.2} L", num(&d["litres"])?),
                        self.accent,
                    );
                    v.add(
                        l("Сред. / луч.", "Avg / best"),
                        format!(
                            "{:.2} / {}",
                            num(&d["total"])? / count / 1000.,
                            seconds(&d["best"])
                        ),
                        self.ink,
                    );
                }
            }
            "fuel-margin" => {
                let balance = fuel_balance(fuel()?, num(&r["fuelToFinish"])?, reserve);
                v.add(
                    l("После резерва", "After reserve"),
                    format!("{balance:+.1} L"),
                    delta(-balance),
                );
            }
            "fuel-target" => {
                let remaining = if self.n("stop") == 0. {
                    distance()?
                } else {
                    self.n("stop") - lap()? + 1. - self.num("progress")?
                };
                if remaining <= 0. {
                    return None;
                }
                let allowance = ((fuel()? - reserve) / remaining).max(0.);
                v.add(
                    l("Допустимо", "Allowance"),
                    format!("{allowance:.2} L"),
                    self.accent,
                );
                if let Some(used) = use_l() {
                    v.add(
                        l("Экономия", "Save"),
                        format!("{:.2} L", (used - allowance).max(0.)),
                        delta(used - allowance),
                    );
                }
            }
            "fuel-window" => {
                let range = (fuel()? - reserve) / use_l()?;
                let start = distance()? - (pos(&r["tankCapacityLiters"])? - reserve) / use_l()?;
                let now = lap()? - 1. + self.num("progress")?;
                let first = (now + start.max(0.)).ceil();
                let last = (now + range).floor();
                if range >= distance()? {
                    v.add(l("До финиша", "To finish"), "OK", MINT);
                } else if first > last {
                    v.add(l("Остановки", "Stops"), "2+", WARN);
                } else {
                    v.add(
                        l("Окно", "Window"),
                        format!("L{first} – L{last}"),
                        self.accent,
                    );
                }
            }
            "stint-limit" => {
                let fuel_minutes = fuel()? / use_l()? * pos(&r["averageLapMs"])? / 60000.;
                let limit = if list(&a["runs"]).len() > 1 {
                    self.n("limit")
                } else {
                    pos(self.option("left"))?
                };
                let left = limit - num(&r["stintMs"])? / 60000.;
                v.add(
                    l("Топливо", "Fuel"),
                    format!("{fuel_minutes:.1} min"),
                    delta(left - fuel_minutes),
                );
                v.add(
                    l("За рулём", "Driver"),
                    format!("{left:.1} min"),
                    delta(fuel_minutes - left),
                );
            }
            "pit-visits" => {
                for d in rows
                    .iter()
                    .filter(|d| self.n("car") == 0. || num(&d["number"]) == Some(self.n("car")))
                {
                    let stats = stat(d);
                    for visit in list(&stats["visits"])
                        .iter()
                        .rev()
                        .take(if self.n("car") == 0. { 1 } else { 5 })
                    {
                        v.add(
                            format!("{} · L{}", label(d), fmt(num(&visit[0]), 0)),
                            format!(
                                "{} s · {} L",
                                seconds(&visit[1]),
                                fmt(num(&stats["stint"]), 0)
                            ),
                            self.ink,
                        );
                    }
                }
            }
            "pit-rejoin" => {
                let complete = rows.iter().enumerate().all(|(i,d)|
                    num(&d["position"]) == Some((i+1) as f64) && gap(d).is_some());
                let mut peers: Vec<_> = rows.iter()
                    .filter(|d| d["player"] != true && gap(d).is_some()).collect();
                if peers.is_empty() { return None; }
                peers.sort_by(|x,y| gap(x).partial_cmp(&gap(y)).unwrap_or(std::cmp::Ordering::Equal));
                let i = peers.partition_point(|d| gap(d).is_some_and(|x| x < self.n("loss")));
                if complete {
                    v.add(l("Оценка", "Estimate"), format!("≈ P{}", i + 1), self.accent);
                } else {
                    v.add(l("Неполные данные","Partial field"),format!("+{:.1} s",self.n("loss")),WARN);
                }
                if i > 0 {
                    v.add(l("Впереди", "Ahead"), label(peers[i - 1]), self.ink);
                }
                if let Some(d) = peers.get(i) {
                    v.add(l("Сзади", "Behind"), label(d), self.ink);
                }
            }
            "pit-minimum" => {
                if s["inPitLane"] != true && !demo {
                    return None;
                }
                let left = self.n("minimum") - num(&a["lane"])? / 1000.;
                v.add(
                    l("До минимума", "Until minimum"),
                    format!("{:.1} s", left.max(0.)),
                    delta(left),
                );
            }
            _ => return None,
        }
        v.ready()
    }
}
#[test]
fn margin_reserves_before_rounding() {
    assert_eq!(format!("{:+.1}", fuel_balance(30., 27.8, 1.)), "+1.2");
    assert!(fuel_balance(1., 2., 0.) < 0.);
}
