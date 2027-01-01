//! Optional in-game Python app. AC's own graphics page contains only the player.
use super::super::race::{Driver, History, distance};
use super::{PageView, Slip, SpatialFrame, Tyres};
use crate::platform::Mapping;
use std::collections::HashMap;

const LIMIT: usize = 128;
const HEADER: usize = 48;
const CAR: usize = 20;
const SIZE: usize = HEADER + LIMIT * CAR + 4;
// v1 exposes only front angles. Keep positions and slip ratios available.
const V1_SIZE: usize = SIZE - 8;
const DRIVER: usize = 5 * 4 + 64;
const V3_SIZE: usize = SIZE + LIMIT * DRIVER;

fn driver(page: &PageView<'_>, id: i32) -> Driver {
    let start = SIZE - 4 + id as usize * DRIVER;
    let name = &page.0[start + 20..start + DRIVER];
    let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
    Driver {
        id,
        name: std::str::from_utf8(&name[..end])
            .ok()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
            .map(str::to_owned),
        position: page.integer(start, 0..=LIMIT as i32),
        laps: page.integer(start + 4, 0..=10_000),
        last_lap_ms: page.integer(start + 8, 1..=3_600_000),
        best_lap_ms: page.integer(start + 12, 1..=3_600_000),
        in_pit: page.boolean(start + 16),
        ..Default::default()
    }
}

pub(super) struct Frame {
    pub(super) drivers: Option<Vec<Driver>>,
    pub(super) spatial: SpatialFrame,
    pub(super) all_positions: bool,
    pub(super) slip: Slip,
    pub(super) valid: Option<(i32, bool)>,
    pub(super) gaps: [Option<i32>; 2],
}

#[derive(Default)]
pub(super) struct Plugin {
    mapping: Option<Mapping>,
    legacy: bool,
    v3: bool,
    next: u64,
    sequence: Option<u32>,
    pub(super) updated: u64,
    pub(super) histories: HashMap<i32, History>,
    pub(super) frame: Option<Frame>,
}

impl Plugin {
    pub(super) fn poll(&mut self, now: u64) {
        if now < self.next {
            return;
        }
        if self.mapping.is_none() {
            self.mapping = Mapping::open(r"Local\Ovelair_AC_v3", V3_SIZE).ok();
            self.v3 = self.mapping.is_some();
            if !self.v3 {
                self.mapping = Mapping::open(r"Local\Ovelair_AC_v2", SIZE).ok();
            }
            self.legacy = self.mapping.is_none();
            if self.legacy {
                self.mapping = Mapping::open(r"Local\Ovelair_AC_v1", V1_SIZE).ok();
            }
        }
        let Some(mapping) = &self.mapping else {
            self.next = now + 500;
            return;
        };
        self.next = now + 25;
        if self.v3 {
            if let Some(raw) = mapping.stable::<V3_SIZE>() {
                self.observe(&PageView(&raw), now);
            }
        } else if self.legacy {
            if let Some(raw) = mapping.stable::<V1_SIZE>() {
                self.observe(&PageView(&raw), now);
            }
        } else if let Some(raw) = mapping.stable::<SIZE>() {
            self.observe(&PageView(&raw), now);
        }
        if now.saturating_sub(self.updated) > 200 {
            *self = Self::default();
            self.next = now + 250;
        }
    }

    fn observe(&mut self, page: &PageView<'_>, now: u64) {
        let Some(seq) = page.id() else { return };
        if seq == 0 {
            self.sequence = None;
            self.frame = None;
            self.histories.clear();
            return;
        }
        if page.int(page.0.len() - 4) != Some(seq as i32) || self.sequence == Some(seq) {
            return;
        }
        if self.sequence.is_some_and(|last| seq < last) || now.saturating_sub(self.updated) > 200 {
            self.histories.clear();
        }
        self.updated = now;
        // A handle kept alive by another reader can contain a frozen old frame.
        if self.sequence.replace(seq).is_none() {
            return;
        }
        self.frame = self.decode(page, now);
    }

    fn decode(&mut self, page: &PageView<'_>, now: u64) -> Option<Frame> {
        let header = match page.0.len() {
            SIZE | V3_SIZE => HEADER,
            V1_SIZE => HEADER - 8,
            _ => return None,
        };
        let count = page.integer(4, 1..=LIMIT as i32)? as usize;
        let mut cars = Vec::with_capacity(count);
        let mut positions = [None; LIMIT];
        let mut seen = [false; LIMIT];
        let mut drivers = (page.0.len() == V3_SIZE).then(|| Vec::with_capacity(count));
        for i in 0..count {
            let at = header + i * CAR;
            let id = page.integer(at, 0..=LIMIT as i32 - 1)?;
            if std::mem::replace(&mut seen[id as usize], true) {
                return None;
            }
            positions[id as usize] = page.real(at + 16, 0.0..=1.0).map(f64::from);
            if let Some(rows) = &mut drivers {
                let mut row = driver(page, id);
                row.progress = positions[id as usize];
                rows.push(row);
            }
            if let Some(point) = page.point(at + 4) {
                cars.push((id, point));
            }
        }
        let all_positions = cars.len() == count;
        let spatial = SpatialFrame::new(cars, 0)?;
        self.histories
            .retain(|&id, _| positions[id as usize].is_some());
        let mut nearest = [None; 2];
        for (index, position) in positions.iter().enumerate() {
            let Some(p) = *position else {
                continue;
            };
            let id = index as i32;
            self.histories.entry(id).or_default().push(p, now);
            let Some(player) = positions[0] else { continue };
            if id == 0 {
                continue;
            }
            let delta = distance(player, p);
            let side = usize::from(delta < 0.);
            let lead = delta.abs();
            if nearest[side].is_none_or(|(_, d)| lead < d) {
                nearest[side] = Some((if side == 0 { id } else { 0 }, lead));
            }
        }
        let gaps = nearest.map(|car| {
            let (leader, lead) = car?;
            self.histories.get(&leader)?.gap(lead, now)
        });
        let valid = page
            .integer(8, 0..=10_000)
            .zip(page.boolean(12))
            .map(|(laps, invalid)| (laps + 1, !invalid));
        Some(Frame {
            drivers,
            spatial,
            all_positions,
            slip: Slip {
                ratios: page.values(16, -10.0..=10.0),
                tyres: Tyres {
                    source: "ac-plugin",
                    age_ms: None,
                    slip_angle: if header == HEADER {
                        page.values(32, -180.0..=180.0)
                    } else {
                        None
                    },
                    load: None,
                    nd_slip: None,
                    mz: None,
                },
            },
            valid,
            gaps,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::mapping_test::Publisher;

    #[test]
    fn v3_slots_preserve_driver_ids_and_official_positions_across_disconnects() {
        let mut ac = super::super::State::default();
        let mut raw = [0; V3_SIZE];
        raw[4] = 2;
        raw[HEADER + CAR] = 9;
        for (id, rank, name) in [(0, 1, "Player"), (9, 0, "Соперник")] {
            let start = SIZE - 4 + id * DRIVER;
            raw[start] = rank;
            raw[start + 4] = 3;
            raw[start + 8..start + 12].copy_from_slice(&91_300i32.to_le_bytes());
            raw[start + 12..start + 16].copy_from_slice(&(-1i32).to_le_bytes());
            raw[start + 16..start + 20].copy_from_slice(&(-1i32).to_le_bytes());
            raw[start + 20..start + 20 + name.len()].copy_from_slice(name.as_bytes());
        }
        for seq in 1..=2 {
            raw[0] = seq;
            raw[V3_SIZE - 4] = seq;
            ac.plugin.observe(&PageView(&raw), u64::from(seq) * 40);
        }
        let board = ac.board(Some(2), true);
        assert_eq!(board.status, "live");
        let rival = board.rows.iter().find(|r| r.id == 9).unwrap();
        assert_eq!(rival.position, Some(1));
        assert_eq!(rival.name.as_deref(), Some("Соперник"));
        assert_eq!(rival.last_lap_ms, Some(91_300));
        assert_eq!(rival.best_lap_ms, None);
        assert_eq!(rival.in_pit, None);
        raw[4] = 1;
        raw[0] = 3;
        raw[V3_SIZE - 4] = 3;
        ac.plugin.observe(&PageView(&raw), 120);
        assert_eq!(ac.board(Some(2), true).rows.len(), 1);
        ac.plugin.frame = ac.plugin.decode(&PageView(&raw[..SIZE]), 150);
        let legacy = ac.board(Some(2), true);
        assert_eq!(legacy.status, "legacy");
        assert!(legacy.rows.is_empty());
    }

    #[test]
    fn v1_keeps_positions_and_ratios_but_only_v2_can_supply_both_axles() {
        let mut plugin = Plugin::default();
        for (size, header) in [(V1_SIZE, 40), (SIZE, 48)] {
            let mut raw = vec![0; size];
            raw[4] = 2;
            raw[header + CAR] = 1;
            raw[16..20].copy_from_slice(&0.2f32.to_le_bytes());
            for (i, value) in [7f32, 8., 2., 3.].into_iter().enumerate() {
                if 32 + 4 * i < header {
                    raw[32 + 4 * i..36 + 4 * i].copy_from_slice(&value.to_le_bytes());
                }
            }
            let frame = plugin.decode(&PageView(&raw), 10).unwrap();
            assert_eq!(frame.spatial.map_cars().len(), 2);
            assert_eq!(frame.slip.ratios.unwrap()[0], Some(0.2));
            let expected = (size == SIZE).then_some([7., 8., 2., 3.].map(Some));
            assert_eq!(frame.slip.tyres.slip_angle, expected);
        }
    }

    #[test]
    fn uses_one_complete_angle_set_when_udp_is_partial_or_missing() {
        use super::super::{Metrics, State, Turn};
        let mut ac = State::default();
        let mut raw = [0; SIZE];
        raw[4] = 1;
        for (i, angle) in [7f32, 8., 2., 3.].into_iter().enumerate() {
            raw[32 + 4 * i..36 + 4 * i].copy_from_slice(&angle.to_le_bytes());
        }
        ac.plugin.frame = ac.plugin.decode(&PageView(&raw), 10);
        ac.plugin.updated = 10;
        let mut partial = ac.plugin.frame.as_ref().unwrap().slip;
        partial.tyres.source = "ac-udp";
        partial.tyres.slip_angle = Some([Some(0.11), Some(0.12), None, Some(0.04)]);
        ac.remote.slip = Some(partial);
        ac.remote.updated = Some(20);
        let mut turn = Turn::default();
        let mut data = Metrics::default();
        let page = PageView(&[0; crate::platform::AC_PHYSICS_END]);
        ac.physics(&mut data, &page, &mut turn, 30);
        let trace = serde_json::to_value(turn.trace).unwrap();
        assert_eq!(trace["tyres"]["source"], "ac-plugin");
        assert_eq!(trace["tyres"]["ageMs"], 20);
        assert_eq!(
            trace["tyres"]["slipAngle"],
            serde_json::json!([7., 8., 2., 3.])
        );
        ac.physics(&mut data, &page, &mut turn, 90);
        let trace = serde_json::to_value(turn.trace).unwrap();
        assert!(trace["tyres"]["slipAngle"].is_null());
    }

    #[test]
    fn grid_starts_do_not_accumulate_a_gap_while_stationary() {
        let mut history = History::default();
        for ms in (0..5_000).step_by(50) {
            history.push(0.35, ms);
        }
        assert_eq!(history.gap(0., 4950), Some(0));
        assert_eq!(history.gap(0.01, 4950), None);
    }

    #[test]
    fn missing_rival_coordinates_do_not_report_a_clear_track_or_hide_other_cars() {
        let mut ac = super::super::State::default();
        let mut raw = [0; SIZE];
        raw[4] = 2;
        raw[HEADER + CAR] = 1;
        raw[HEADER + CAR + 4..HEADER + CAR + 8].copy_from_slice(&f32::NAN.to_le_bytes());
        let wheels = [(-0.8, 1.4), (0.8, 1.4), (-0.8, -1.4), (0.8, -1.4)]
            .map(|(x, z)| super::super::Point3 { x, y: 0., z });
        ac.plugin.frame = ac.plugin.decode(&PageView(&raw), 10);
        assert_eq!(ac.spatial().unwrap().map_cars().len(), 1);
        assert!(ac.radar(wheels).is_none());
        raw[4] = 3;
        raw[HEADER + CAR * 2] = 2;
        raw[HEADER + CAR * 2 + 12..HEADER + CAR * 2 + 16].copy_from_slice(&4f32.to_le_bytes());
        ac.plugin.frame = ac.plugin.decode(&PageView(&raw), 20);
        assert_eq!(ac.spatial().unwrap().map_cars().len(), 2);
        assert_eq!(ac.radar(wheels).unwrap().len(), 1);
    }

    #[test]
    fn frozen_mapping_expires_and_radar_recovers_after_restart() {
        let mut plugin = Plugin::default();
        let mut geometry = [0; 468];
        for (i, (x, z)) in [(-0.8f32, 1.4f32), (0.8, 1.4), (-0.8, -1.4), (0.8, -1.4)]
            .into_iter()
            .enumerate()
        {
            let at = 420 + i * 12;
            geometry[at..at + 4].copy_from_slice(&x.to_le_bytes());
            geometry[at + 8..at + 12].copy_from_slice(&z.to_le_bytes());
        }
        let contacts = PageView(&geometry).wheel_contacts().unwrap();
        for start in [0, 1000] {
            let (mut publisher, mapping) = Publisher::new("ac-plugin", SIZE);
            plugin.mapping = Some(mapping);
            publisher.put(4, &2i32.to_le_bytes());
            publisher.put(HEADER + CAR, &1i32.to_le_bytes());
            publisher.put(HEADER + CAR + 12, &5f32.to_le_bytes());
            for tick in 1..=2u32 {
                publisher.put(0, &tick.to_le_bytes());
                publisher.put(SIZE - 4, &tick.to_le_bytes());
                plugin.poll(start + u64::from(tick) * 40);
                assert_eq!(plugin.frame.is_some(), tick == 2);
            }
            let spatial = &plugin.frame.as_ref().unwrap().spatial;
            let radar = spatial.radar_cars(contacts).unwrap();
            assert_eq!(
                serde_json::to_value(radar).unwrap(),
                serde_json::json!([{"id":1,"x":0.0,"y":5.0}])
            );
            plugin.poll(start + 300);
            assert!(plugin.frame.is_none() && plugin.mapping.is_none());
            assert!(plugin.histories.is_empty());
        }
    }

    #[test]
    fn rejects_torn_frames_and_measures_both_gaps_across_finish() {
        let mut plugin = Plugin::default();
        let mut frame = [0; SIZE];
        frame[4] = 3;
        frame[12] = 1;
        for i in 0..3 {
            frame[HEADER + i * CAR] = i as u8;
        }
        for tick in 1..=5 {
            frame[0] = tick;
            for (i, start) in [0.98f32, 0.995, 0.955].iter().enumerate() {
                let at = HEADER + i * CAR + 16;
                frame[at..at + 4]
                    .copy_from_slice(&((start + tick as f32 * 0.01) % 1.).to_le_bytes());
            }
            frame[SIZE - 4] = tick;
            plugin.observe(&PageView(&frame), tick as u64 * 50);
            if tick == 1 {
                assert!(plugin.frame.is_none());
            }
        }
        let data = plugin.frame.as_ref().unwrap();
        assert_eq!(data.gaps, [Some(75), Some(125)]);
        assert_eq!(data.valid, Some((1, false)));
        assert_eq!(data.spatial.map_cars().len(), 3);
        frame[0] = 6;
        plugin.observe(&PageView(&frame), 300);
        assert_eq!(plugin.updated, 250);
        frame[0] = 0;
        plugin.observe(&PageView(&frame), 310);
        assert!(plugin.frame.is_none());
        frame[0] = 1;
        frame[SIZE - 4] = 1;
        plugin.observe(&PageView(&frame), 320);
        assert!(plugin.frame.is_none());
        frame[0] = 2;
        frame[SIZE - 4] = 2;
        plugin.observe(&PageView(&frame), 360);
        assert_eq!(plugin.frame.as_ref().unwrap().gaps, [None; 2]);
    }
}
