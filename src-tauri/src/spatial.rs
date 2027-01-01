use serde::{Serialize, Serializer, ser::SerializeStruct};
use std::{
    collections::HashSet,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

const MAX_RADAR_RANGE_M: f32 = 60.0;
const MAX_RADAR_HEIGHT_DELTA_M: f32 = 2.5;
const MAX_RECORDING_POINTS: usize = 12_000;
const MAX_PATH_POINTS: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    fn delta(self, other: Self) -> Self {
        Self {
            x: self.x - other.x,
            y: self.y - other.y,
        }
    }

    fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y
    }

    fn scale(self, by: f32) -> Self {
        Self {
            x: self.x * by,
            y: self.y * by,
        }
    }

    fn length(self) -> f32 {
        self.x.hypot(self.y)
    }

    fn midpoint(self, other: Self) -> Self {
        Self {
            x: (self.x + other.x) / 2.0,
            y: (self.y + other.y) / 2.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Point3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Point3 {
    fn horizontal(self) -> Point {
        Point {
            x: self.x,
            y: self.z,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RadarPoint {
    pub(super) id: i32,
    pub(super) x: f32,
    pub(super) y: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CarPoint {
    id: i32,
    #[serde(flatten)]
    pub(super) point: Point,
    pub(super) player: bool,
}

pub struct SpatialFrame {
    cars: Vec<(i32, Point3)>,
    player_id: i32,
    player: Point3,
}

impl SpatialFrame {
    pub fn new(mut cars: Vec<(i32, Point3)>, player_id: i32) -> Option<Self> {
        let mut player = cars.iter().filter(|(id, _)| *id == player_id);
        let player_position = player.next()?.1;
        if player.next().is_some() {
            return None;
        }
        let mut ids = HashSet::new();
        cars.retain(|(id, _)| ids.insert(*id));
        Some(Self {
            cars,
            player_id,
            player: player_position,
        })
    }

    pub fn player_point(&self) -> Point {
        self.player.horizontal()
    }

    pub fn map_cars(&self) -> Vec<CarPoint> {
        self.cars
            .iter()
            .map(|(id, position)| CarPoint {
                id: *id,
                point: position.horizontal(),
                player: *id == self.player_id,
            })
            .collect()
    }

    pub fn radar_cars(&self, wheels: [Point3; 4]) -> Option<Vec<RadarPoint>> {
        let [fl, fr, rl, rr] = wheels.map(Point3::horizontal);
        let front = fl.midpoint(fr);
        let rear = rl.midpoint(rr);
        let center = front.midpoint(rear);
        let forward_axis = front.delta(rear);
        let right_axis = fr.midpoint(rr).delta(fl.midpoint(rl));
        let wheelbase = forward_axis.length();
        let track_width = right_axis.length();
        if !(1.4..=5.0).contains(&wheelbase)
            || !(0.75..=3.5).contains(&track_width)
            || center.delta(self.player_point()).length() > 8.0
        {
            return None;
        }

        let forward = forward_axis.scale(1.0 / wheelbase);
        let measured_right = right_axis.scale(1.0 / track_width);
        if measured_right.dot(forward).abs() > 0.35 {
            return None;
        }
        let perpendicular = Point {
            x: forward.y,
            y: -forward.x,
        };
        let right = perpendicular.scale(perpendicular.dot(measured_right).signum());
        Some(
            self.cars
                .iter()
                .filter_map(|(id, position)| {
                    if *id == self.player_id
                        || (position.y - self.player.y).abs() > MAX_RADAR_HEIGHT_DELTA_M
                    {
                        return None;
                    }
                    let delta = position.horizontal().delta(self.player_point());
                    (delta.length() <= MAX_RADAR_RANGE_M).then(|| RadarPoint {
                        id: *id,
                        x: delta.dot(right),
                        y: delta.dot(forward),
                    })
                })
                .collect(),
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrackPath {
    pub id: u64,
    points: Arc<[Point]>,
}

impl Serialize for TrackPath {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut path = serializer.serialize_struct("TrackPath", 2)?;
        path.serialize_field("id", &self.id)?;
        path.serialize_field("points", self.points.as_ref())?;
        path.end()
    }
}

#[derive(Default)]
pub struct LapPath {
    previous_lap: Option<i32>,
    armed_lap: Option<i32>,
    recording: Option<Recording>,
    pub path: Option<TrackPath>,
}

struct Recording {
    points: Vec<Point>,
    observed: Point,
    last_ms: u64,
    max_progress: f32,
}

impl Recording {
    fn continues_at(&self, point: Point, now: u64) -> bool {
        now.saturating_sub(self.last_ms) <= 750 && self.observed.delta(point).length() <= 100.0
    }

    fn finish(mut self, point: Point, now: u64) -> Option<TrackPath> {
        if self.max_progress < 0.88
            || self.points.len() < 64
            || self.points[0].delta(point).length() > 45.0
            || !self.continues_at(point, now)
        {
            return None;
        }
        self.points.push(point);
        let points = simplify_path(&self.points);
        static LAST_ID: AtomicU64 = AtomicU64::new(0);
        let id = LAST_ID.fetch_add(1, Ordering::Relaxed) + 1;
        Some(TrackPath {
            id,
            points: points.into(),
        })
    }
}

impl LapPath {
    pub fn break_continuity(&mut self) {
        self.cancel_recording();
        self.previous_lap = None;
    }

    pub fn cancel_recording(&mut self) {
        self.armed_lap = None;
        self.recording = None;
    }

    pub fn observe(
        &mut self,
        lap: Option<i32>,
        progress: Option<f32>,
        eligible: bool,
        player: Option<Point>,
        now: u64,
    ) {
        let Some(lap) = lap else {
            self.break_continuity();
            return;
        };
        let previous = self.previous_lap.replace(lap);
        if previous.is_some_and(|previous| lap < previous) {
            *self = Self {
                previous_lap: Some(lap),
                ..Self::default()
            };
        }
        if self.path.is_some() {
            return;
        }
        let (Some(progress), Some(player)) = (progress, player) else {
            self.break_continuity();
            return;
        };

        if previous.is_some_and(|previous| lap != previous) {
            if previous != Some(lap - 1) {
                self.cancel_recording();
                return;
            }
            self.path = self
                .recording
                .take()
                .and_then(|lap| lap.finish(player, now));
            self.armed_lap = Some(lap);
        }
        if self.path.is_some() || !eligible {
            self.cancel_recording();
            return;
        }

        if self.armed_lap == Some(lap) && progress < 0.03 {
            self.recording = Some(Recording {
                points: vec![player],
                observed: player,
                last_ms: now,
                max_progress: progress,
            });
            self.armed_lap = None;
            return;
        }
        let Some(recording) = &mut self.recording else {
            return;
        };
        if !recording.continues_at(player, now) || recording.points.len() >= MAX_RECORDING_POINTS {
            self.recording = None;
            return;
        }
        recording.observed = player;
        recording.last_ms = now;
        recording.max_progress = recording.max_progress.max(progress);
        if recording.points.last().unwrap().delta(player).length() >= 2.0 {
            recording.points.push(player);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f32, y: f32, z: f32) -> Point3 {
        Point3 { x, y, z }
    }

    #[test]
    fn radar_resolves_player_by_id_and_filters_separated_traffic() {
        let spatial = SpatialFrame::new(
            vec![
                (12, p(6.0, 1.0, -7.0)),
                (4, p(0.0, 1.0, 0.0)),
                (24, p(3.0, 9.0, 0.0)),
                (33, p(0.0, 1.0, 65.0)),
            ],
            4,
        )
        .unwrap();
        let wheels = [
            p(-1.0, 0.0, 1.4),
            p(1.0, 0.0, 1.4),
            p(-1.0, 0.0, -1.4),
            p(1.0, 0.0, -1.4),
        ];
        assert_eq!(
            spatial.radar_cars(wheels).unwrap(),
            vec![RadarPoint {
                id: 12,
                x: 6.0,
                y: -7.0
            }]
        );
        assert!(spatial.map_cars()[1].player);
        assert!(spatial.radar_cars([p(0.0, 0.0, 0.0); 4]).is_none());
        assert!(SpatialFrame::new(vec![(9, p(0.0, 0.0, 0.0))], 4).is_none());
    }

    fn circle(progress: f32) -> Point {
        let angle = progress * std::f32::consts::TAU;
        Point {
            x: 400.0 * angle.cos(),
            y: 400.0 * angle.sin(),
        }
    }

    #[test]
    fn map_rejects_partial_and_invalid_laps_then_learns_a_complete_loop() {
        let mut capture = LapPath::default();
        let mut now = 0;
        for lap in 1..=3 {
            for i in (if lap == 1 { 40 } else { 0 })..100 {
                let progress = i as f32 / 100.0;
                now += 50;
                let valid = !(lap == 2 && i >= 30);
                capture.observe(
                    Some(lap),
                    Some(progress),
                    valid,
                    Some(circle(progress)),
                    now,
                );
            }
            assert!(capture.path.is_none());
        }
        capture.observe(Some(4), Some(0.0), true, Some(circle(0.0)), now + 50);
        let path = capture.path.as_ref().unwrap();
        assert!(path.points.len() > 20 && path.points.len() <= MAX_PATH_POINTS);
        assert_eq!(path.points.first(), path.points.last());
        let id = path.id;
        capture.break_continuity();
        assert_eq!(capture.path.as_ref().unwrap().id, id);
        capture.observe(Some(4), Some(0.5), true, Some(circle(0.5)), now + 500);
        capture.observe(Some(1), Some(0.0), true, Some(circle(0.0)), now + 550);
        assert!(capture.path.is_none());
    }
}

fn simplify_path(points: &[Point]) -> Vec<Point> {
    let last = points.len() - 1;
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[last] = true;
    let mut pending = vec![(0, last)];
    while let Some((first, end)) = pending.pop() {
        let line = points[end].delta(points[first]);
        let length_squared = line.dot(line);
        let mut furthest = None;
        let mut max_squared = 1.5 * 1.5;
        for index in first + 1..end {
            let offset = points[index].delta(points[first]);
            let along = if length_squared > 0.0 {
                (offset.dot(line) / length_squared).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let error = offset.delta(line.scale(along));
            let distance_squared = error.dot(error);
            if distance_squared > max_squared {
                max_squared = distance_squared;
                furthest = Some(index);
            }
        }
        if let Some(index) = furthest {
            keep[index] = true;
            pending.extend([(first, index), (index, end)]);
        }
    }
    let reduced: Vec<_> = points
        .iter()
        .zip(keep)
        .filter_map(|(point, keep)| keep.then_some(*point))
        .collect();
    if reduced.len() <= MAX_PATH_POINTS {
        return reduced;
    }
    (0..MAX_PATH_POINTS)
        .map(|i| reduced[i * (reduced.len() - 1) / (MAX_PATH_POINTS - 1)])
        .collect()
}
