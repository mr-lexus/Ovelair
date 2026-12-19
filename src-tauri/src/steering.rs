//! A loss of steering resistance is meaningful only in a loaded turn.
use super::{Metrics, PageView};
use serde::Serialize;
use std::collections::VecDeque;

pub(super) type Wheels = [Option<f32>; 4];
pub(super) const CONFIRM_MS: u64 = 80;
const PEAK_WINDOW_MS: u64 = 75;
const DROP_HOLD_MS: u64 = 220;
const REAR_UNLOAD_MS: u64 = 50;

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Tyres {
    pub source: &'static str,
    pub age_ms: Option<u64>,
    pub slip_angle: Option<Wheels>,
    pub load: Option<Wheels>,
    pub nd_slip: Option<Wheels>,
    pub mz: Option<Wheels>,
}

struct Axles {
    front: f32,
    rear: f32,
    // Only AC's UDP stream supplies normalized slip to corroborate a light wheel.
    front_saturated: Option<bool>,
    strong_front_slip: bool,
}

impl Tyres {
    pub(super) fn acc(p: &PageView<'_>) -> Self {
        Self {
            source: "acc",
            age_ms: Some(0),
            slip_angle: p.values(656, -180.0..=180.0),
            load: p.values(72, 0.0..=1e6),
            nd_slip: None,
            mz: None,
        }
    }

    fn axles(self) -> Option<Axles> {
        let [a, b, c, d] = match self.load {
            Some([Some(a), Some(b), Some(c), Some(d)]) if a + b + c + d > 0. => [a, b, c, d],
            // Some shared memory builds don't report wheel loads.
            _ if self.nd_slip.is_none() => [1.; 4],
            _ => return None,
        };
        let (front_load, rear_load) = (a + b, c + d);
        if front_load < 0.1 * rear_load || rear_load == 0. {
            return None;
        }
        let weighted = |wheels: Wheels| {
            let [fl, fr, rl, rr] = wheels;
            Some((
                (fl?.abs() * a + fr?.abs() * b) / front_load,
                (rl?.abs() * c + rr?.abs() * d) / rear_load,
            ))
        };
        let (front, rear) = weighted(self.slip_angle?)?;
        let normalized = self.nd_slip.and_then(weighted).filter(|(f, r)| f + r > 0.);
        let front_saturated = normalized.map(|(f, r)| f >= 1. && f >= 1.2 * r);
        // Preserve the force reference through lateral load transfer. Without
        // independent slip data, keep the original conservative lift-off check.
        if front_saturated.is_some() {
            if rear_load < 0.1 * front_load {
                return None;
            }
        } else if a.min(b) <= 0.03 * front_load || c.min(d) <= 0.03 * rear_load {
            return None;
        }
        Some(Axles {
            front,
            rear,
            front_saturated,
            strong_front_slip: normalized.is_some_and(|(f, r)| f >= 2. && f >= 2. * r),
        })
    }

    fn rear_unloaded(self) -> bool {
        let Some([Some(a), Some(b), Some(c), Some(d)]) = self.load else {
            return false;
        };
        let complete = |values: Wheels| values.iter().all(Option::is_some);
        c + d < 0.1 * (a + b)
            && self.slip_angle.is_some_and(complete)
            && self.nd_slip.is_some_and(complete)
    }
}

// Kept outside Metrics so raw physics and filter internals never enter the HUD IPC stream.
#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::telemetry) struct Trace {
    pub ms: u64,
    pub epoch: u64,
    lap: Option<i32>,
    lap_ms: Option<i32>,
    progress: Option<f32>,
    speed_kmh: Option<f32>,
    gear: Option<i32>,
    in_pit_lane: Option<bool>,
    steering: Option<f32>,
    brake: Option<f32>,
    throttle: Option<f32>,
    #[serde(rename = "finalFF")]
    final_ff: Option<f32>,
    velocity_xz: Option<[f32; 2]>,
    yaw_rate: Option<f32>,
    tyres: Tyres,
    filtered: Option<Sample>,
    reference: Option<Sample>,
    excess_steering_pct: Option<f32>,
}

#[derive(Clone, Copy, Serialize)]
struct Sample {
    ms: u64,
    steer: f32,
    force: f32,
    front: f32,
    rear: f32,
    curvature: f32,
}

#[derive(Default)]
pub(in crate::telemetry) struct Turn {
    pub trace: Option<Trace>,
    source: &'static str,
    velocity: [f32; 2],
    recent: VecDeque<Sample>,
    peak: Option<Sample>,
    since: Option<u64>,
    alert: Option<Sample>,
}

impl Turn {
    pub(super) fn observe(
        &mut self,
        now: u64,
        page: &PageView<'_>,
        m: &Metrics,
        tyres: Tyres,
    ) -> Option<f32> {
        let mut trace = Trace {
            ms: now,
            epoch: 0,
            lap: m.lap,
            lap_ms: m.current_lap_ms,
            progress: m.progress,
            speed_kmh: m.speed_kmh,
            gear: m.gear,
            in_pit_lane: m.in_pit_lane,
            steering: m.steering,
            brake: m.brake,
            throttle: m.throttle,
            final_ff: page.float(308),
            velocity_xz: page.point(32).map(|p| [p.x, p.z]),
            yaw_rate: page.float(300),
            tyres,
            filtered: None,
            reference: None,
            excess_steering_pct: None,
        };
        let level = self.evaluate(&trace);
        if level.is_none() {
            self.reset();
        }
        trace.filtered = self.recent.back().copied();
        trace.reference = self.peak;
        trace.excess_steering_pct = level;
        self.trace = Some(trace);
        level
    }

    fn reset(&mut self) {
        self.recent.clear();
        self.peak = None;
        self.since = None;
        self.alert = None;
    }

    fn update_peak(&mut self, s: Sample, speed: f32) {
        self.recent.push_back(s);
        while self
            .recent
            .get(1)
            .is_some_and(|p| s.ms - p.ms >= PEAK_WINDOW_MS)
        {
            self.recent.pop_front();
        }
        let mut reference = self.recent[0];
        if self.alert.is_some() || s.ms - reference.ms < PEAK_WINDOW_MS {
            return;
        }
        // Only use force sustained throughout the window, not a kerb spike.
        for p in &self.recent {
            reference.force = reference.force.min(p.force);
        }
        if reference.force >= 0.03
            && reference.curvature.abs() * speed * speed > 1.
            && self.peak.is_none_or(|peak| {
                reference.force >= peak.force || (s.ms - peak.ms > 2000 && self.since.is_none())
            })
        {
            self.peak = Some(reference);
        }
    }

    fn evaluate(&mut self, t: &Trace) -> Option<f32> {
        if t.gear? <= 0 || t.in_pit_lane? || t.speed_kmh? < 35. {
            return None;
        }
        let speed = t.speed_kmh? / 3.6;
        let steer = t.steering?;
        let force = t.final_ff?.abs().min(1.);
        let [x, z] = t.velocity_xz.filter(|[x, z]| x.hypot(*z) > 1.)?;
        let ms = t.ms;
        let last = self.recent.back().copied().filter(|last| {
            last.steer * steer > 0.
                && self.source == t.tyres.source
                && ms >= last.ms
                && ms - last.ms <= 100
        });
        let Some(Axles {
            front,
            rear,
            front_saturated,
            strong_front_slip,
        }) = t.tyres.axles()
        else {
            // A kerb can briefly lift the rear axle. Freeze the last confirmed
            // reading without using the unloaded samples to establish a dip.
            let last = last?;
            if steer.abs() >= 0.025
                && t.tyres.rear_unloaded()
                && ms - last.ms <= REAR_UNLOAD_MS
                && steer.abs() >= 0.85 * last.steer.abs()
                && self
                    .alert
                    .is_none_or(|drop| steer.abs() >= 0.85 * drop.steer.abs())
            {
                self.since = None;
                return Some(self.level());
            }
            return None;
        };
        if steer.abs() < 0.025 {
            self.reset();
            return Some(0.);
        }
        let Some(last) = last else {
            self.reset();
            self.source = t.tyres.source;
            self.velocity = [x, z];
            self.recent.push_back(Sample {
                ms,
                steer,
                force,
                front,
                rear,
                curvature: 0.,
            });
            return Some(0.);
        };
        if ms == last.ms {
            return Some(self.level());
        }

        let seconds = (ms - last.ms) as f32 * 0.001;
        let alpha = 1. - (-seconds / 0.045).exp();
        let smooth = |old: f32, new: f32| old + alpha * (new - old);
        let [ox, oz] = self.velocity;
        self.velocity = [x, z];
        let angle = (oz * x - ox * z).atan2(ox * x + oz * z);
        let s = Sample {
            ms,
            steer,
            force: smooth(last.force, force),
            front: smooth(last.front, front),
            rear: smooth(last.rear, rear),
            curvature: smooth(last.curvature, angle / (seconds * speed)),
        };
        self.update_peak(s, speed);
        let Some(peak) = self.peak else {
            return Some(0.);
        };
        let input = steer.abs() / peak.steer.abs();
        let prior = peak.curvature.abs() * speed * speed;
        let response = s.curvature * peak.curvature.signum() * speed * speed;
        if input < 0.75 || response < -1. || s.rear > 1.3 * s.front {
            self.reset();
            return Some(0.);
        }

        // Compare both curvatures at the current speed. A collapse in response also
        // counts at constant lock, even if slip was high at peak force.
        // At large lock the car may still tighten its line, but much less
        // than the extra steering would suggest. Require independent UDP
        // evidence of dominant front slip before relaxing the curvature cap.
        let hard_braking = front_saturated.is_some() && t.brake.is_some_and(|b| b >= 0.9);
        let relative_gain = if strong_front_slip && s.front > 2. * s.rear && !hard_braking {
            ((input - 1.) * 0.45).clamp(0., 1.)
        } else {
            ((input - 1.) * 0.3).clamp(0., 0.08)
        };
        let gain = (prior * relative_gain).max(0.35);
        let eligible = if let Some(drop) = self.alert {
            // A large increase since peak force can mask an unwind. Also check
            // against the steering at the confirmed dip before renewing it.
            let unwound = front_saturated.is_some() && steer.abs() < 0.85 * drop.steer.abs();
            if unwound || front_saturated == Some(false) {
                self.reset();
                return Some(0.);
            }
            input >= 0.85
                && s.force < 0.93 * peak.force
                && s.front > 1.1 * s.rear
                && response <= prior + gain.max(0.12 * prior)
                && (s.front > peak.front * 1.04 || response < 0.75 * prior)
        } else {
            !hard_braking
                && front_saturated != Some(false)
                && input >= 0.95
                && s.force <= 0.9 * peak.force
                && s.front > 1.25 * s.rear
                && response <= prior + gain
                && (s.front > peak.front * 1.12 || response < 0.6 * prior)
        };
        // Bridge short FFB rebounds only while the loaded front tyres keep
        // sliding. Unwinding the wheel or regaining grip ends the hold early.
        let held = self.alert.filter(|drop| {
            front_saturated == Some(true)
                && ms - drop.ms < DROP_HOLD_MS
                && s.front > 1.2 * s.rear
                && front > 1.1 * rear
        });
        if eligible && s.front > 0.02 {
            let since = *self.since.get_or_insert(ms);
            // A filtered dip can outlast a kerb strike. Confirm onset against
            // the current packet before lighting up, then use the filtered exit.
            if self.alert.is_some()
                || (ms - since >= CONFIRM_MS && force < 0.95 * peak.force && front > 1.1 * rear)
            {
                // Physics may already show a kerb impact while the UDP packet
                // still describes the previous frame. Wait for fresh tyre data
                // before raising the warning, but never delay its cancellation.
                let repeated = front_saturated.is_some()
                    && t.tyres.age_ms.is_some_and(|age| age >= ms - last.ms);
                if !repeated || self.alert.is_some_and(|drop| drop.force <= s.force) {
                    self.alert = Some(held.filter(|drop| drop.force < s.force).unwrap_or(s));
                }
            }
        } else {
            self.since = None;
            self.alert = held;
        }
        Some(self.level())
    }

    fn level(&self) -> f32 {
        match (self.peak, self.alert) {
            (Some(peak), Some(drop)) => (100. * (1. - drop.force / peak.force))
                .round()
                .clamp(0., 100.),
            _ => 0.,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::acc_data::PHYSICS_END;

    fn corner(steer: f32, heading: f32, force: f32, slip: [f32; 4]) -> [u8; PHYSICS_END] {
        let mut raw = [0; PHYSICS_END];
        raw[16..20].copy_from_slice(&4_i32.to_le_bytes());
        let mut put = |at: usize, value: f32| raw[at..at + 4].copy_from_slice(&value.to_le_bytes());
        put(24, steer);
        put(28, 90.);
        put(32, heading.sin() * 25.);
        put(40, heading.cos() * 25.);
        put(308, force);
        for (i, angle) in slip.into_iter().enumerate() {
            put(656 + i * 4, angle);
        }
        raw
    }

    #[derive(Default)]
    struct Run {
        turn: Turn,
        ms: u64,
        heading: f32,
        brake: f32,
    }

    const GRIP: [f32; 4] = [0.06, 0.06, 0.05, 0.05];
    const PUSH: [f32; 4] = [0.15, 0.14, 0.04, 0.05];
    const AC_TURN: Tyres = Tyres {
        source: "ac-udp",
        age_ms: Some(0),
        slip_angle: Some([Some(3.), Some(3.), Some(2.), Some(2.)]),
        load: Some([Some(1500.), Some(5500.), Some(2200.), Some(5500.)]),
        nd_slip: Some([Some(0.5), Some(0.5), Some(0.4), Some(0.4)]),
        mz: None,
    };

    fn inside_wheel_lifted() -> Tyres {
        Tyres {
            slip_angle: Some([0., 12., 3.5, 4.].map(Some)),
            load: Some([0., 4200., 1100., 4500.].map(Some)),
            nd_slip: Some([0., 2.1, 0.8, 0.7].map(Some)),
            ..AC_TURN
        }
    }

    impl Run {
        fn drive_ac(&mut self, duration: u64, steer: f32, force: f32, tyres: Tyres) -> Option<f32> {
            let mut metrics = Metrics {
                in_pit_lane: Some(false),
                ..Default::default()
            };
            let mut level = None;
            for _ in 0..duration / 10 {
                self.ms += 10;
                self.heading += 0.005;
                let raw = corner(steer, self.heading, force, [0.; 4]);
                let page = PageView(&raw);
                metrics.update_common_physics(&page);
                metrics.brake = Some(self.brake);
                level = self.turn.observe(self.ms, &page, &metrics, tyres);
            }
            level
        }

        fn drive(
            &mut self,
            duration: u64,
            steer: f32,
            rate: f32,
            force: f32,
            slip: [f32; 4],
        ) -> f32 {
            let mut metrics = Metrics {
                in_pit_lane: Some(false),
                ..Default::default()
            };
            for _ in 0..duration / 10 {
                self.ms += 10;
                self.heading += rate * 0.01;
                let raw = corner(steer, self.heading, force, slip);
                metrics.update_physics(&PageView(&raw), &mut self.turn, self.ms);
            }
            metrics.excess_steering_pct.unwrap()
        }
    }

    #[test]
    fn ac_keeps_the_loaded_turn_through_lift_and_a_brief_force_rebound() {
        let mut run = Run::default();
        let push = inside_wheel_lifted();
        assert_eq!(run.drive_ac(500, 0.15, 0.8, AC_TURN), Some(0.));
        assert_eq!(run.drive_ac(70, 0.4, 0.4, push), Some(0.));
        assert_eq!(run.drive_ac(300, 0.5, 0.4, push), Some(50.));
        // Two dips separated by a rebound, as in Spiegelkurve.
        for _ in 0..16 {
            assert_eq!(run.drive_ac(10, 0.55, 0.9, push), Some(50.));
        }
        assert_eq!(run.drive_ac(300, 0.55, 0.2, push), Some(75.));
        assert_eq!(run.drive_ac(300, 0.55, 0.9, push), Some(0.));
    }

    #[test]
    fn ac_brief_rear_unload_preserves_a_confirmed_drop_only() {
        let push = inside_wheel_lifted();
        let unload = Tyres {
            load: Some([0., 5000., 0., 200.].map(Some)),
            ..push
        };
        let mut run = Run::default();
        run.drive_ac(500, 0.2, 0.8, AC_TURN);
        run.drive_ac(70, 0.5, 0.4, push);
        assert_eq!(run.drive_ac(20, 0.5, 0., unload), Some(0.));
        assert_eq!(run.drive_ac(40, 0.5, 0.4, push), Some(0.));
        assert_eq!(run.drive_ac(300, 0.5, 0.4, push), Some(50.));
        assert_eq!(run.drive_ac(20, 0.5, 0., unload), Some(50.));
        assert_eq!(run.drive_ac(10, 0.5, 0.4, push), Some(50.));
        assert_eq!(run.drive_ac(60, 0.5, 0., unload), None);
        assert_eq!(run.drive_ac(10, 0.5, 0.4, push), Some(0.));
    }

    #[test]
    fn ac_cannot_hold_through_unwind_or_missing_contact() {
        for (steer, loads) in [
            (0.25, [0., 5000., 0., 0.]),
            (0.5, [0., 0., 2000., 3000.]),
            (0.5, [0.; 4]),
        ] {
            let mut run = Run::default();
            let push = inside_wheel_lifted();
            run.drive_ac(500, 0.2, 0.8, AC_TURN);
            assert_eq!(run.drive_ac(300, 0.5, 0.4, push), Some(50.));
            let tyres = Tyres {
                load: Some(loads.map(Some)),
                ..push
            };
            assert_eq!(run.drive_ac(10, steer, 0., tyres), None);
            assert!(run.turn.peak.is_none());
        }
    }

    #[test]
    fn ac_hard_braking_and_repeated_packets_cannot_raise_a_warning() {
        let push = inside_wheel_lifted();
        let mut run = Run::default();
        run.drive_ac(500, 0.2, 0.8, AC_TURN);
        run.brake = 1.;
        assert_eq!(run.drive_ac(300, 0.5, 0.4, push), Some(0.));
        run.brake = 0.;
        assert_eq!(run.drive_ac(300, 0.5, 0.4, push), Some(50.));
        let repeated = Tyres {
            age_ms: Some(10),
            ..push
        };
        assert_eq!(run.drive_ac(10, 0.5, 0., repeated), Some(50.));
        assert_eq!(run.drive_ac(10, 0.25, 0., repeated), Some(0.));
    }

    #[test]
    fn ac_large_lock_requires_disproportionately_low_response_and_front_slip() {
        for (rate, slip, expected) in [(0.8, 2.1, 50.), (1.2, 2.1, 0.), (0.8, 1.5, 0.)] {
            let mut run = Run::default();
            run.drive_ac(500, 0.2, 0.8, AC_TURN);
            let tyres = Tyres {
                nd_slip: Some([0., slip, 0.8, 0.7].map(Some)),
                ..inside_wheel_lifted()
            };
            for _ in 0..50 {
                run.heading += (rate - 0.5) * 0.01;
                run.drive_ac(10, 0.6, 0.4, tyres);
            }
            assert_eq!(run.turn.level(), expected);
        }
    }

    #[test]
    fn ac_cancels_the_hold_on_unwind_or_grip_recovery() {
        for (steer, tyres) in [(0.3, inside_wheel_lifted()), (0.5, AC_TURN)] {
            let mut run = Run::default();
            run.drive_ac(500, 0.15, 0.8, AC_TURN);
            assert_eq!(
                run.drive_ac(400, 0.5, 0.4, inside_wheel_lifted()),
                Some(50.)
            );
            assert_eq!(run.drive_ac(90, steer, 0.9, tyres), Some(0.));
        }
    }

    #[test]
    fn ac_requires_front_slip_on_the_loaded_wheel_and_contact_on_both_axles() {
        for slip in [[3., 0.7, 0.3, 0.4], [0., 1.4, 1.4, 1.5]] {
            let mut run = Run::default();
            run.drive_ac(500, 0.2, 0.8, AC_TURN);
            let tyres = Tyres {
                nd_slip: Some(slip.map(Some)),
                ..inside_wheel_lifted()
            };
            for _ in 0..40 {
                assert_eq!(run.drive_ac(10, 0.4, 0.2, tyres), Some(0.));
            }
        }
        for loads in [[0.; 4], [0., 0., 2000., 4000.], [2000., 4000., 0., 0.]] {
            let mut tyres = inside_wheel_lifted();
            tyres.load = Some(loads.map(Some));
            assert!(tyres.axles().is_none());
        }
        let mut missing = inside_wheel_lifted();
        missing.nd_slip = None;
        assert!(missing.axles().is_none());
    }

    #[test]
    fn light_wheel_at_fixed_lock_warns_until_force_returns() {
        for sign in [-1., 1.] {
            let mut run = Run::default();
            let s = sign * 0.3;
            assert_eq!(run.drive(700, s, sign * 0.5, -sign * 0.8, GRIP), 0.);
            assert_eq!(run.drive(70, s, 0., -sign * 0.2, PUSH), 0.);
            assert_eq!(run.drive(500, s, 0., -sign * 0.2, PUSH), 75.);
            assert_eq!(run.drive(3000, s, 0., -sign * 0.2, PUSH), 75.);
            assert_eq!(run.drive(300, s * 0.9, 0., -sign * 0.8, PUSH), 0.);
        }
    }

    #[test]
    fn slow_and_fast_excess_input_report_the_same_force_loss() {
        for steps in [20, 150] {
            let mut run = Run::default();
            run.drive(500, 0.2, 0.5, 0.8, GRIP);
            for step in 1..=steps {
                let t = step as f32 / steps as f32;
                let front = 0.06 + 0.06 * t;
                run.drive(
                    10,
                    0.2 + t * 0.1,
                    0.5,
                    0.8 - t * 0.4,
                    [front, front, 0.05, 0.05],
                );
            }
            assert_eq!(run.drive(400, 0.3, 0.5, 0.4, PUSH), 50.);
            assert_eq!(run.drive(400, 0.4, 0.5, 0., PUSH), 100.);
            assert_eq!(run.drive(400, 0.2, 0.5, 0.8, GRIP), 0.);
        }
    }

    #[test]
    fn no_warning_for_normal_response_grip_loss_alone_rear_slip_or_countersteering() {
        for (steer, rate, force, slip) in [
            (0.3, 0.75, 0.2, PUSH),
            (0.3, 0.1, 0.8, PUSH),
            (0.3, 0.5, 0.1, GRIP),
            (0.3, 0., 0.1, [0.15; 4]),
            (0.3, 0., 0.1, [0.15, 0.15, 0.3, 0.3]),
            (-0.3, 0.5, 0.1, PUSH),
            (0.3, -0.5, 0.1, PUSH),
            (0.3, 0., 0.1, [0.001, 0.001, 0., 0.]),
        ] {
            let mut run = Run::default();
            run.drive(500, 0.2, 0.5, 0.8, GRIP);
            for _ in 0..60 {
                assert_eq!(
                    run.drive(10, steer, rate, force, slip),
                    0.,
                    "{steer} {rate} {force} {slip:?}"
                );
            }
        }
        let mut run = Run::default();
        assert_eq!(
            run.drive(800, 0.3, 0., 0.1, PUSH),
            0.,
            "no loaded reference at startup"
        );
    }

    #[test]
    fn normal_turn_in_has_no_alert_and_a_source_change_requires_a_new_peak() {
        let mut run = Run::default();
        run.drive(400, 0.1, 0.25, 0.4, [0.03; 4]);
        for i in 1..=40 {
            let steer = 0.1 + i as f32 * 0.0025;
            assert_eq!(
                run.drive(10, steer, steer * 2.5, steer * 4., [steer * 0.3; 4]),
                0.
            );
        }
        run.drive(500, 0.2, 0.5, 0.8, GRIP);
        assert_eq!(run.drive(500, 0.3, 0., 0.2, PUSH), 75.);
        let raw = corner(0.3, run.heading, 0.2, PUSH);
        let page = PageView(&raw);
        let mut metrics = Metrics {
            in_pit_lane: Some(false),
            ..Default::default()
        };
        metrics.update_common_physics(&page);
        let switch = Tyres {
            source: "ac-plugin",
            slip_angle: Some([8., 8., 2., 2.].map(Some)),
            ..Tyres::acc(&page)
        };
        assert_eq!(
            run.turn.observe(run.ms + 10, &page, &metrics, switch),
            Some(0.)
        );
        assert!(run.turn.peak.is_none());
    }

    #[test]
    fn no_flash_on_a_short_unload_or_a_single_tyre_spike() {
        let mut run = Run::default();
        run.drive(500, 0.2, 0.5, 0.8, GRIP);
        for slip in [PUSH, [0.3, 0.06, 0.05, 0.05]] {
            for _ in 0..3 {
                assert_eq!(run.drive(10, 0.3, 0., 0., slip), 0.);
            }
            for _ in 0..50 {
                assert_eq!(run.drive(10, 0.2, 0.5, 0.8, GRIP), 0.);
            }
        }
    }

    #[test]
    fn recovery_of_either_grip_or_response_clears_the_alert() {
        for (rate, slip) in [(0.8, PUSH), (0.5, GRIP)] {
            let mut run = Run::default();
            run.drive(500, 0.2, 0.5, 0.8, GRIP);
            assert_eq!(run.drive(500, 0.3, 0.5, 0.2, PUSH), 75.);
            assert_eq!(run.drive(300, 0.3, rate, 0.2, slip), 0.);
        }
    }

    #[test]
    fn resets_on_gaps_reversals_missing_data_and_lift_off() {
        for (gap, steer) in [(150, 0.35), (0, -0.35)] {
            let mut run = Run::default();
            run.drive(500, 0.2, 0.5, 0.8, GRIP);
            assert_eq!(run.drive(500, 0.35, 0., 0.2, PUSH), 75.);
            run.ms += gap;
            assert_eq!(run.drive(10, steer, 0., 0.2, PUSH), 0.);
        }
        let mut m = Metrics {
            in_pit_lane: Some(false),
            ..Default::default()
        };
        let mut turn = Turn::default();
        let raw = corner(0.2, 0., 0.7, GRIP);
        for (offset, value) in [
            (28, 20.),
            (32, f32::NAN),
            (660, f32::INFINITY),
            (664, f32::NAN),
            (308, f32::NAN),
            (72, 4500.),
        ] {
            let mut bad = raw;
            bad[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            m.update_physics(&PageView(&bad), &mut turn, 810);
            assert!(m.excess_steering_pct.is_none());
        }
        m.in_pit_lane = Some(true);
        m.update_physics(&PageView(&raw), &mut turn, 820);
        assert!(m.excess_steering_pct.is_none());
    }
}
