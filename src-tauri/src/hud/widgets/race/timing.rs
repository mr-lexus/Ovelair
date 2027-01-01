use super::*;

// Required fuel already accounts for the partial lap. Add reserve before
// clamping the deficit so a surplus in the tank counts towards the reserve.
fn fuel_plan(
    required: Option<f64>,
    tank: Option<f64>,
    reserve: f64,
    capacity: Option<f64>,
    mandatory: Option<f64>,
) -> (Option<f64>, Option<f64>) {
    let extra = required
        .zip(tank)
        .map(|(needed, left)| (needed + reserve - left).max(0.));
    let stops = extra.and_then(|liters| {
        if liters == 0. {
            Some(0.)
        } else {
            capacity.filter(|n| *n > 0.).map(|n| (liters / n).ceil())
        }
    });
    (
        extra,
        stops.map(|fuel| mandatory.map_or(fuel, |n| fuel.max(n))),
    )
}

#[test]
fn plan_uses_surplus_before_reserve_and_keeps_unknown_fuel_unknown() {
    let plan = |need, capacity, stops| fuel_plan(need, Some(10.), 2., capacity, stops);
    assert_eq!(plan(Some(7.), Some(30.), Some(1.)), (Some(0.), Some(1.)));
    assert_eq!(plan(Some(39.), Some(30.), None), (Some(31.), Some(2.)));
    assert_eq!(plan(Some(39.), None, None), (Some(31.), None));
    assert_eq!(plan(None, Some(30.), Some(1.)), (None, None));
}

fn average(history: &[Value], count: usize) -> Option<f64> {
    let mut total = 0.;
    let mut seen = 0;
    for ms in history
        .iter()
        .rev()
        .filter(|v| v["valid"] != false)
        .filter_map(|v| v["timeMs"].as_f64())
        .filter(|v| *v > 0.)
        .take(count)
    {
        total += ms;
        seen += 1;
    }
    (seen >= 2).then(|| (total / seen as f64).round())
}

#[test]
fn pace_counts_recent_complete_non_invalid_laps_only() {
    let laps = serde_json::json!([
        {"valid":true,"timeMs":97000}, {"valid":true,"timeMs":93000},
        {"valid":false,"timeMs":87000}, {"valid":true,"timeMs":91000}, {"timeMs":null}
    ]);
    let history = laps.as_array().unwrap();
    assert_eq!(average(history, 2), Some(92000.));
    assert_eq!(average(&history[2..], 5), None);
}

impl Content<'_> {
    fn laps(&self) -> &[Value] {
        self.race()["history"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    fn seconds_value(&self, ms: Option<f64>, dec: usize) -> String {
        self.unit(self.fmt(ms.map(|v| v / 1000.), dec), "с")
    }
    fn estimated(&self, n: Option<f64>, dec: usize, unit: &str) -> String {
        if n.is_none() {
            return "—".into();
        }
        self.unit(format!("≈{}", self.fmt(n, dec)), unit)
    }
    pub(super) fn strategy(&self, p: &mut Painter, area: Area) -> Result<()> {
        let tank = self.num("fuelLiters");
        let usage = self.num("fuelPerLap");
        let mandatory = self.num("mandatoryPits");
        let required = self.stat("fuelToFinish");
        let (extra, stops) = fuel_plan(
            required,
            tank,
            self.n("reserve"),
            self.stat("tankCapacityLiters"),
            mandatory,
        );
        let mut items = vec![Metric::new(
            "Долить",
            self.estimated(extra, 1, "л"),
            if extra == Some(0.) { GOOD } else { self.accent },
        )];
        if self.enabled("showStops") {
            if stops.is_none() && mandatory.is_some() {
                items.push(Metric::new(
                    "Обязательные",
                    self.fmt(mandatory, 0),
                    self.ink,
                ));
            } else {
                items.push(Metric::new(
                    if mandatory.is_some() {
                        "Мин. остановок"
                    } else {
                        "Дозаправки"
                    },
                    self.estimated(stops, 0, ""),
                    self.ink,
                ));
            }
        }
        if self.enabled("showFuel") {
            items.push(Metric::new(
                "В баке",
                self.unit(self.fmt(tank, 1), "л"),
                self.ink,
            ));
        }
        if self.enabled("showUsage") {
            items.push(Metric::new(
                "Расход",
                self.unit(self.fmt(usage, 2), "л/круг"),
                self.ink,
            ));
        }
        if self.enabled("showRange") {
            let laps = self
                .num("fuelLaps")
                .or_else(|| Some(tank? / usage.filter(|v| *v > 0.)?));
            items.push(Metric::new(
                "Запас хода",
                self.estimated(laps, 1, "кр."),
                self.ink,
            ));
        }
        if self.enabled("showRequired") {
            items.push(Metric::new(
                "До финиша",
                self.estimated(required, 1, "л"),
                self.ink,
            ));
        }
        self.summary(p, area, &items)
    }
    pub(super) fn timing(&self, p: &mut Painter, area: Area) -> Result<()> {
        let (text, ink) = match self.key {
            "best-sectors" => {
                let mut items = Vec::with_capacity(4);
                let mut sum = Some(0.);
                for (i, key) in ["S1", "S2", "S3"].into_iter().enumerate() {
                    let t = self.race()["bestSectorsMs"][i].as_f64();
                    items.push(Metric::new(key, self.seconds_value(t, 3), self.ink));
                    sum = sum.zip(t).map(|(a, b)| a + b);
                }
                if self.enabled("showSum") {
                    items.push(Metric::new("Идеал", lap_time(sum), self.accent));
                }
                return self.metrics(p, area, &items);
            }
            "race-pace" => {
                let avg = average(self.laps(), self.n("laps").clamp(2., 20.) as usize);
                let mut items = vec![Metric::new("Средний", lap_time(avg), self.ink)];
                if self.enabled("showDelta") {
                    let diff = difference(avg, self.num("bestLapMs"));
                    items.push(Metric::new(
                        "К лучшему",
                        self.gap(diff),
                        delta_color(diff, self.ink),
                    ));
                }
                return self.metrics(p, area, &items);
            }
            "consistency" => {
                let stability = self.stat("consistencyMs");
                (
                    self.seconds_value(stability, 3),
                    if stability.is_some_and(|v| v <= self.n("targetMs")) {
                        GOOD
                    } else {
                        WARN
                    },
                )
            }
            "position-change" => {
                let change = self.stat("positionChange");
                (
                    self.signed(change, 0),
                    delta_color(change.map(|n| -n), self.ink),
                )
            }
            "fuel-per-lap" => {
                let fuel = if self.option("period") == "last" {
                    self.laps().last().and_then(|v| v["fuelLiters"].as_f64())
                } else {
                    self.num("fuelPerLap")
                };
                (self.unit(self.fmt(fuel, 2), "л/круг"), self.ink)
            }
            "stint-time" => (
                self.stat("stintMs")
                    .map(|v| clock_time((v / 1000.) as u64))
                    .unwrap_or_else(|| "—".into()),
                self.ink,
            ),
            "pit-time" => (
                self.seconds_value(self.stat("pitMs"), 1),
                if self.s()["inPitLane"] == true {
                    WARN
                } else {
                    self.ink
                },
            ),
            "lap-comparison" => {
                let reference = if self.option("reference") == "session" {
                    self.stat("sessionBestMs")
                } else {
                    self.num("bestLapMs")
                };
                let diff = difference(self.num("lastLapMs"), reference);
                (self.gap(diff), delta_color(diff, self.ink))
            }
            _ => return Ok(()),
        };
        area.text(
            p,
            &text,
            34.,
            if text == "—" { self.muted } else { ink },
            true,
        )
    }

    pub(super) fn lap_history(&self, p: &mut Painter, area: Area) -> Result<()> {
        let valid = self.enabled("validOnly");
        let laps: Vec<_> = self
            .laps()
            .iter()
            .rev()
            .filter(|v| !valid || v["valid"] == true)
            .take(rows(self.key, self.opts))
            .collect();
        if laps.is_empty() {
            return area.text(p, self.tr("Сбор истории"), 15., self.muted, false);
        }
        let stacked = area.stacked(laps.len());
        let strip = stacked || self.opts["view"] == "strip" || area.w > area.h * 5.;
        let mut table = area;
        if self.enabled("showConsistency") {
            let h = (area.h * 0.22).min(22.);
            let summary = area.rows(1. - h / area.h, h / area.h);
            let mut value = self.seconds_value(self.stat("consistencyMs"), 3);
            if self.labels() {
                value = format!("{}   {value}", self.tr("Стабильность темпа"));
            }
            summary.text(p, &value, 13., self.accent, true)?;
            table.h -= h;
        }
        let delta = self.enabled("showDelta");
        let sectors = self.enabled("showSectors");
        let best = self.num("bestLapMs");
        let mut headers = vec![("Круг", 0.55), ("Время", 1.3)];
        if sectors {
            headers.extend([("S1", 1.), ("S2", 1.), ("S3", 1.)]);
        }
        if delta {
            headers.push(("К лучшему", 1.13));
        }
        let width: f32 = headers.iter().map(|(_, w)| w).sum();
        let head = if !strip && self.labels() {
            (table.h / (laps.len() as f32 + 1.)).min(17.)
        } else {
            0.
        };
        let row_h =
            ((table.h - head) / laps.len() as f32).min(if self.compact() { 21. } else { 56. });
        let across = (table.w / 86.).round().max(1.) as usize;
        let across = if stacked { 1 } else { across.min(laps.len()) };
        let lines = laps.len().div_ceil(across);
        let mut left = 0.;
        if head > 0. {
            for &(label, w) in &headers {
                let field = table.columns(left / width, w / width);
                Area { h: head, ..field }.text(p, self.tr(label), 11., self.muted, false)?;
                left += w;
            }
        }
        for (i, lap) in laps.into_iter().enumerate() {
            let tile = if strip {
                table.cell(i, across, lines)
            } else {
                Area {
                    y: table.y + head + row_h * i as f32,
                    h: row_h,
                    ..table
                }
            };
            let body = tile.inset(1.);
            if i % 2 == 0 || strip {
                self.plate(p, body);
            }
            let time = lap["timeMs"].as_f64();
            let invalid = lap["valid"] == false;
            let good = time.is_some() && time == best && !invalid;
            let ink = if invalid {
                HOT
            } else if good {
                GOOD
            } else {
                self.ink
            };
            let mut number = self.fmt(lap["lap"].as_f64(), 0);
            if invalid {
                number.push('×');
            }
            let diff = difference(time, best);
            let gap = self.gap(diff);
            let diff_ink = if invalid { HOT } else { delta_color(diff, ink) };
            let mut values = vec![(number, ink), (lap_time(time), ink)];
            if sectors {
                for j in 0..3 {
                    let t = lap["sectorsMs"][j].as_f64();
                    let pb =
                        t.is_some() && t == self.race()["bestSectorsMs"][j].as_f64() && !invalid;
                    values.push((
                        self.fmt(t.map(|v| v / 1000.), 3),
                        if pb { GOOD } else { self.ink },
                    ));
                }
            }
            if delta {
                values.push((gap, diff_ink));
            }
            if strip {
                let scale = if stacked { 1.8 } else { 1. };
                let top = body.rows(0., if sectors || delta { 0.4 } else { 1. });
                top.columns(0., 0.24)
                    .text(p, &values[0].0, 13. * scale, ink, true)?;
                top.columns(0.24, 0.76)
                    .text(p, &values[1].0, 15. * scale, ink, true)?;
                if sectors {
                    for (j, (v, c)) in values[2..5].iter().enumerate() {
                        body.rows(0.4, if delta { 0.28 } else { 0.6 })
                            .cell(j, 3, 1)
                            .text(p, v, 12. * scale, *c, true)?;
                    }
                }
                if delta {
                    let start = if sectors { 0.68 } else { 0.4 };
                    body.rows(start, 1. - start).text(
                        p,
                        &values.last().unwrap().0,
                        13. * scale,
                        diff_ink,
                        true,
                    )?;
                }
            } else {
                let mut left = 0.;
                for ((_, w), (v, c)) in headers.iter().zip(values.iter()) {
                    body.columns(left / width, *w / width)
                        .text(p, v, 15., *c, true)?;
                    left += w;
                }
            }
        }
        Ok(())
    }
}
