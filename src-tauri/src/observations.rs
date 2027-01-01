//! Session-local observations. Every interval uses the paused race clock.
//! Summaries are immutable between 4 Hz race packets.
use super::{Driver, Lap, Metrics, Stats};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};

fn push<T>(v: &mut VecDeque<T>, x: T, max: usize) {
    if v.len() >= max {
        v.pop_front();
    }
    v.push_back(x)
}
#[derive(Default, Serialize)]
struct Rival {
    number: Option<i32>,
    player: bool,
    led: u32,
    longest: u32,
    stint: Option<i32>,
    pace: VecDeque<i32>,
    visits: VecDeque<(Option<i32>, u64)>,
    trace: VecDeque<(i32, Option<i32>, Option<i32>, bool)>,
    #[serde(skip)]
    pit: Option<bool>,
    #[serde(skip)]
    entered: Option<u64>,
    #[serde(skip)]
    exited: Option<i32>,
    #[serde(skip)]
    lap: Option<i32>,
}
#[derive(Default, Serialize, Clone)]
struct Wheel {
    // Temperature in 10 C bins. Keep elapsed time and last crossing for each threshold.
    heat: Vec<u64>,
    cool: Vec<Option<u64>>,
    slip: Vec<(u8, u8, u8, u64)>,
    travel: Vec<Option<i32>>,
    low: Option<i32>,
    high: Option<i32>,
    #[serde(skip)]
    hot: Vec<Option<u64>>,
}
impl Wheel {
    fn sample(&mut self, data: &Metrics, i: usize, z: usize, dt: u64, t: u64) {
        if let Some(c) = data.brake_temp_c.and_then(|a| a[i]) {
            if self.heat.is_empty() {
                self.heat = vec![0; 131];
                self.hot = vec![None; 131];
                self.cool = vec![None; 131];
            }
            let bin = ((c / 10.).ceil() as usize).min(131);
            if bin > 0 {
                self.heat[bin - 1] += dt;
            }
            for k in 0..131 {
                if k < bin {
                    self.hot[k].get_or_insert(t);
                } else if let Some(start) = self.hot[k].take() {
                    self.cool[k] = Some(t - start);
                }
            }
        }
        if let Some(mm) = data.suspension_mm.and_then(|a| a[i]) {
            let mm = mm.round() as i32;
            self.low = Some(self.low.unwrap_or(mm).min(mm));
            self.high = Some(self.high.unwrap_or(mm).max(mm));
            self.travel.resize(20, None);
            self.travel[z] = Some(self.travel[z].unwrap_or(mm).max(mm));
        }
        if let Some(s) = data
            .slip_ratio
            .and_then(|a| a[i])
            .filter(|_| data.speed_kmh.is_some_and(|v| v > 15.))
        {
            let direction = if s < 0. && data.brake.is_some_and(|b| b > 0.1) {
                0
            } else if s > 0. && data.throttle.is_some_and(|b| b > 0.1) {
                1
            } else {
                return;
            };
            let amount = (s.abs() * 100.).min(100.) as u8;
            if amount < 5 {
                return;
            }
            if let Some(x) = self
                .slip
                .iter_mut()
                .rev()
                .take_while(|x| x.0 == z as u8)
                .find(|x| x.1 == direction && x.2 == amount)
            {
                x.3 += dt
            } else if self.slip.len() < 800 {
                self.slip.push((z as u8, direction, amount, dt))
            }
        }
    }
}
#[derive(Default, Clone, Serialize)]
struct Section {
    entry: Option<u16>,
    min: Option<u16>,
    gear: Option<i32>,
    exit: Option<u16>,
    duration: Option<i32>,
    brake: Option<f32>,
    corrections: u32,
    full: Option<u64>,
    lifts: u32,
}
#[derive(Default, Serialize)]
struct Run {
    id: String,
    laps: u32,
    best: Option<i32>,
    total: u64,
    litres: f32,
    measured: u32,
    pressure: Option<[f32; 2]>,
    temperature: Option<[f32; 2]>,
    partial: bool,
}
fn range(r: &mut Option<[f32; 2]>, v: f32) {
    let a = r.get_or_insert([v, v]);
    a[0] = a[0].min(v);
    a[1] = a[1].max(v);
}
#[derive(Default)]
struct LapData {
    number: i32,
    partial: bool,
    position: Option<f32>,
    since: Option<i32>,
    zones: [Section; 20],
    line: Vec<(usize, f32, f32)>,
    speed: Vec<Option<u16>>,
    delta: Vec<Option<i32>>,
    assist: [Vec<(u16, u16)>; 2],
    active: [bool; 2],
    wheels: [Wheel; 4],
    tyres: [(f32, f32, u32); 4],
    coast: u64,
    overlap: u64,
    driving: u64,
    transitions: VecDeque<(u8, usize, u64)>,
    shifts: VecDeque<(i32, i32, i32)>,
    rpm: Vec<(i32, u64)>,
    release: VecDeque<(u64, u8, i8)>,
    steer: f32,
    direction: i8,
    throttle_start: Option<u64>,
    shift_time: u64,
}
#[derive(Default)]
pub(super) struct Observations {
    lap: LapData,
    best: Option<LapData>,
    best_ms: Option<i32>,
    last: Option<u64>,
    prior: Option<(i32, i32, f32, f32)>,
    lights: [Option<bool>; 2],
    visitors: HashMap<i32, Rival>,
    lead: Option<i32>,
    streak: u32,
    leader_lap: Option<i32>,
    trace_lap: Option<i32>,
    previous: HashMap<i32, (f32, u64)>,
    log: VecDeque<(i32, String, String)>,
    values: HashMap<&'static str, String>,
    settings: VecDeque<(i32, u64, String, String, String)>,
    climate: VecDeque<(i32, String)>,
    ambient: Option<(f32, f32)>,
    runs: VecDeque<Run>,
    tyres: VecDeque<[Option<(f32, f32)>; 4]>,
    run: u32,
    pit: Option<bool>,
    lane: Option<bool>,
    entered: Option<u64>,
    speeds: VecDeque<(i32, Vec<Option<u16>>)>,
    top: Vec<Option<u16>>,
    delta_base: Option<i32>,
    board_t: Option<u64>,
}
impl Observations {
    pub(super) fn pause(&mut self) {
        self.last = None;
        self.prior = None;
        self.previous.clear();
        self.lap.active = [false; 2];
        self.lap.partial = true;
        self.lap.since = None;
        self.lap.position = None;
        self.lights = [None; 2];
        self.lap.throttle_start = None;
        self.board_t = None;
    }
    pub(super) fn lights(&mut self, v: [Option<bool>; 2]) {
        for (old, new) in self.lights.iter_mut().zip(v) {
            if *old != Some(true) {
                *old = new;
            }
        }
    }
    fn change(&mut self, k: &'static str, value: Option<String>, t: u64, kind: u8) {
        if let Some(v) = value {
            if let Some(old) = self.values.insert(k, v.clone())
                && old != v
            {
                match kind {
                    1 => push(
                        &mut self.settings,
                        (self.lap.number, t, k.into(), old, v),
                        12,
                    ),
                    2 => push(&mut self.climate, (self.lap.number, v), 12),
                    _ => push(&mut self.log, (self.lap.number, k.into(), v), 12),
                }
            }
        } else {
            self.values.remove(k);
        }
    }
    fn finish(&mut self, history: &VecDeque<Lap>) {
        let Some(l) = history.back().filter(|l| l.lap == self.lap.number) else {
            return;
        };
        if self.lap.partial || self.lap.position.is_none_or(|x| x < 0.97) {
            return;
        }
        let lap = &mut self.lap;
        if let (Some(t), Some(last)) = (l.time_ms, lap.since) {
            lap.zones[19].duration = (t > last).then_some(t - last);
        }
        if let Some(run) = self.runs.back_mut() {
            run.laps += 1;
            if let Some(time) = l.time_ms.filter(|_| l.valid != Some(false)) {
                run.total += time as u64;
                run.measured += 1;
                run.best = Some(run.best.unwrap_or(time).min(time));
            }
            if let Some(f) = l.fuel_liters {
                run.litres += f;
            }
            let avg = lap
                .tyres
                .map(|(p, c, n)| (n > 0).then(|| (p / n as f32, c / n as f32)));
            for (p, c) in avg.into_iter().flatten() {
                range(&mut run.pressure, p);
                range(&mut run.temperature, c);
            }
            push(&mut self.tyres, avg, 5);
        }
        self.top.resize(100, None);
        for (best, v) in self.top.iter_mut().zip(&lap.speed) {
            *best = (*best).max(*v);
        }
        push(&mut self.speeds, (lap.number, lap.speed.clone()), 5);
        if let Some(time) = l
            .time_ms
            .filter(|&t| l.valid == Some(true) && t > 0 && self.best_ms.is_none_or(|v| t < v))
        {
            self.best_ms = Some(time);
            self.best = Some(std::mem::take(lap));
        }
    }
    pub(super) fn observe(
        &mut self,
        d: &Metrics,
        t: u64,
        pit: Option<bool>,
        history: &VecDeque<Lap>,
    ) {
        let dt = self.last.replace(t).map_or(0, |v| t.saturating_sub(v));
        if dt > 300 {
            self.pause();
            return;
        }
        let Some(n) = d.lap else {
            self.pause();
            return;
        };
        let pos = d
            .progress
            .filter(|v| v.is_finite() && (0.0..=1.0).contains(v));
        let exit = self.pit == Some(true) && pit == Some(false);
        if self.pit != pit {
            self.pit = pit;
            self.prior = None;
        }
        if self.lane != d.in_pit_lane {
            self.entered = (self.lane == Some(false) && d.in_pit_lane == Some(true)).then_some(t);
            self.lane = d.in_pit_lane;
        }
        if exit || self.runs.is_empty() {
            self.run += 1;
            self.tyres.clear();
            self.climate.clear();
            self.ambient = None;
            let id = d
                .current_tyre_set
                .map(|s| format!("#{s}"))
                .unwrap_or_else(|| {
                    format!(
                        "R{} {}",
                        self.run,
                        d.ac.as_ref().map_or("", |a| &a.compound)
                    )
                });
            push(
                &mut self.runs,
                Run {
                    id,
                    partial: !exit,
                    ..Default::default()
                },
                12,
            );
        }
        if let Some(pair) = d.air_temp_c.zip(d.road_temp_c) {
            self.ambient.get_or_insert(pair);
        }
        if self.lap.number != n {
            let continuous = self.lap.number > 0 && self.lap.number + 1 == n;
            if continuous {
                self.finish(history);
            }
            self.lap = LapData {
                number: n,
                partial: pos.is_none_or(|v| v > 0.025) || (!continuous && n > 1),
                since: Some(0),
                ..Default::default()
            };
            self.prior = None;
        }
        if self.best.as_ref().is_some_and(|b| {
            history
                .iter()
                .any(|l| l.lap == b.number && l.valid == Some(false))
        }) {
            self.best = None;
            self.best_ms = None;
        }
        if pit != Some(false) {
            self.lap.partial = true;
            self.lights = [None; 2];
            return;
        }
        let Some(pos) = pos else {
            self.pause();
            return;
        };
        let l = &mut self.lap;
        let old = l.position.replace(pos);
        if old.is_some_and(|v| !(-0.002..=0.035).contains(&(pos - v)) && !(v > 0.98 && pos < 0.02))
        {
            l.partial = true;
            l.since = None;
            self.prior = None;
            l.active = [false; 2];
        }
        let z = ((pos * 20.) as usize).min(19);
        let b = ((pos * 100.) as usize).min(99);
        if let Some(prev) = old {
            let last = ((prev * 20.) as usize).min(19);
            if z != last {
                if z == last + 1
                    && let Some((now, start)) = d.current_lap_ms.zip(l.since)
                {
                    l.zones[last].duration = (now > start).then_some(now - start);
                }
                l.since = d.current_lap_ms;
                l.direction = 0;
            }
        }
        l.speed.resize(100, None);
        if let Some(v) = d.speed_kmh {
            let k = v.round() as u16;
            // Store only actual forward crossings, never the first point after a jump.
            if let Some(prev) = old.filter(|&p| pos >= p && pos - p < 0.015) {
                let mark = b as f32 / 100.;
                if (prev < mark && pos >= mark) || (b == 0 && prev < 0.001) {
                    l.speed[b].get_or_insert(k);
                }
            }
            let section = &mut l.zones[z];
            section.entry.get_or_insert(k);
            section.exit = Some(k);
            if section.min.is_none_or(|m| m > k) {
                section.min = Some(k);
                section.gear = d.gear;
            }
        }
        if self.delta_base != d.best_lap_ms {
            self.delta_base = d.best_lap_ms;
            l.delta.clear();
        }
        l.delta.resize(100, None);
        l.delta[b] = d.delta_ms;
        if let Some(p) = d
            .cars
            .as_ref()
            .and_then(|v| v.iter().find(|c| c.player))
            .map(|c| c.point)
        {
            let bucket = ((pos * 400.) as usize).min(399);
            if l.line.last().is_none_or(|v| v.0 < bucket) {
                l.line.push((bucket, p.x, p.y));
            }
        }
        for (i, light) in std::mem::take(&mut self.lights).iter().enumerate() {
            let mark = (pos * 10000.) as u16;
            if *light == Some(true) {
                if l.active[i]
                    && let Some(e) = l.assist[i].last_mut()
                {
                    e.1 = mark;
                } else if l.assist[i].len() < 160 {
                    l.assist[i].push((mark, mark));
                }
            }
            l.active[i] = *light == Some(true);
        }
        for i in 0..4 {
            l.wheels[i].sample(d, i, z, dt, t);
            if let Some((p, c)) = d
                .pressure_psi
                .and_then(|v| v[i])
                .zip(d.tyre_temp_c.and_then(|v| v[i]))
            {
                l.tyres[i].0 += p;
                l.tyres[i].1 += c;
                l.tyres[i].2 += 1;
            }
        }
        let Some(((g, r), (br, gas))) = d.gear.zip(d.rpm).zip(d.brake.zip(d.throttle)) else {
            self.prior = None;
            return;
        };
        if let Some(s) = d.steering {
            let dir = (s - l.steer).signum() as i8;
            if (s - l.steer).abs() > 0.035 {
                if s.abs() > 0.075 && l.steer.signum() == s.signum() && l.direction == -dir {
                    l.zones[z].corrections += 1;
                }
                l.direction = dir;
                l.steer = s;
            }
        }
        if let Some((gear, rpm, brake, throttle)) = self.prior.replace((g, r, br, gas)) {
            if g != gear {
                l.shift_time = t;
                if g == gear + 1 && gear >= 1 {
                    push(&mut l.shifts, (g, rpm, r), 10)
                }
            }
            let rpm_bin = (r / 100) * 100;
            if let Some(bin) = l.rpm.iter_mut().find(|v| v.0 == rpm_bin) {
                bin.1 += dt;
            } else {
                l.rpm.push((rpm_bin, dt));
            }
            if brake < 0.12 && br >= 0.12 {
                l.zones[z].brake.get_or_insert(pos);
                l.release.clear();
                l.throttle_start = None;
            }
            if br < brake && brake > 0.02 {
                push(
                    &mut l.release,
                    (t, (br * 100.) as u8, (l.steer * 100.) as i8),
                    40,
                );
                l.throttle_start.get_or_insert(t);
            }
            if let Some(start) = l.throttle_start {
                if gas >= 0.98 && throttle < 0.98 {
                    l.zones[z].full = Some(t - start);
                }
                if throttle >= 0.85 && gas < 0.85 && br < 0.05 && t - l.shift_time > 400 {
                    l.zones[z].lifts += 1;
                }
            }
            if t - l.shift_time > 250 && d.speed_kmh.is_some_and(|s| s > 10.) {
                l.driving += dt;
                let mode = if gas < 0.03 && br < 0.03 {
                    l.coast += dt;
                    1
                } else if gas > 0.06 && br > 0.06 {
                    l.overlap += dt;
                    2
                } else {
                    0
                };
                if mode != 0 {
                    if let Some(v) = l.transitions.back_mut().filter(|v| v.0 == mode && v.1 == z) {
                        v.2 += dt;
                    } else {
                        push(&mut l.transitions, (mode, z, dt), 48);
                    }
                }
            }
        }
    }
    pub(super) fn snapshot(
        &mut self,
        d: &Metrics,
        stats: &Stats,
        rows: &[Driver],
        t: u64,
    ) -> Value {
        let leader = rows.iter().find(|r| r.position == Some(1));
        let continuous = self.board_t.replace(t).is_some_and(|last| t - last < 1000);
        let crossing =
            self.trace_lap != d.lap && self.trace_lap.zip(d.lap).is_some_and(|(a, b)| b == a + 1);
        self.trace_lap = d.lap;
        self.change("P", d.position.map(|p| p.to_string()), t, 0);
        self.change("FLAG", d.flag.map(str::to_string), t, 0);
        self.change(
            "BEST",
            stats
                .session_best_ms
                .map(|v| format!("{:.3}", v as f64 / 1000.)),
            t,
            0,
        );
        self.change(
            "P1",
            leader.map(|r| format!("#{}", r.number.unwrap_or(r.id))),
            t,
            0,
        );
        for (k, v) in [
            ("TC", d.tc_level),
            ("ABS", d.abs_level),
            ("MAP", d.engine_map),
        ] {
            self.change(k, v.map(|n| n.to_string()), t, 1);
        }
        if let Some(ac) = &d.ac {
            for (k, v) in [
                ("TC%", ac.tc_limit_pct),
                ("ABS%", ac.abs_limit_pct),
                ("BB", ac.brake_bias_pct),
            ] {
                self.change(k, v.map(|n| format!("{n:.1}")), t, 1);
            }
            self.change("GRIP", ac.grip_pct.map(|v| format!("{v:.1}%")), t, 2);
        } else {
            self.change("GRIP", d.grip.map(str::to_string), t, 2);
            self.change("RAIN", d.rain.map(str::to_string), t, 2);
        }
        if !continuous {
            self.leader_lap = None;
            self.lead = None;
        }
        let leader_gap = rows.iter().find(|r| r.player).and_then(|r| r.gap_ms);
        self.visitors
            .retain(|id, _| rows.iter().any(|r| r.id == *id));
        for row in rows {
            let s = self.visitors.entry(row.id).or_default();
            s.player = row.player;
            s.number = row.number;
            if !continuous {
                s.pit = None;
                s.lap = None;
                s.entered = None;
            }
            if row.position == Some(1)
                && let Some(n) = row.laps
            {
                if self.leader_lap == Some(n - 1) {
                    self.streak = if self.lead == Some(row.id) {
                        self.streak + 1
                    } else {
                        1
                    };
                    self.lead = Some(row.id);
                    s.led += 1;
                    s.longest = s.longest.max(self.streak);
                }
                self.leader_lap = Some(n);
            }
            if row.in_pit != s.pit {
                if s.pit == Some(false) && row.in_pit == Some(true) {
                    s.entered = Some(t);
                    s.exited = None;
                } else if row.in_pit == Some(false) && s.pit == Some(true) {
                    if let Some(start) = s.entered.take() {
                        push(&mut s.visits, (row.laps, t - start), 8);
                    }
                    s.exited = row.laps;
                } else {
                    s.entered = None;
                }
                s.pit = row.in_pit;
            }
            s.stint = row.laps.zip(s.exited).map(|(l, e)| l - e);
            if row.laps.zip(s.lap).is_some_and(|(n, last)| n == last + 1)
                && row.last_valid == Some(true)
                && row.in_pit == Some(false)
                && let Some(time) = row.last_lap_ms.filter(|v| *v > 0)
            {
                push(&mut s.pace, time, 4);
            }
            s.lap = row.laps;
            if crossing
                && continuous
                && let Some(n) = d.lap
            {
                let gap = row
                    .gap_ms
                    .zip(leader_gap)
                    .filter(|_| row.lap_diff == Some(0))
                    .map(|(r, p)| r - p);
                push(
                    &mut s.trace,
                    (
                        n - 1,
                        row.position,
                        gap,
                        row.in_pit == Some(true)
                            || s.visits.back().is_some_and(|x| x.0 == row.laps),
                    ),
                    16,
                );
            }
        }
        let mut closing = [None; 2];
        let mut nearest = [f32::INFINITY; 2];
        let mut seen = HashMap::new();
        for r in d.radar.iter().flatten().filter(|r| r.y.abs() > 2.) {
            let i = usize::from(r.y < 0.);
            let dist = r.y.hypot(r.x);
            seen.insert(r.id, (dist, t));
            if dist >= nearest[i] {
                continue;
            }
            nearest[i] = dist;
            closing[i] = self.previous.get(&r.id).and_then(|(old, stamp)| {
                let dt = t - stamp;
                let rate = (old - dist) * 1000. / dt as f32;
                ((50..=500).contains(&dt) && rate.abs() < 120.).then_some((r.id, rate))
            });
        }
        self.previous = seen;
        let l = &self.lap;
        let reference = self.best.as_ref();
        json!({
            "closing":closing,"rivals":self.visitors,"feed":self.log,
            "leader":leader.and_then(|r|r.progress),"runs":self.runs,
            "lane":self.entered.map(|s|t-s),"tyres":self.tyres,
            "heat":l.wheels.iter().map(|w|(&w.heat,&w.cool)).collect::<Vec<_>>(),
            "slip":l.wheels.iter().map(|w|&w.slip).collect::<Vec<_>>(),
            "travel":l.wheels.iter().map(|w|(w.low,w.high,&w.travel)).collect::<Vec<_>>(),
            "setup":self.settings,"delta":l.delta,"assist":l.assist,
            "zones":l.zones,"reference":reference.map(|r|&r.zones),
            "release":l.release,"pedals":[l.coast,l.overlap,l.driving],"transitions":l.transitions,
            "shifts":l.shifts,"rpms":l.rpm,"line":l.line,"refLine":reference.map(|r|&r.line),
            "speeds":self.speeds,"top":self.top,"current":l.speed,"ambient":self.ambient,"climate":self.climate
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn car() -> Metrics {
        Metrics {
            lap: Some(1),
            progress: Some(0.),
            gear: Some(3),
            rpm: Some(7600),
            steering: Some(0.),
            throttle: Some(0.95),
            brake: Some(0.),
            speed_kmh: Some(155.),
            in_pit_lane: Some(false),
            brake_temp_c: Some([Some(810.), Some(720.), None, None]),
            ..Default::default()
        }
    }

    #[test]
    fn short_interventions_and_concurrent_events_survive_until_the_next_graphics_frame() {
        let mut state = Observations::default();
        let mut data = car();
        state.lights([Some(true), Some(false)]);
        state.lights([Some(false), Some(true)]);
        state.lights([Some(false); 2]);
        state.observe(&data, 0, Some(false), &VecDeque::new());
        data.progress = Some(0.01);
        state.lights([Some(true); 2]);
        state.observe(&data, 100, Some(false), &VecDeque::new());
        assert_eq!(state.lap.assist, [vec![(0, 100)], vec![(0, 100)]]);
        state.pause();
        state.observe(&data, 100, Some(false), &VecDeque::new());
        assert_eq!(state.lap.assist[0].len(), 1);
        assert!(state.lap.partial);
        data.lap = Some(2);
        data.progress = Some(0.);
        state.observe(&data, 110, Some(false), &VecDeque::new());
        assert!(state.lap.assist.iter().all(Vec::is_empty));
        assert!(state.best.is_none());
    }

    #[test]
    fn timing_respects_pauses_sensor_gaps_and_pit_transitions() {
        let mut state = Observations::default();
        let mut d = car();
        state.observe(&d, 10, Some(false), &VecDeque::new());
        d.gear = Some(4);
        d.rpm = Some(5700);
        d.progress = Some(0.01);
        state.observe(&d, 110, Some(false), &VecDeque::new());
        assert_eq!(state.lap.shifts.back(), Some(&(4, 7600, 5700)));
        assert_eq!(state.lap.speed[1], Some(155));
        assert_eq!(state.lap.wheels[0].heat.iter().skip(75).sum::<u64>(), 100);
        assert!(state.lap.wheels[2].heat.is_empty());
        state.pause();
        d.in_pit_lane = Some(true);
        state.observe(&d, 110, Some(true), &VecDeque::new());
        let a = state.snapshot(&d, &Stats::default(), &[], 210);
        assert_eq!(a["lane"], 100);
        assert_eq!(state.lap.wheels[0].heat.iter().sum::<u64>(), 100);
        d.in_pit_lane = Some(false);
        state.observe(&d, 210, Some(false), &VecDeque::new());
        assert_eq!(state.runs.len(), 2);
        assert!(state.entered.is_none());
    }

    #[test]
    fn a_partial_lap_cannot_become_a_reference_and_a_late_invalidation_removes_it() {
        let mut state = Observations::default();
        let mut d = car();
        let mut history = VecDeque::new();
        for n in 1..=2 {
            d.lap = Some(n);
            d.progress = Some(if n == 1 { 0.6 } else { 0. });
            for i in 0..100 {
                d.progress = Some((i as f32 / 100.).max(if n == 1 { 0.6 } else { 0. }));
                d.current_lap_ms = Some(i * 1000);
                state.observe(&d, ((n - 1) * 100 + i) as u64 * 30, Some(false), &history);
            }
            history.push_back(Lap {
                lap: n,
                time_ms: Some(100000),
                valid: Some(true),
                ..Default::default()
            });
            assert!(state.best.is_none());
        }
        d.lap = Some(3);
        d.progress = Some(0.);
        state.observe(&d, 6000, Some(false), &history);
        assert_eq!(state.best_ms, Some(100000));
        history.back_mut().unwrap().valid = Some(false);
        state.observe(&d, 6010, Some(false), &history);
        assert!(state.best.is_none());
    }
}
