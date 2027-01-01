//! Extra data for the original Assetto Corsa (shared memory 1.7).
use super::{
    Metrics, PageView, Point3, RadarPoint, SpatialFrame, Turn,
    steering::{CONFIRM_MS, Tyres, Wheels},
};
use crate::platform::wide_field;
use serde::Serialize;

#[path = "ac_plugin.rs"]
mod plugin;
#[path = "ac_udp.rs"]
mod udp;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Details {
    udp: bool,
    plugin: bool,
    pub(super) tc_limit_pct: Option<f32>,
    pub(super) abs_limit_pct: Option<f32>,
    pub(super) brake_bias_pct: Option<f32>,
    engine_brake: Option<i32>,
    pub(super) compound: String,
    stint_lap: Option<i32>,
    pub(super) grip_pct: Option<f32>,
    wind_ms: Option<f32>,
    peak_brake_c: [Option<f32>; 4],
    lap_peak_brake_c: [Option<f32>; 4],
}

#[derive(Clone, Copy)]
struct Slip {
    ratios: Option<Wheels>,
    tyres: Tyres,
}

#[derive(Default)]
struct Fuel {
    previous: Option<(i32, f32, f32)>,
    // Fuel at the timing line and net distance covered since, in laps.
    start: Option<(f32, f32)>,
    average: Option<f32>,
    laps: u32,
}

impl Fuel {
    fn observe(&mut self, data: &mut Metrics, driving: bool) {
        let current = data
            .lap
            .zip(data.progress)
            .zip(data.fuel_liters)
            .filter(|_| driving)
            .map(|((lap, progress), fuel)| (lap, progress, fuel));
        if let (Some((before, p, last)), Some((lap, progress, fuel))) = (self.previous, current) {
            // The spline can wrap slightly before or after the lap counter.
            let step = progress - p - (progress - p).round();
            if step.abs() > 0.05 || fuel > last + 0.01 || !(before..=before + 1).contains(&lap) {
                self.start = None;
            } else if lap == before + 1 {
                if let Some((start, covered)) = self.start
                    && (0.95..=1.05).contains(&(covered + step))
                    && (0.01..=100.0).contains(&(start - fuel))
                {
                    let used = start - fuel;
                    self.laps += 1;
                    let avg = self.average.get_or_insert(used);
                    *avg += (used - *avg) / self.laps as f32;
                }
                self.start = Some((fuel, 0.));
            } else if let Some((_, distance)) = &mut self.start {
                *distance += step;
            }
        } else {
            self.start = None;
        }
        self.previous = current;
        data.fuel_per_lap = self.average;
        data.fuel_laps = data
            .fuel_liters
            .zip(self.average)
            .map(|(fuel, used)| fuel / used);
    }
}

#[derive(Default)]
pub(in crate::telemetry) struct State {
    remote: udp::Remote,
    plugin: plugin::Plugin,
    fuel: Fuel,
    stint_start: Option<i32>,
    pit_window: Option<bool>,
    peaks: [Option<f32>; 4],
    lap_peaks: [Option<f32>; 4],
    invalid_lap: bool,
}

impl State {
    pub(in crate::telemetry) fn read_static(&mut self, page: &PageView<'_>) {
        self.pit_window = page.int(680).map(|end| end > 0);
    }

    pub(in crate::telemetry) fn clear(&mut self, session: bool) {
        self.remote = udp::Remote::default();
        self.plugin = plugin::Plugin::default();
        self.fuel.previous = None;
        self.fuel.start = None;
        if session {
            self.fuel = Fuel::default();
            self.peaks = [None; 4];
            self.lap_peaks = [None; 4];
            self.invalid_lap = false;
            self.stint_start = None;
        }
    }

    pub(in crate::telemetry) fn poll(&mut self, now: u64) {
        self.remote.poll(now);
        self.plugin.poll(now);
    }

    pub(in crate::telemetry) fn take_lights(&mut self) -> Option<[Option<bool>; 2]> {
        self.remote.take_lights()
    }

    pub(in crate::telemetry) fn spatial(&self) -> Option<&SpatialFrame> {
        self.plugin.frame.as_ref().map(|f| &f.spatial)
    }

    pub(in crate::telemetry) fn board(&self, rank: Option<i32>, race: bool) -> super::race::Board {
        let Some(frame) = &self.plugin.frame else {
            return Default::default();
        };
        let Some(mut rows) = frame.drivers.clone() else {
            return super::race::Board {
                status: "legacy",
                ..Default::default()
            };
        };
        // A zero rank can indicate either the leader or an unavailable result.
        // Shift only a unique zero-based list consistent with the player's rank.
        let raw_rank = rows.iter().find(|r| r.id == 0).and_then(|r| r.position);
        let mut counts = [0; 129];
        for value in rows.iter().filter_map(|row| row.position) {
            counts[value as usize] += 1;
        }
        let base = i32::from(
            counts[0] == 1 && rank.zip(raw_rank).is_none_or(|(rank, raw)| rank == raw + 1),
        );
        for row in &mut rows {
            row.position = row
                .position
                .filter(|p| counts[*p as usize] == 1)
                .map(|p| p + base)
                .filter(|p| (1..=128).contains(p));
            if row.id == 0 {
                row.position = rank.or(row.position);
            }
        }
        super::race::intervals(
            &mut rows,
            0,
            &self.plugin.histories,
            self.plugin.updated,
            race,
        );
        super::race::Board {
            status: "live",
            updated: self.plugin.updated,
            rows,
            ..Default::default()
        }
    }

    pub(in crate::telemetry) fn radar(&self, wheels: [Point3; 4]) -> Option<Vec<RadarPoint>> {
        let frame = self.plugin.frame.as_ref()?;
        let cars = frame.spatial.radar_cars(wheels)?;
        // Keep visible threats, but never report a clear track for incomplete coordinates.
        (frame.all_positions || !cars.is_empty()).then_some(cars)
    }

    pub(in crate::telemetry) fn physics(
        &mut self,
        data: &mut Metrics,
        p: &PageView<'_>,
        turn: &mut Turn,
        now: u64,
    ) {
        data.update_common_physics(p);
        let udp = self.remote.slip;
        let plugin = self.plugin.frame.as_ref().map(|f| f.slip);
        data.slip_ratio = data
            .speed_kmh
            .filter(|speed| *speed >= 2.)
            .and_then(|_| udp.and_then(|s| s.ratios).or_else(|| plugin?.ratios));
        // Never join axles from different packets or compare a new FFB sample
        // with tyre data older than the confirmation window.
        let mut tyres = [
            udp.zip(self.remote.updated),
            plugin.map(|s| (s, self.plugin.updated)),
        ]
        .into_iter()
        .flatten()
        .find_map(|(slip, updated)| {
            let age = now.saturating_sub(updated);
            let angles = slip.tyres.slip_angle?;
            (age < CONFIRM_MS && angles.iter().all(Option::is_some)).then_some(Tyres {
                age_ms: Some(age),
                ..slip.tyres
            })
        })
        .unwrap_or(Tyres {
            source: "ac-missing",
            age_ms: None,
            slip_angle: None,
            load: None,
            nd_slip: None,
            mz: None,
        });
        if tyres.load.is_none() {
            tyres.load = p.values(72, 0.0..=1e6);
        }
        data.excess_steering_pct = turn.observe(now, p, data, tyres);
        data.delta_ms = data
            .best_lap_ms
            .zip(data.current_lap_ms)
            .and_then(|_| p.real(312, -3600.0..=3600.0))
            .map(|seconds| (seconds * 1000.).round() as i32);
        if let Some(temperatures) = data.brake_temp_c {
            for peaks in [&mut self.peaks, &mut self.lap_peaks] {
                for (peak, reading) in peaks.iter_mut().zip(temperatures) {
                    if let Some(t) = reading {
                        *peak = Some(peak.unwrap_or(t).max(t));
                    }
                }
            }
        }
        let ac = data.ac.get_or_insert_default();
        ac.udp = self.remote.slip.is_some();
        ac.tc_limit_pct = p.real(204, 0.0..=1.0).map(|v| v * 100.);
        ac.abs_limit_pct = p.real(252, 0.0..=1.0).map(|v| v * 100.);
        ac.brake_bias_pct = p.real(564, 0.01..=1.0).map(|v| v * 100.);
        ac.engine_brake = p.integer(316, 0..=100);
        ac.peak_brake_c = self.peaks;
        ac.lap_peak_brake_c = self.lap_peaks;
    }

    pub(in crate::telemetry) fn graphics(
        &mut self,
        data: &mut Metrics,
        p: &PageView<'_>,
        new_lap: bool,
    ) {
        if new_lap {
            self.invalid_lap = false;
            self.lap_peaks = [None; 4];
            data.delta_ms = None;
        }
        let frame = self.plugin.frame.as_ref();
        let valid = frame
            .and_then(|f| f.valid)
            .filter(|(lap, _)| Some(*lap) == data.lap)
            .map(|(_, valid)| valid);
        // Losing the plugin cannot turn an already disqualified lap into a forecast.
        self.invalid_lap |= valid == Some(false);
        data.valid_lap = if self.invalid_lap { Some(false) } else { valid };
        [data.gap_ahead_ms, data.gap_behind_ms] = frame.map_or([None; 2], |f| f.gaps);
        data.mandatory_pits = match (p.int(8), self.pit_window) {
            (Some(2), Some(true)) => p.boolean(284).map(|done| i32::from(!done)),
            (Some(2), Some(false)) => Some(0),
            _ => None,
        };
        let driving = p.ac_player_in_pit() == Some(false);
        self.fuel.observe(data, driving);
        let ac = data.ac.get_or_insert_default();
        ac.lap_peak_brake_c = self.lap_peaks;
        ac.plugin = frame.is_some();
        ac.grip_pct = p.real(280, 0.01..=2.0).map(|v| v * 100.);
        ac.wind_ms = p.real(288, 0.0..=150.0);
        ac.compound = wide_field(&p.0[176..242]);
        if !driving {
            self.stint_start = None;
        }
        ac.stint_lap = data
            .lap
            .filter(|_| driving)
            .map(|lap| lap - *self.stint_start.get_or_insert(lap) + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fuel_rejects_repeated_crossings_and_accepts_a_full_offset_lap() {
        let mut fuel = Fuel::default();
        let mut m = Metrics::default();
        for (lap, p, left) in [(1, 0.99, 22.), (2, 0., 22.), (2, 0.01, 21.), (3, 0.02, 21.)] {
            m.lap = Some(lap);
            m.progress = Some(p);
            m.fuel_liters = Some(left);
            fuel.observe(&mut m, true);
        }
        assert_eq!(m.fuel_per_lap, None);
        for tick in 1..=100 {
            m.progress = Some(((tick + 2) % 100) as f32 / 100.);
            m.fuel_liters = Some(21. - 0.02 * tick as f32);
            m.lap = Some(if tick == 100 { 4 } else { 3 });
            fuel.observe(&mut m, true);
        }
        assert_eq!(m.fuel_per_lap, Some(2.));
        assert_eq!(m.fuel_laps, Some(9.5));
    }

    #[test]
    fn only_lap_peak_and_invalid_flag_reset_across_the_line() {
        let mut ac = State::default();
        let mut m = Metrics {
            lap: Some(5),
            ..Default::default()
        };
        let mut turn = Turn::default();
        let mut physics = [0; crate::platform::AC_PHYSICS_END];
        let graphics = PageView(&[0; crate::platform::AC_GRAPHICS_END]);
        ac.invalid_lap = true;
        ac.graphics(&mut m, &graphics, false);
        assert_eq!(m.valid_lap, Some(false));
        physics[348..352].copy_from_slice(&600f32.to_le_bytes());
        ac.physics(&mut m, &PageView(&physics), &mut turn, 10);
        m.lap = Some(6);
        ac.graphics(&mut m, &graphics, true);
        assert_eq!(m.valid_lap, None);
        assert_eq!(m.ac.as_ref().unwrap().lap_peak_brake_c[0], None);
        physics[348..352].copy_from_slice(&270f32.to_le_bytes());
        ac.physics(&mut m, &PageView(&physics), &mut turn, 20);
        let details = m.ac.unwrap();
        assert_eq!(details.peak_brake_c[0], Some(600.));
        assert_eq!(details.lap_peak_brake_c[0], Some(270.));
    }

    #[test]
    fn fuel_requires_a_whole_lap_and_discards_pits_and_refills() {
        let mut fuel = Fuel::default();
        let mut m = Metrics::default();
        for lap in 1..=5 {
            for tick in 0..100 {
                m.lap = Some(lap);
                m.progress = Some(tick as f32 / 100.);
                m.fuel_liters =
                    Some(40. - lap as f32 * 2. + if lap == 3 && tick > 30 { 1. } else { 0. });
                fuel.observe(&mut m, lap != 2 || tick != 20);
            }
            if lap < 5 {
                assert_eq!(m.fuel_per_lap, None);
            }
        }
        assert_eq!(m.fuel_per_lap, Some(2.));
        assert_eq!(m.fuel_laps, Some(15.));
    }
}
