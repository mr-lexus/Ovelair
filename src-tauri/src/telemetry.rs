use crate::{
    platform::{
        AC_GRAPHICS_END, AC_PHYSICS_END, AC_STATIC_END, GRAPHICS_SIZE, Pages, Simulator, wide_field,
    },
    signals::{Counter, Lights, Phase, decode_physics, decode_status},
};
pub use acc_data::race::{Subscription as RaceSubscription, leaderboard_status};
use acc_data::{Metrics, PHYSICS_END, PageView};
use serde::Serialize;
use spatial::{LapPath, Point3};
use std::sync::{
    OnceLock,
    atomic::{AtomicU64, Ordering},
};
use std::time::{Duration, Instant};

#[path = "acc_data.rs"]
mod acc_data;
#[path = "spatial.rs"]
mod spatial;
#[path = "steering_log.rs"]
pub mod steering_log;
pub use spatial::TrackPath;

pub fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}
#[derive(Clone, Default, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub phase: Phase,
    pub car_model: String,
    pub tc_active: Option<bool>,
    pub abs_active: Option<bool>,
    pub last_rise_ms: Option<u64>,
    pub received: u64,
    pub skipped: u64,
    pub max_interval_ms: u64,
    pub sample_ms: Option<u64>,
    pub source_epoch: u64,
    pub sample: Option<Metrics>,
    pub track_path_id: Option<u64>,
    #[serde(skip)]
    pub track_path: Option<TrackPath>,
}
impl Snapshot {
    #[cfg(test)]
    pub fn add_test_grid(&mut self) {
        if let Some(data) = self.sample.as_mut() {
            data.race = Some(acc_data::race::Packet::test_grid());
        }
    }

    // The full classification may contain 128 drivers. Move it between frames
    // until the slower sampler publishes a new immutable packet.
    pub fn hud_sample(&self, out: &mut serde_json::Value) -> Result<(), String> {
        let Some(data) = &self.sample else {
            *out = serde_json::Value::Null;
            return Ok(());
        };
        if let Some(packet) = &data.race
            && out["race"]["sequence"].as_u64() == Some(packet.sequence())
        {
            let mut fast = data.clone();
            fast.race = None;
            let mut frame = serde_json::to_value(fast).map_err(|e| e.to_string())?;
            frame["race"] = out["race"].take();
            *out = frame;
        } else {
            *out = serde_json::to_value(data).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
#[derive(Default)]
pub struct Feed {
    physics: Counter,
    graphics: Counter,
    // A short read advances the counter but still owes the widgets one full decode.
    pending_physics: Option<u32>,
    pending_graphics: Option<u32>,
    lights: Lights,
    available_lights: [bool; 2],
    previous: [bool; 2],
    last_rise: Option<u64>,
    live_sample: bool,
    status: Phase,
    pub car: String,
    track: (String, String),
    max_rpm: Option<i32>,
    session: Option<(i32, i32)>,
    last_lap: Option<i32>,
    epoch: u64,
    metrics: Metrics,
    info: acc_data::race::Info,
    race: acc_data::race::State,
    broadcast: Option<acc_data::broadcast::Listener>,
    ac: acc_data::ac::State,
    turn: acc_data::Turn,
    physics_ms: Option<u64>,
    graphics_ms: Option<u64>,
    wheels: Option<[Point3; 4]>,
    next_positions: u64,
    path: LapPath,
}
impl Feed {
    #[cfg(test)]
    pub fn mobile_test_sample(&mut self, now: u64) -> Snapshot {
        let mut physics = [0; PHYSICS_END];
        let mut graphics = [0; GRAPHICS_SIZE];
        graphics[..4].copy_from_slice(&(now as u32).to_le_bytes());
        graphics[4] = 2;
        graphics[132..136].copy_from_slice(&40i32.to_le_bytes());
        graphics[136..140].copy_from_slice(&11i32.to_le_bytes());
        graphics[148..152].copy_from_slice(&89_810i32.to_le_bytes());
        graphics[152..156].copy_from_slice(&900_000f32.to_le_bytes());
        physics[..4].copy_from_slice(&(now as u32).to_le_bytes());
        physics[16] = 5;
        physics[20..24].copy_from_slice(&(5000 + now as u32 % 2000).to_le_bytes());
        physics[28..32].copy_from_slice(&(120. + (now % 9000) as f32 * 0.01).to_le_bytes());
        self.max_rpm = Some(8200);
        self.car = "demo_gt3".into();
        self.read_graphics(&graphics, Layout::AccExtended, true, now);
        self.read_physics(&physics, Layout::AccExtended, true, now);
        self.snapshot(now)
    }

    fn graphics(&mut self, id: u32, state: Phase, now: u64) -> bool {
        let old_seen = self.graphics.seen;
        let changed = self.graphics.track(id, now);
        if (changed && old_seen > 0 && self.graphics.seen == 1)
            || (self.status != state && matches!(state, Phase::Waiting | Phase::Replay))
        {
            self.reset_session();
        } else if state == Phase::Paused && self.status != Phase::Paused {
            self.next_epoch();
        }
        self.status = state;
        if !matches!(state, Phase::Live | Phase::Demo) {
            self.clear_live();
        }
        changed
    }

    fn clear_live(&mut self) {
        self.broadcast = None;
        self.race.pause();
        if self.live_sample {
            self.ac.clear(false);
        }
        self.previous = [false; 2];
        self.lights = Lights::default();
        self.available_lights = [false; 2];
        self.last_rise = None;
        self.live_sample = false;
        self.physics_ms = None;
        self.graphics_ms = None;
        self.pending_physics = None;
        self.pending_graphics = None;
        self.wheels = None;
        self.metrics = Metrics::default();
        self.turn = acc_data::Turn::default();
        self.path.break_continuity();
        self.next_positions = 0;
    }

    fn next_epoch(&mut self) {
        static LAST_EPOCH: AtomicU64 = AtomicU64::new(0);
        self.epoch = LAST_EPOCH.fetch_add(1, Ordering::Relaxed) + 1;
    }

    fn reset_session(&mut self) {
        self.next_epoch();
        self.clear_live();
        self.ac.clear(true);
        self.race = Default::default();
        self.path = LapPath::default();
        self.session = None;
        self.last_lap = None;
    }

    fn physics_packet(&mut self, id: u32, now: u64) -> bool {
        let old_seen = self.physics.seen;
        if !self.physics.track(id, now) {
            return false;
        }
        if old_seen > 0 && self.physics.seen == 1 {
            self.reset_session();
        }
        if self.physics.seen < 2
            || self.graphics.seen < 2
            || !matches!(self.status, Phase::Live | Phase::Demo)
            || !self.graphics.fresh(now)
        {
            return false;
        }
        if self.epoch == 0 {
            self.next_epoch();
        }
        self.live_sample = true;
        true
    }

    fn observe_lights(&mut self, values: [Option<bool>; 2], now: u64) {
        let active = values.map(|state| state == Some(true));
        if active
            .iter()
            .zip(self.previous)
            .any(|(on, old)| *on && !old)
        {
            self.last_rise = Some(now);
        }
        self.previous = active;
        self.available_lights = values.map(|state| state.is_some());
        self.race.lights(values);
        self.lights.observe(now, values);
    }

    #[cfg(test)]
    fn physics(&mut self, id: u32, values: [bool; 2], now: u64) {
        if self.physics_packet(id, now) {
            self.observe_lights(values.map(Some), now);
        }
    }

    fn read_physics(&mut self, raw: &[u8], layout: Layout, full: bool, now: u64) {
        let page = PageView(raw);
        let packet = if layout == Layout::AssettoCorsa {
            page.id().map(|id| (id, None))
        } else {
            decode_physics(raw).map(|(id, values)| (id, Some(values)))
        };
        let Some((id, values)) = packet else { return };
        if self.physics_packet(id, now) {
            if let Some(values) = values.or_else(|| self.ac.take_lights()) {
                self.observe_lights(values, now);
            }
            self.pending_physics = Some(id);
        }
        if full && self.pending_physics == Some(id) {
            self.pending_physics = None;
            self.physics_ms = Some(now);
            if layout == Layout::AssettoCorsa {
                self.ac
                    .physics(&mut self.metrics, &page, &mut self.turn, now);
            } else {
                self.metrics.update_physics(&page, &mut self.turn, now);
            }
            self.wheels = page.wheel_contacts();
        }
    }

    fn read_graphics(&mut self, raw: &[u8], layout: Layout, full: bool, now: u64) {
        let page = PageView(raw);
        let state = decode_status(raw).unwrap_or(Phase::Unsupported);
        let Some(id) = page.id() else {
            return;
        };
        if self.graphics(id, state, now) && state == Phase::Live {
            self.pending_graphics = Some(id);
        }
        if !full || self.pending_graphics != Some(id) {
            return;
        }
        self.pending_graphics = None;
        let original = layout == Layout::AssettoCorsa;
        let session = if original {
            page.integer(8, 0..=6).map(|kind| (kind, 0))
        } else {
            page.session_key()
        };
        let update_metrics = |metrics: &mut Metrics| {
            if original {
                metrics.update_ac_graphics(&page);
            } else {
                metrics.update_graphics(&page);
            }
        };
        if self.session.is_some() && self.session != session {
            self.reset_session();
        }
        self.session = session;
        update_metrics(&mut self.metrics);
        // A restart from the pause menu can keep both packet counters increasing.
        if matches!((self.last_lap, self.metrics.lap), (Some(before), Some(after)) if after < before)
        {
            self.reset_session();
            self.session = session;
            update_metrics(&mut self.metrics);
        }
        let new_lap = self.metrics.lap.is_some() && self.metrics.lap != self.last_lap;
        if new_lap {
            self.last_lap = self.metrics.lap;
        }
        self.graphics_ms = Some(now);

        let pit = if original {
            page.ac_player_in_pit()
        } else {
            page.player_in_pit()
        };
        let eligible = if original {
            self.ac.graphics(&mut self.metrics, &page, new_lap);
            self.metrics.valid_lap != Some(false) && pit == Some(false)
        } else {
            self.metrics.valid_lap == Some(true) && pit == Some(false)
        };
        self.race.observe(
            &mut self.metrics,
            &self.info,
            &page,
            pit,
            now,
            |player_id, race| {
                if original {
                    self.ac.board(page.integer(136, 1..=250), race)
                } else {
                    self.broadcast
                        .as_ref()
                        .map(|b| b.board(player_id, race, now))
                        .unwrap_or_default()
                }
            },
        );
        if !eligible {
            self.path.cancel_recording();
        }
        let lost_opponents =
            original && self.ac.spatial().is_none() && self.metrics.radar.is_some();
        if now < self.next_positions && !lost_opponents {
            return;
        }
        self.next_positions = now + 50;
        let fallback = if original && self.ac.spatial().is_none() {
            page.ac_spatial()
        } else if !original {
            page.spatial()
        } else {
            None
        };
        let spatial = self.ac.spatial().or(fallback.as_ref());
        self.path.observe(
            self.metrics.lap,
            self.metrics.progress,
            eligible,
            spatial.map(|frame| frame.player_point()),
            now,
        );
        self.metrics.cars = spatial.map(|frame| frame.map_cars());
        self.metrics.radar = self
            .physics_ms
            .filter(|age| now.saturating_sub(*age) <= 100)
            .and(self.wheels)
            .and_then(|wheels| {
                if original {
                    self.ac.radar(wheels)
                } else {
                    spatial?.radar_cars(wheels)
                }
            });
    }

    pub fn snapshot(&mut self, now: u64) -> Snapshot {
        let mut phase = self.status;
        if matches!(phase, Phase::Live | Phase::Demo)
            && !(self.live_sample && self.physics.fresh(now) && self.graphics.fresh(now))
        {
            phase = Phase::Stale;
            if self.live_sample {
                self.next_epoch();
                self.clear_live();
            }
        }
        let active = matches!(phase, Phase::Live | Phase::Demo);
        let lights = self.lights.at(now);
        let live_metrics_ms = self.physics_ms.filter(|ms| {
            phase == Phase::Live
                && now.saturating_sub(*ms) < 350
                && self
                    .graphics_ms
                    .is_some_and(|last| now.saturating_sub(last) < 350)
        });
        let sample = live_metrics_ms.map(|_| {
            let mut data = self.metrics.clone();
            data.max_rpm = self.max_rpm;
            data
        });
        let track_path = self.path.path.clone();
        Snapshot {
            phase,
            car_model: self.car.clone(),
            tc_active: (active && self.available_lights[0]).then_some(lights[0]),
            abs_active: (active && self.available_lights[1]).then_some(lights[1]),
            last_rise_ms: self.last_rise,
            received: self.physics.seen,
            skipped: self.physics.skipped,
            max_interval_ms: self.physics.max_interval,
            sample_ms: if phase == Phase::Demo {
                self.physics_ms
            } else {
                live_metrics_ms
            },
            source_epoch: self.epoch,
            sample,
            track_path_id: track_path.as_ref().map(|path| path.id),
            track_path,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Layout {
    AssettoCorsa,
    AccLegacy,
    AccExtended,
}

pub struct GameSource {
    simulator: Simulator,
    pages: Option<Pages>,
    pub feed: Feed,
    next_open: u64,
    next_graphics: u64,
    next_info: u64,
    next_physics_data: u64,
    layout: Option<Layout>,
}
impl GameSource {
    pub fn new(simulator: Simulator) -> Self {
        Self {
            simulator,
            pages: None,
            feed: Feed::default(),
            next_open: 0,
            next_graphics: 0,
            next_info: 0,
            next_physics_data: 0,
            layout: None,
        }
    }
    pub fn poll(&mut self, now: u64) {
        if self.layout == Some(Layout::AssettoCorsa) && self.feed.live_sample {
            self.feed.ac.poll(now);
        }
        if self.layout == Some(Layout::AccExtended) && self.feed.live_sample {
            self.feed
                .broadcast
                .get_or_insert_with(acc_data::broadcast::Listener::start);
        }
        self.poll_pages(now);
    }

    fn poll_pages(&mut self, now: u64) {
        if self.pages.is_none() && now >= self.next_open {
            self.next_open = now + 500;
            self.pages = Pages::open(self.simulator).ok();
        }
        let Some(pages) = &self.pages else { return };
        if now >= self.next_info {
            self.next_info = now + 250;
            if let Some(raw) = pages.info.stable::<AC_STATIC_END>() {
                let version = wide_field(&raw[..30]);
                let layout = match (self.simulator, version.as_str()) {
                    (Simulator::AssettoCorsa, "1.7") => Some(Layout::AssettoCorsa),
                    (Simulator::Competizione, "1.8") => Some(Layout::AccLegacy),
                    (Simulator::Competizione, "1.8.12" | "1.9") => Some(Layout::AccExtended),
                    _ => None,
                };
                let Some(layout) = layout else {
                    self.pages = None;
                    self.layout = None;
                    self.next_open = now + 500;
                    self.feed = Feed {
                        status: if version.is_empty() {
                            Phase::Waiting
                        } else {
                            Phase::Unsupported
                        },
                        ..Feed::default()
                    };
                    return;
                };
                let car = wide_field(&raw[68..134]);
                let track_config = if layout == Layout::AssettoCorsa {
                    wide_field(&raw[524..590])
                } else {
                    String::new()
                };
                let track = (wide_field(&raw[134..200]), track_config);
                if self.feed.car != car || self.feed.track != track || self.layout != Some(layout) {
                    self.feed = Feed::default();
                }
                self.layout = Some(layout);
                self.feed.car = car;
                self.feed.track = track;
                self.feed.info = acc_data::race::Info::read(
                    &raw,
                    layout == Layout::AssettoCorsa,
                    &self.feed.track,
                );
                self.feed.max_rpm = PageView(&raw).integer(412, 1_000..=20_000);
                if layout == Layout::AssettoCorsa {
                    self.feed.ac.read_static(&PageView(&raw));
                }
            }
        }
        let Some(layout) = self.layout else {
            return;
        };
        if now >= self.next_graphics {
            self.next_graphics = now + 10;
            let full = match layout {
                Layout::AssettoCorsa => pages
                    .graphics
                    .stable::<AC_GRAPHICS_END>()
                    .map(|raw| self.feed.read_graphics(&raw, layout, true, now)),
                Layout::AccExtended => pages
                    .graphics
                    .stable::<GRAPHICS_SIZE>()
                    .map(|raw| self.feed.read_graphics(&raw, layout, true, now)),
                Layout::AccLegacy => None,
            };
            if full.is_none()
                && let Some(raw) = pages.graphics.stable::<8>()
            {
                self.feed.read_graphics(&raw, layout, false, now);
            }
        }
        let full = if now >= self.next_physics_data {
            match layout {
                Layout::AssettoCorsa => pages
                    .physics
                    .stable::<AC_PHYSICS_END>()
                    .map(|raw| self.feed.read_physics(&raw, layout, true, now)),
                Layout::AccExtended => pages
                    .physics
                    .stable::<PHYSICS_END>()
                    .map(|raw| self.feed.read_physics(&raw, layout, true, now)),
                Layout::AccLegacy => None,
            }
        } else {
            None
        };
        if full.is_some() {
            self.next_physics_data = now + 8;
        } else if let Some(raw) = pages.physics.stable::<256>() {
            self.feed.read_physics(&raw, layout, false, now);
        }
        // A stopped producer may leave its mappings alive while this reader holds a handle.
        if self.feed.status == Phase::Live
            && now.saturating_sub(self.feed.graphics.changed_at) > 1200
        {
            let car = std::mem::take(&mut self.feed.car);
            *self = Self::new(self.simulator);
            self.feed.car = car;
            self.feed.status = Phase::Stale;
        }
    }
}
pub fn demo(feed: &mut Feed, elapsed: u64, now: u64) {
    feed.car = "demo_gt3".into();
    feed.graphics((elapsed / 10) as u32, Phase::Demo, now);
    let cycle = elapsed % 4800;
    if feed.physics_packet((elapsed / 2) as u32, now) {
        feed.observe_lights(
            [
                Some((600..1050).contains(&cycle) || (3400..3880).contains(&cycle)),
                Some((2050..2550).contains(&cycle)),
            ],
            now,
        );
        feed.physics_ms = Some(elapsed);
    }
}
pub struct TimerResolution;
impl TimerResolution {
    pub fn start() -> Option<Self> {
        (unsafe { windows_sys::Win32::Media::timeBeginPeriod(1) } == 0).then_some(Self)
    }
}
impl Drop for TimerResolution {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Media::timeEndPeriod(1);
        }
    }
}
pub fn sleep_until(deadline: Instant) {
    std::thread::sleep(
        deadline
            .saturating_duration_since(Instant::now())
            .min(Duration::from_millis(100)),
    );
}
#[cfg(test)]
#[path = "mapping_test.rs"]
mod mapping_test;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_pages_can_follow_a_short_read_with_the_same_id() {
        let mut feed = Feed::default();
        let mut physics = [0; AC_PHYSICS_END];
        let mut graphics = [0; AC_GRAPHICS_END];
        graphics[4] = 2;
        for id in 1..=12u8 {
            let now = u64::from(id) * 10;
            physics[0] = id;
            graphics[0] = id;
            graphics[136] = id;
            physics[28..32].copy_from_slice(&f32::from(id).to_le_bytes());
            feed.read_graphics(&graphics[..8], Layout::AssettoCorsa, false, now);
            feed.read_physics(&physics[..256], Layout::AssettoCorsa, false, now);
            feed.read_graphics(&graphics, Layout::AssettoCorsa, true, now + 2);
            feed.read_physics(&physics, Layout::AssettoCorsa, true, now + 2);
        }
        let snapshot = feed.snapshot(123);
        assert_eq!(snapshot.received, 12);
        assert_eq!(snapshot.sample_ms, Some(122));
        let sample = serde_json::to_value(snapshot.sample).unwrap();
        assert_eq!(sample["position"], 12);
        assert_eq!(sample["speedKmh"], 12.0);
        // A frozen producer must not become fresh from repeated full reads.
        feed.read_graphics(&graphics, Layout::AssettoCorsa, true, 490);
        feed.read_physics(&physics, Layout::AssettoCorsa, true, 490);
        assert_eq!(feed.snapshot(490).phase, Phase::Stale);
    }

    #[test]
    fn a_restart_while_paused_clears_ac_stint_and_brake_history() {
        let mut feed = Feed::default();
        let mut physics = [0; AC_PHYSICS_END];
        let mut graphics = [0; AC_GRAPHICS_END];
        for (tick, status, laps, heat) in [
            (1, 2, 6, 350f32),
            (2, 2, 6, 450.),
            (3, 3, 6, 450.),
            (4, 2, 0, 50.),
        ] {
            physics[0] = tick;
            physics[348..352].copy_from_slice(&heat.to_le_bytes());
            graphics[0] = tick;
            graphics[4] = status;
            graphics[132] = laps;
            let now = u64::from(tick) * 20;
            feed.read_graphics(&graphics, Layout::AssettoCorsa, true, now);
            feed.read_physics(&physics, Layout::AssettoCorsa, true, now);
        }
        let sample = serde_json::to_value(feed.snapshot(80).sample).unwrap();
        assert_eq!(sample["ac"]["stintLap"], 1);
        assert_eq!(sample["ac"]["peakBrakeC"][0], 50.);
    }

    #[test]
    fn pause_replay_stale_and_reconnect_clear_active_lights() {
        let mut f = Feed::default();
        f.graphics(0, Phase::Live, 0);
        f.physics(3, [false, false], 0);
        f.graphics(1, Phase::Live, 1);
        f.physics(4, [true, false], 1);
        assert_eq!(f.snapshot(2).tc_active, Some(true));
        f.graphics(2, Phase::Paused, 3);
        assert_eq!(f.snapshot(3).tc_active, None);
        f.graphics(3, Phase::Live, 4);
        f.physics(4, [true, false], 4);
        assert_eq!(f.snapshot(5).phase, Phase::Stale);
        f.physics(5, [false, true], 6);
        assert_eq!(f.snapshot(7).abs_active, Some(true));
        assert_eq!(f.snapshot(357).phase, Phase::Stale);
        f.graphics(4, Phase::Replay, 360);
        assert_eq!(f.snapshot(361).abs_active, None);
        assert_eq!(Feed::default().snapshot(365).tc_active, None);
    }
    #[test]
    fn frozen_mapping_cannot_emit_after_first_attach_or_reopen() {
        for start in [10, 1500] {
            let mut f = Feed::default();
            for t in [start, start + 20, start + 500] {
                f.graphics(50, Phase::Live, t);
                f.physics(34, [true, true], t);
                assert_eq!(f.snapshot(t).tc_active, None);
            }
            f.graphics(51, Phase::Live, start + 505);
            f.physics(35, [true, true], start + 505);
            assert_eq!(f.snapshot(start + 505).abs_active, Some(true));
        }
    }
    #[test]
    fn count_gaps_but_ignore_repeated_packets() {
        let mut c = Counter::default();
        for (i, t) in [(9, 0), (9, 2), (12, 6)] {
            c.track(i, t);
        }
        assert_eq!((c.seen, c.skipped, c.max_interval), (2, 2, 6));
    }

    #[test]
    fn demo_signals_are_separate() {
        let mut feed = Feed::default();
        for elapsed in (0..4800).step_by(40) {
            demo(&mut feed, elapsed, elapsed);
            let frame = feed.snapshot(elapsed);
            assert!(!(frame.tc_active == Some(true) && frame.abs_active == Some(true)));
            if matches!(elapsed, 800 | 2200 | 3600) {
                assert_eq!(frame.tc_active, Some(elapsed != 2200));
                assert_eq!(frame.abs_active, Some(elapsed == 2200));
            }
        }
    }

    #[test]
    fn demo_publishes_a_continuous_clock_for_the_widget_previews() {
        let mut feed = Feed::default();
        demo(&mut feed, 0, 1_000);
        demo(&mut feed, 20, 1_020);
        let first = feed.snapshot(1_020);
        demo(&mut feed, 40, 1_040);
        let next = feed.snapshot(1_040);
        assert_eq!(first.phase, Phase::Demo);
        assert_eq!(first.sample_ms, Some(20));
        assert_eq!(next.sample_ms, Some(40));
        assert_eq!(first.source_epoch, next.source_epoch);
        assert!(next.sample.is_none());
    }
}
