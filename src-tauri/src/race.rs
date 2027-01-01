//! Session data is sampled independently of desktop and mobile layouts.
//! Keep raw observations optional. In particular a missing competitor is
//! never replaced by a synthetic grid slot or a projected lap time.
use super::{Metrics, PageView};
use crate::{
    platform::{Simulator, wide_field},
    telemetry::now_ms,
};
use serde::{Serialize, Serializer};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
};

#[path = "observations.rs"]
mod observations;

static SOURCES: Mutex<[(u64, &str); 2]> = Mutex::new([(0, "waiting"); 2]);

pub fn leaderboard_status(simulator: Simulator) -> &'static str {
    let (at, status) = SOURCES.lock().unwrap()[usize::from(simulator == Simulator::Competizione)];
    if now_ms().saturating_sub(at) <= 1500 {
        status
    } else {
        "waiting"
    }
}

#[derive(Default)]
pub struct Subscription {
    pub enabled: bool,
    pub standings: bool,
    pub history: bool,
    pub weather: bool,
    pub sections: std::collections::BTreeSet<&'static str>,
}

impl Subscription {
    pub fn include(&mut self, key: &str) {
        match key {
            "leaderboard" | "relative" | "battle" => self.standings = true,
            "lap-history" | "race-pace" | "fuel-per-lap" => self.history = true,
            "weather-pro" => self.weather = true,
            "side-lights" => { }
            "closing-speed" => { self.sections.extend(["closing"]); }
            "battle-pack" => { self.standings = true; }
            "pace-spread" => { self.standings = true; }
            "gap-chart" => { self.standings = true; self.sections.extend(["rivals"]); }
            "catch-time" => { self.standings = true; self.history = true; self.sections.extend(["rivals"]); }
            "clear-track" => { self.standings = true; }
            "position-chart" => { self.standings = true; self.sections.extend(["rivals"]); }
            "qualifying-exit" => { }
            "target-position" => { self.standings = true; }
            "race-feed" => { self.sections.extend(["feed"]); }
            "laps-led" => { self.standings = true; self.sections.extend(["rivals"]); }
            "pace-plan" => { self.history = true; }
            "clean-run" => { self.history = true; }
            "extra-lap" => { self.standings = true; self.sections.extend(["leader"]); }
            "stint-compare" => { self.sections.extend(["runs"]); }
            "fuel-margin" => { }
            "fuel-target" => { }
            "fuel-window" => { }
            "stint-limit" => { self.sections.extend(["runs"]); }
            "pit-visits" => { self.standings = true; self.sections.extend(["rivals"]); }
            "pit-rejoin" => { self.standings = true; }
            "pit-entry" => { }
            "pit-minimum" => { self.sections.extend(["lane"]); }
            "pressure-target" => { }
            "tyre-warmup" => { self.sections.extend(["tyres"]); }
            "pressure-drop" => { self.sections.extend(["tyres"]); }
            "set-log" => { self.sections.extend(["runs"]); }
            "brake-heat" => { self.sections.extend(["heat"]); }
            "slip-zones" => { self.sections.extend(["slip"]); }
            "travel-zones" => { self.sections.extend(["travel"]); }
            "setup-log" => { self.sections.extend(["setup"]); }
            "delta-trace" => { self.sections.extend(["delta"]); }
            "assist-trace" => { self.sections.extend(["assist"]); }
            "brake-point" => { self.sections.extend(["zones","reference"]); }
            "brake-release" => { self.sections.extend(["release"]); }
            "throttle-exit" => { self.sections.extend(["zones","reference"]); }
            "pedal-transition" => { self.sections.extend(["pedals","transitions"]); }
            "shift-log" => { self.sections.extend(["shifts","rpms"]); }
            "steering-corrections" => { self.sections.extend(["zones"]); }
            "corner-notes" => { }
            "time-loss" => { self.sections.extend(["zones","reference"]); }
            "racing-line" => { self.sections.extend(["line","refLine"]); }
            "corner-speed" => { self.sections.extend(["zones","reference"]); }
            "speed-trap" => { self.sections.extend(["speeds","top","current"]); }
            "grid-check" => { }
            "pace-fuel" => { self.history = true; }
            "weather-change" => { self.sections.extend(["ambient","climate"]); }
            "track-info" | "session-info" | "race-strategy" | "position-change" | "stint-time"
            | "pit-time" | "lap-comparison" | "consistency" | "best-sectors" => {}
            _ => return,
        }
        self.enabled = true;
    }
}

#[derive(Default)]
pub(super) struct History(VecDeque<(f64, u64)>);

impl History {
    pub(super) fn push(&mut self, progress: f64, now: u64) {
        let mut next = progress;
        if let Some(&(last, ms)) = self.0.back() {
            let step = distance(last, progress);
            if now.saturating_sub(ms) > 250 || !(-0.0001..=0.05).contains(&step) {
                self.0.clear();
            } else {
                next = last + step.max(0.);
            }
        }
        self.0.push_back((next, now));
        while self
            .0
            .front()
            .is_some_and(|&(_, t)| now.saturating_sub(t) > 90_000)
        {
            self.0.pop_front();
        }
    }

    // When did the leading car pass the point now occupied by the trailing car?
    pub(super) fn gap(&self, lead: f64, now: u64) -> Option<i32> {
        if lead == 0. {
            return Some(0);
        }
        let target = self.0.back()?.0 - lead;
        let i = self.0.partition_point(|&(p, _)| p < target);
        let &(end, t1) = self.0.get(i)?;
        let time = if end == target {
            t1
        } else {
            let &(start, t0) = self.0.get(i.checked_sub(1)?)?;
            t0 + ((t1 - t0) as f64 * (target - start) / (end - start)).round() as u64
        };
        i32::try_from(now.checked_sub(time)?).ok()
    }
}

// Shortest signed distance in laps, including across the timing line.
pub(super) fn distance(from: f64, to: f64) -> f64 {
    (to - from + 0.5).rem_euclid(1.) - 0.5
}

type Sectors = [Option<i32>; 3];

#[derive(Default, Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::telemetry) struct Driver {
    pub id: i32,
    pub player: bool,
    pub name: Option<String>,
    pub number: Option<i32>,
    pub position: Option<i32>,
    pub laps: Option<i32>,
    pub last_lap_ms: Option<i32>,
    pub best_lap_ms: Option<i32>,
    pub in_pit: Option<bool>,
    pub gap_ms: Option<i32>,
    pub lap_diff: Option<i32>,
    pub relative_m: Option<f64>,
    pub relative_ms: Option<i32>,
    #[serde(skip)]
    pub progress: Option<f64>,
    #[serde(skip)]
    pub last_sectors: Sectors,
    #[serde(skip)]
    pub last_valid: Option<bool>,
}

impl Driver {
    fn distance(&self) -> Option<f64> {
        Some(self.laps? as f64 + self.progress?)
    }
}

pub(super) fn intervals(
    rows: &mut [Driver],
    player: i32,
    history: &HashMap<i32, History>,
    now: u64,
    race: bool,
) {
    let reference = rows
        .iter()
        .find(|r| r.id == player)
        .and_then(|r| r.progress);
    let leader = rows.iter().find(|r| r.position == Some(1));
    let leader_progress = leader.and_then(|r| Some((r.id, r.distance()?)));
    let best = leader.and_then(|r| r.best_lap_ms);
    for row in rows {
        row.gap_ms = if race {
            leader_progress.and_then(|(id, at)| {
                let lead = at - row.distance()?;
                if !(0.0..1.0).contains(&lead) {
                    return None;
                }
                history.get(&id)?.gap(lead, now)
            })
        } else {
            row.best_lap_ms
                .zip(best)
                .map(|(time, best)| time - best)
                .filter(|&gap| gap >= 0)
        };
        if let Some((from, to)) = reference.zip(row.progress) {
            let delta = distance(from, to);
            let id = if delta < 0. { player } else { row.id };
            row.relative_ms = history
                .get(&id)
                .and_then(|h| h.gap(delta.abs(), now))
                .map(|ms| if delta < 0. { -ms } else { ms });
        }
    }
}

pub(in crate::telemetry) struct Board {
    pub status: &'static str,
    pub updated: u64,
    pub rows: Vec<Driver>,
    pub track_length_m: Option<f32>,
    pub session_best_ms: Option<i32>,
}

impl Default for Board {
    fn default() -> Self {
        Self {
            status: "waiting",
            updated: 0,
            rows: Vec::new(),
            track_length_m: None,
            session_best_ms: None,
        }
    }
}

#[derive(Default)]
pub(in crate::telemetry) struct Info {
    original: bool,
    track_name: Option<String>,
    track_length_m: Option<f32>,
    tank_capacity_liters: Option<f32>,
    player: Option<String>,
    sectors: Option<i32>,
}

impl Info {
    pub(in crate::telemetry) fn read(raw: &[u8], original: bool, track: &(String, String)) -> Self {
        let p = PageView(raw);
        let full = format!(
            "{} {}",
            wide_field(&raw[200..266]),
            wide_field(&raw[266..332])
        );
        let name = if full.trim().is_empty() {
            wide_field(&raw[332..398])
        } else {
            full.trim().into()
        };
        let track = if track.1.is_empty() {
            track.0.clone()
        } else {
            format!("{} · {}", track.0, track.1)
        };
        Self {
            original,
            track_name: (!track.is_empty()).then_some(track),
            track_length_m: original.then(|| p.real(520, 50.0..=200_000.0)).flatten(),
            tank_capacity_liters: p.real(416, 0.1..=1_000.0),
            player: (!name.is_empty()).then_some(name),
            sectors: p.integer(400, 1..=16),
        }
    }
}

#[derive(Default, Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Stats {
    sequence: u64,
    track_name: Option<String>,
    track_length_m: Option<f32>,
    tank_capacity_liters: Option<f32>,
    session_type: Option<&'static str>,
    total_laps: Option<i32>,
    remaining_laps: Option<i32>,
    session_best_ms: Option<i32>,
    position_change: Option<i32>,
    stint_ms: Option<u64>,
    pit_ms: Option<u64>,
    fuel_to_finish: Option<f32>,
    fuel_to_add: Option<f32>,
    estimated_laps: Option<f32>,
    average_lap_ms: Option<i32>,
    consistency_ms: Option<i32>,
    best_sectors_ms: Sectors,
}

#[derive(Default, Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Lap {
    lap: i32,
    time_ms: Option<i32>,
    sectors_ms: Sectors,
    valid: Option<bool>,
    fuel_liters: Option<f32>,
    position: Option<i32>,
}

impl Lap {
    fn update_bests(&self, sectors: &mut Sectors) {
        if self.valid == Some(true) {
            for (best, time) in sectors.iter_mut().zip(self.sectors_ms) {
                if let Some(t) = time {
                    *best = Some(best.unwrap_or(t).min(t));
                }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Weather {
    age_sec: u64,
    air_temp_c: Option<f32>,
    road_temp_c: Option<f32>,
}

#[derive(Debug, PartialEq, Serialize)]
struct Data {
    #[serde(flatten)]
    stats: Stats,
    analysis: Value,
    standings: Vec<Driver>,
    history: Vec<Lap>,
    weather: Vec<Weather>,
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::telemetry) struct Packet(Arc<Data>);

impl Serialize for Packet {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl Packet {
    pub(in crate::telemetry) fn sequence(&self) -> u64 {
        self.0.stats.sequence
    }
    pub(super) fn selected(&self, sub: &Subscription) -> Value {
        let mut data = json!(self.0.stats);
        if !sub.sections.is_empty() {
            data["analysis"] = Value::Object(sub.sections.iter().map(|&name| {
                (name.into(),self.0.analysis[name].clone())
            }).collect());
        }
        if sub.standings {
            data["standings"] = json!(self.0.standings);
        }
        if sub.history {
            data["history"] = json!(self.0.history);
        }
        if sub.weather {
            data["weather"] = json!(self.0.weather);
        }
        data
    }
}

#[derive(Default)]
struct Current {
    number: i32,
    valid: Option<bool>,
    sector: Option<i32>,
    splits: Sectors,
    fuel: Option<f32>,
    progress: Option<f32>,
    distance: f32,
}

impl Current {
    fn observe(&mut self, data: &Metrics, pit: Option<bool>) {
        if self.valid != Some(false) {
            self.valid = data.valid_lap;
        }
        if let Some((from, to)) = self.sector.zip(data.sector)
            && to == from + 1
            && (1..=3).contains(&from)
        {
            self.splits[from as usize - 1] = data.sector_ms;
        }
        self.sector = data.sector;
        if pit != Some(false) || data.fuel_liters.is_none() {
            self.fuel = None;
        }
        if let Some((from, to)) = self.progress.zip(data.progress) {
            let step = to - from - (to - from).round();
            if step.abs() <= 0.05 {
                self.distance += step;
            } else {
                self.fuel = None;
            }
        } else if self.progress.is_some() {
            self.fuel = None;
        }
        self.progress = data.progress;
    }

    fn finish(&self, data: &Metrics, sectors: Option<i32>) -> Lap {
        let mut splits = self.splits;
        if sectors == self.sector
            && let Some(n @ 1..=3) = sectors
        {
            let index = n as usize - 1;
            let elapsed: Option<i32> = splits[..index].iter().copied().sum();
            splits[index] = data
                .last_lap_ms
                .zip(elapsed)
                .map(|(t, e)| t - e)
                .filter(|&t| t > 0);
        }
        let fuel_liters = self
            .fuel
            .zip(data.fuel_liters)
            .map(|(before, after)| before - after)
            .filter(|&fuel| {
                (0.01..=100.0).contains(&fuel) && (0.95..=1.05).contains(&self.distance)
            });
        Lap {
            lap: self.number,
            time_ms: data.last_lap_ms,
            sectors_ms: splits,
            valid: self.valid,
            fuel_liters,
            position: data.position,
        }
    }
}

#[derive(Default)]
pub(in crate::telemetry) struct State {
    next: u64,
    last: Option<u64>,
    clock: u64,
    first_position: Option<i32>,
    pit: Option<bool>,
    segment_start: Option<u64>,
    last_pit: Option<u64>,
    current: Current,
    history: VecDeque<Lap>,
    weather: VecDeque<(u64, Weather)>,
    archived_bests: Sectors,
    analysis: observations::Observations,
}

impl State {
    pub(in crate::telemetry) fn lights(&mut self, values:[Option<bool>;2]){
        self.analysis.lights(values);
    }

    pub(in crate::telemetry) fn pause(&mut self) {
        self.analysis.pause();
        self.last = None;
        self.next = 0;
        self.current.fuel = None;
        self.current.progress = None;
    }

    pub(in crate::telemetry) fn observe(
        &mut self,
        data: &mut Metrics,
        info: &Info,
        page: &PageView<'_>,
        pit: Option<bool>,
        now: u64,
        get_board: impl FnOnce(i32, bool) -> Board,
    ) {
        let first = self.last.is_none();
        if let Some(last) = self.last.replace(now) {
            self.clock += now.saturating_sub(last).min(350);
        }
        if pit != self.pit {
            if self.pit == Some(true) && pit == Some(false) {
                self.last_pit = self.segment_start.map(|start| self.clock - start);
            }
            self.segment_start = if self.pit.is_some() || pit == Some(false) {
                Some(self.clock)
            } else {
                None
            };
            self.pit = pit;
        }
        if let Some(p) = data.position {
            self.first_position.get_or_insert(p);
        }
        if let Some(lap) = data.lap {
            if lap != self.current.number {
                if !first && lap == self.current.number + 1 && self.current.number > 0 {
                    self.history
                        .push_back(self.current.finish(data, info.sectors));
                    if self.history.len() > 40 {
                        self.history
                            .pop_front()
                            .unwrap()
                            .update_bests(&mut self.archived_bests);
                    }
                }
                self.current = Current {
                    number: lap,
                    fuel: data.fuel_liters,
                    ..Default::default()
                };
            }
            self.current.observe(data, pit);
        }
        if self.clock
            >= self
                .weather
                .back()
                .map(|(t, _)| t + 10_000)
                .unwrap_or_default()
            && (data.air_temp_c.is_some() || data.road_temp_c.is_some())
        {
            self.weather.push_back((
                self.clock,
                Weather {
                    age_sec: 0,
                    air_temp_c: data.air_temp_c,
                    road_temp_c: data.road_temp_c,
                },
            ));
            if self.weather.len() > 61 {
                self.weather.pop_front();
            }
        }
        self.analysis.observe(data,self.clock,pit,&self.history);
        if now < self.next && data.race.is_some() {
            return;
        }
        self.next = now + 250;
        let kind = page.integer(8, 0..=8);
        let player = if info.original {
            0
        } else {
            page.integer(1216, 0..=65535).unwrap_or(-1)
        };
        let race = kind == Some(2);
        let mut board = get_board(player, race);
        if board.status == "live" && now.saturating_sub(board.updated) > 1500 {
            board = Board::default();
        }
        SOURCES.lock().unwrap()[usize::from(!info.original)] = (now, board.status);
        let length = board.track_length_m.or(info.track_length_m);
        let mut stats = Stats {
            sequence: {
                static SEQ: AtomicU64 = AtomicU64::new(1);
                SEQ.fetch_add(1, Ordering::Relaxed)
            },
            track_name: info.track_name.clone(),
            track_length_m: length,
            tank_capacity_liters: info.tank_capacity_liters,
            session_type: kind.map(|n| {
                [
                    "practice",
                    "qualifying",
                    "race",
                    "hotlap",
                    "timeAttack",
                    "drift",
                    "drag",
                    "hotstint",
                    "hotlapSuperpole",
                ][n as usize]
            }),
            session_best_ms: board.session_best_ms,
            position_change: self
                .first_position
                .zip(data.position)
                .map(|(first, p)| first - p),
            stint_ms: self
                .segment_start
                .filter(|_| pit == Some(false))
                .map(|start| self.clock - start),
            pit_ms: if pit == Some(true) {
                self.segment_start.map(|start| self.clock - start)
            } else {
                self.last_pit
            },
            ..Default::default()
        };
        let rows = &mut board.rows;
        if let Some(row) = rows.iter_mut().find(|r| r.id == player) {
            row.player = true;
            if row.name.is_none() {
                row.name = info.player.clone();
            }
            if let Some(lap) = self.history.back_mut()
                && row.laps == Some(lap.lap)
                && row.last_lap_ms.is_some()
                && (lap.time_ms.is_none() || row.last_lap_ms == lap.time_ms)
            {
                lap.time_ms = row.last_lap_ms;
                if row.last_valid.is_some() {
                    lap.valid = row.last_valid;
                }
                for (value, recorded) in lap.sectors_ms.iter_mut().zip(row.last_sectors) {
                    if recorded.is_some() {
                        *value = recorded;
                    }
                }
            }
            row.position = row.position.or(data.position);
            row.last_lap_ms = row.last_lap_ms.or(data.last_lap_ms);
            row.best_lap_ms = row.best_lap_ms.or(data.best_lap_ms);
            row.laps = row.laps.or(data.lap.map(|n| n - 1));
            row.in_pit = row.in_pit.or(pit);
            row.progress = row.progress.or(data.progress.map(f64::from));
        } else if data.position.is_some() || data.lap.is_some() {
            rows.push(Driver {
                id: player,
                player: true,
                name: info.player.clone(),
                position: data.position,
                laps: data.lap.map(|n| n - 1),
                last_lap_ms: data.last_lap_ms,
                best_lap_ms: data.best_lap_ms,
                in_pit: pit,
                progress: data.progress.map(f64::from),
                ..Default::default()
            });
        }
        if info.original && board.status == "live" {
            stats.session_best_ms = rows.iter().filter_map(|r| r.best_lap_ms).min();
        }
        let own = rows
            .iter()
            .find(|r| r.player)
            .and_then(|r| Some((r.progress?, r.laps)));
        for row in rows.iter_mut() {
            if let Some(((from, laps), to)) = own.zip(row.progress) {
                let delta = distance(from, to);
                row.relative_m = length.map(|m| delta * f64::from(m));
                if race {
                    row.lap_diff = row
                        .laps
                        .zip(laps)
                        .map(|(n, p)| n - p + (to - from - delta).round() as i32);
                }
            }
        }
        rows.sort_by_key(|r| (r.position.unwrap_or(i32::MAX), r.id));
        self.statistics(&mut stats);
        if race {
            strategy(&mut stats, data, page, info.original);
        }
        data.race = Some(Packet(Arc::new(Data {
            analysis: self.analysis.snapshot(data,&stats, &board.rows,self.clock),
            stats,
            standings: board.rows,
            history: self.history.iter().cloned().collect(),
            weather: self
                .weather
                .iter()
                .map(|(t, w)| Weather {
                    age_sec: (self.clock - t) / 1000,
                    ..w.clone()
                })
                .collect(),
        })));
    }

    fn statistics(&self, stats: &mut Stats) {
        // Broadcasting can correct the latest lap after the timing line.
        // Only laps outside the correction window contribute immutable bests.
        stats.best_sectors_ms = self.archived_bests;
        let mut times = Vec::new();
        for lap in self.history.iter().rev().filter(|l| l.valid != Some(false)) {
            if let Some(time) = lap.time_ms
                && times.len() < 5
            {
                times.push(time as f64);
            }
            lap.update_bests(&mut stats.best_sectors_ms);
        }
        if times.len() >= 2 {
            let avg = times.iter().sum::<f64>() / times.len() as f64;
            stats.average_lap_ms = Some(avg.round() as i32);
            let variance =
                times.iter().map(|t| (t - avg).powi(2)).sum::<f64>() / times.len() as f64;
            stats.consistency_ms = Some(variance.sqrt().round() as i32);
        }
    }
}

fn strategy(stats: &mut Stats, data: &Metrics, page: &PageView<'_>, original: bool) {
    // ACC's lap count in the graphics page is not a scheduled race distance.
    if original {
        stats.total_laps = page.integer(172, 1..=10_000);
        stats.remaining_laps = stats
            .total_laps
            .zip(data.lap)
            .map(|(total, current)| (total - current + 1).max(0));
    }
    let Some(progress) = data.progress else {
        return;
    };
    stats.estimated_laps = if let Some(remaining) = stats.remaining_laps {
        Some((remaining as f32 - progress).max(0.))
    } else {
        data.session_ms
            .zip(stats.average_lap_ms)
            .filter(|&(ms, pace)| ms > 0 && pace > 0)
            .map(|(ms, pace)| (ms as f32 / pace as f32 + progress).ceil() - progress)
    };
    stats.fuel_to_finish = stats
        .estimated_laps
        .zip(data.fuel_per_lap)
        .map(|(laps, used)| laps * used);
    stats.fuel_to_add = stats
        .fuel_to_finish
        .zip(data.fuel_liters)
        .map(|(required, left)| (required - left).max(0.));
}

#[cfg(test)]
impl Packet {
    pub(in crate::telemetry) fn test_grid() -> Self {
        Self(Arc::new(Data {
            stats: Stats {
                session_type: Some("race"),
                total_laps: Some(50),
                remaining_laps: Some(10),
                session_best_ms: Some(89_800),
                ..Stats::default()
            },
            analysis: Value::Null,
            standings: (0..60)
                .map(|id| Driver {
                    id,
                    player: id == 10,
                    name: Some(format!("Test Driver {id}")),
                    number: Some(id + 50),
                    position: Some(id + 1),
                    laps: Some(41),
                    last_lap_ms: Some(90_200 + id),
                    best_lap_ms: Some(89_800 + id),
                    relative_m: Some(f64::from(id - 10) * 30.),
                    gap_ms: Some(id * 1200),
                    relative_ms: Some((id - 10) * 1200),
                    lap_diff: Some(0),
                    in_pit: Some(false),
                    ..Default::default()
                })
                .collect(),
            history: (1..=40)
                .map(|lap| Lap {
                    lap,
                    time_ms: Some(90_000 + lap),
                    valid: Some(true),
                    fuel_liters: Some(2.4),
                    sectors_ms: [30_000, 30_000, 30_000 + lap].map(Some),
                    position: Some(11),
                })
                .collect(),
            weather: Vec::new(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Run explicitly with --release --ignored --nocapture. Simulate one
    // minute at 60 Hz with a full lap history and an ACC-sized grid.
    #[test]
    #[ignore]
    fn measure_mobile_race_payloads() {
        let mut data = player();
        data.speed_kmh = Some(202.5);
        data.gear = Some(5);
        data.rpm = Some(7333);
        data.max_rpm = Some(8300);
        data.fuel_liters = Some(35.0);
        data.fuel_per_lap = Some(2.4);
        data.fuel_laps = Some(14.58);
        data.race = Some(Packet::test_grid());
        for heavy in [false, true] {
            let mut fields = Subscription::default();
            fields.include("lap-history");
            fields.include("leaderboard");
            let mut sizes = Vec::new();
            let mut times = Vec::new();
            for frame in 0..3600 {
                let start = std::time::Instant::now();
                let sample = data.clone().mobile_sample(
                    true,
                    false,
                    heavy && frame % 6 == 0,
                    false,
                    false,
                    (heavy && frame % 15 == 0).then_some(&fields),
                );
                let bytes = rmp_serde::to_vec_named(&sample).unwrap();
                times.push(start.elapsed().as_nanos());
                sizes.push(bytes.len());
            }
            times.sort_unstable();
            println!(
                "history+standings={heavy}, sample bytes/s={}, peak={} bytes, p50={} ns p99={} ns",
                sizes.iter().sum::<usize>() / 60,
                sizes.iter().max().unwrap(),
                times[1800],
                times[3564]
            );
        }
    }

    #[test]
    fn desktop_reuses_classification_until_new_packet_and_clears_on_lost_source() {
        let mut data = player();
        let mut state = State::default();
        let raw = race_page();
        state.observe(
            &mut data,
            &Info::default(),
            &PageView(&raw),
            Some(false),
            20,
            |_, _| Board::default(),
        );
        let mut snapshot = crate::telemetry::Snapshot {
            sample: Some(data),
            ..Default::default()
        };
        let mut output = Value::Null;
        snapshot.hud_sample(&mut output).unwrap();
        let first = output["race"]["sequence"].as_u64().unwrap();
        let rows = output["race"]["standings"].as_array().unwrap().as_ptr();
        snapshot.sample.as_mut().unwrap().speed_kmh = Some(140.0);
        snapshot.hud_sample(&mut output).unwrap();
        assert_eq!(output["speedKmh"], 140.0);
        assert_eq!(
            output["race"]["standings"].as_array().unwrap().as_ptr(),
            rows
        );
        state.observe(
            snapshot.sample.as_mut().unwrap(),
            &Info::default(),
            &PageView(&raw),
            Some(false),
            300,
            |_, _| Board::default(),
        );
        snapshot.hud_sample(&mut output).unwrap();
        assert_ne!(output["race"]["sequence"], first);
        snapshot.sample = None;
        snapshot.hud_sample(&mut output).unwrap();
        assert_eq!(output, Value::Null);
    }
    fn race_page() -> [u8; 1588] {
        let mut bytes = [0; 1588];
        bytes[8] = 2;
        bytes[1216] = 42;
        bytes
    }
    fn player() -> Metrics {
        Metrics {
            lap: Some(2),
            position: Some(3),
            valid_lap: Some(true),
            progress: Some(0.99),
            last_lap_ms: Some(90_000),
            sector: Some(1),
            ..Default::default()
        }
    }

    #[test]
    fn standings_use_rank_not_proximity_and_drop_disconnected_opponents() {
        let mut data = player();
        let mut state = State::default();
        let info = Info {
            track_name: Some("Spa".into()),
            player: Some("Player".into()),
            ..Default::default()
        };
        let raw = race_page();
        let page = PageView(&raw);
        let source = |id, is_race: bool| {
            assert_eq!(id, 42);
            assert!(is_race);
            Board {
                status: "live",
                updated: 500,
                rows: vec![
                    Driver {
                        id: 7,
                        laps: Some(1),
                        progress: Some(0.01),
                        position: Some(12),
                        ..Default::default()
                    },
                    Driver {
                        id: 42,
                        laps: Some(1),
                        progress: Some(0.99),
                        position: Some(3),
                        ..Default::default()
                    },
                    Driver {
                        id: 12,
                        laps: Some(2),
                        progress: Some(0.07),
                        position: Some(1),
                        ..Default::default()
                    },
                ],
                track_length_m: Some(7000.0),
                ..Default::default()
            }
        };
        state.observe(&mut data, &info, &page, Some(false), 500, source);
        let packet = data.race.as_ref().unwrap();
        let rows = &packet.0.standings;
        assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), [12, 42, 7]);
        assert_eq!(rows[0].lap_diff, Some(0));
        assert_eq!(rows[2].lap_diff, Some(-1));
        assert_eq!(rows[2].relative_m.unwrap().round(), 140.);
        assert_eq!(rows[2].relative_ms, None);
        assert!(rows[1].player);
        assert_eq!(rows[1].name.as_deref(), Some("Player"));
        let mut selected = Subscription::default();
        selected.include("lap-history");
        let filtered = packet.selected(&selected);
        assert!(filtered.get("history").is_some());
        assert!(filtered.get("standings").is_none());
        assert!(filtered.get("weather").is_none());
        state.observe(&mut data, &info, &page, Some(false), 2200, source);
        let after = &data.race.as_ref().unwrap().0;
        assert_eq!(after.standings.len(), 1);
        assert_eq!(after.standings[0].id, 42);
        assert!(after.standings[0].player);
        assert_eq!(after.stats.session_best_ms, None);
    }

    #[test]
    fn records_sector_boundaries_valid_laps_and_session_clock_without_pause_time() {
        let mut state = State::default();
        let mut data = player();
        let info = Info {
            sectors: Some(3),
            ..Default::default()
        };
        let raw = race_page();
        let page = PageView(&raw);
        let tick = |s: &mut State, m: &mut Metrics, now, pit| {
            s.observe(m, &info, &page, Some(pit), now, |_, _| Board::default())
        };
        tick(&mut state, &mut data, 100, false);
        data.sector = Some(2);
        data.sector_ms = Some(27_000);
        tick(&mut state, &mut data, 350, false);
        data.sector = Some(3);
        data.sector_ms = Some(30_000);
        tick(&mut state, &mut data, 600, false);
        data.lap = Some(3);
        data.sector = Some(1);
        data.position = Some(2);
        tick(&mut state, &mut data, 850, false);
        let packet = &data.race.as_ref().unwrap().0;
        assert_eq!(packet.history[0].lap, 2);
        assert_eq!(
            packet.history[0].sectors_ms,
            [27_000, 30_000, 33_000].map(Some)
        );
        assert_eq!(packet.stats.best_sectors_ms, packet.history[0].sectors_ms);
        assert_eq!(packet.stats.position_change, Some(1));
        assert_eq!(packet.stats.average_lap_ms, None);
        assert_eq!(packet.stats.consistency_ms, None);
        state.pause();
        tick(&mut state, &mut data, 40_000, false);
        assert_eq!(data.race.as_ref().unwrap().0.stats.stint_ms, Some(750));
        data.lap = Some(4);
        data.last_lap_ms = Some(92_000);
        data.valid_lap = Some(false);
        tick(&mut state, &mut data, 40_250, true);
        data.lap = Some(5);
        data.last_lap_ms = Some(80_000);
        data.valid_lap = Some(true);
        tick(&mut state, &mut data, 40_500, false);
        let packet = &data.race.as_ref().unwrap().0;
        assert_eq!(packet.stats.pit_ms, Some(250));
        assert_eq!(packet.stats.average_lap_ms, Some(91_000));
        assert_eq!(packet.stats.consistency_ms, Some(1_000));
        assert_eq!(packet.history[2].valid, Some(false));
        assert_eq!(packet.history[2].sectors_ms, [None; 3]);
    }

    #[test]
    fn late_invalid_lap_correction_withdraws_personal_bests() {
        let mut state = State::default();
        let raw = race_page();
        let mut data = player();
        state.history.push_back(Lap {
            lap: 1,
            time_ms: Some(90_000),
            valid: Some(true),
            sectors_ms: [30_000; 3].map(Some),
            ..Default::default()
        });
        state.observe(
            &mut data,
            &Info::default(),
            &PageView(&raw),
            Some(false),
            80,
            |_, _| Board::default(),
        );
        assert_eq!(
            data.race.as_ref().unwrap().0.stats.best_sectors_ms,
            [30_000; 3].map(Some)
        );
        state.observe(
            &mut data,
            &Info::default(),
            &PageView(&raw),
            Some(false),
            330,
            |player, _| Board {
                updated: 330,
                status: "live",
                rows: vec![Driver {
                    id: player,
                    laps: Some(1),
                    last_lap_ms: Some(90_000),
                    last_valid: Some(false),
                    ..Default::default()
                }],
                ..Default::default()
            },
        );
        let packet = &data.race.as_ref().unwrap().0;
        assert_eq!(packet.history[0].valid, Some(false));
        assert_eq!(packet.stats.best_sectors_ms, [None; 3]);
    }

    #[test]
    fn projection_requires_distance_or_duration_and_measured_consumption() {
        let mut data = player();
        data.progress = Some(0.25);
        data.fuel_liters = Some(4.0);
        let mut raw = race_page();
        raw[172] = 10;
        let mut stats = Stats::default();
        strategy(&mut stats, &data, &PageView(&raw), true);
        assert_eq!(stats.remaining_laps, Some(9));
        assert_eq!(stats.fuel_to_finish, None);
        data.fuel_per_lap = Some(2.0);
        strategy(&mut stats, &data, &PageView(&raw), true);
        assert_eq!(stats.fuel_to_finish, Some(17.5));
        assert_eq!(stats.fuel_to_add, Some(13.5));
        let mut stats = Stats::default();
        strategy(&mut stats, &data, &PageView(&raw), false);
        assert_eq!(stats.estimated_laps, None);
        data.session_ms = Some(180_000);
        strategy(&mut stats, &data, &PageView(&raw), false);
        assert_eq!(stats.fuel_to_finish, None);
        stats.average_lap_ms = Some(90_000);
        strategy(&mut stats, &data, &PageView(&raw), false);
        assert_eq!(stats.estimated_laps, Some(2.75));
        assert_eq!(stats.fuel_to_add, Some(1.5));
    }
}
