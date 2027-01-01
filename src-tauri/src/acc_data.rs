use super::spatial::{CarPoint, Point3, RadarPoint, SpatialFrame};
use serde::Serialize;
use std::ops::RangeInclusive;

#[path = "ac.rs"]
pub(super) mod ac;
#[path = "race.rs"]
pub(super) mod race;
#[path = "broadcast.rs"]
pub(super) mod broadcast;
#[path = "steering.rs"]
pub(super) mod steering;
pub(super) use steering::Turn;

pub const PHYSICS_END: usize = 772;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Metrics {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) race: Option<race::Packet>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ac: Option<ac::Details>,
    suspension_mm: Option<[Option<f32>; 4]>,
    slip_ratio: Option<[Option<f32>; 4]>,
    coolant_c: Option<f32>,
    pad_mm: Option<[Option<f32>; 4]>,
    disc_mm: Option<[Option<f32>; 4]>,
    current_tyre_set: Option<i32>,
    strategy_tyre_set: Option<i32>,
    speed_kmh: Option<f32>,
    gear: Option<i32>,
    rpm: Option<i32>,
    pub(super) max_rpm: Option<i32>,
    throttle: Option<f32>,
    brake: Option<f32>,
    clutch: Option<f32>,
    steering: Option<f32>,
    excess_steering_pct: Option<f32>,
    fuel_liters: Option<f32>,
    fuel_per_lap: Option<f32>,
    fuel_laps: Option<f32>,
    pressure_psi: Option<[Option<f32>; 4]>,
    tyre_temp_c: Option<[Option<f32>; 4]>,
    brake_temp_c: Option<[Option<f32>; 4]>,
    tc_level: Option<i32>,
    tc_cut: Option<i32>,
    abs_level: Option<i32>,
    engine_map: Option<i32>,
    damage: Option<[Option<f32>; 5]>,
    current_lap_ms: Option<i32>,
    last_lap_ms: Option<i32>,
    best_lap_ms: Option<i32>,
    delta_ms: Option<i32>,
    sector: Option<i32>,
    sector_ms: Option<i32>,
    pub(super) lap: Option<i32>,
    pub(super) valid_lap: Option<bool>,
    pub(super) progress: Option<f32>,
    position: Option<i32>,
    gap_ahead_ms: Option<i32>,
    gap_behind_ms: Option<i32>,
    session_ms: Option<u32>,
    flag: Option<&'static str>,
    pit_limiter: Option<bool>,
    pub(super) in_pit_lane: Option<bool>,
    mandatory_pits: Option<i32>,
    air_temp_c: Option<f32>,
    road_temp_c: Option<f32>,
    grip: Option<&'static str>,
    rain: Option<&'static str>,
    pub(super) radar: Option<Vec<RadarPoint>>,
    pub(super) cars: Option<Vec<CarPoint>>,
}

const LAP_TIME_LIMIT: i32 = 3_600_000;

impl Metrics {
    // Omitted keys keep their previous values on Android. Explicit nulls clear
    // unavailable signals. Move the spatial lists out before encoding slow data.
    pub fn mobile_sample(
        mut self, instruments: bool, controls: bool, slow: bool, radar: bool, map: bool,
        race: Option<&race::Subscription>,
    ) -> serde_json::Value {
        use serde_json::json;
        let packet = self.race.take();
        if !radar {
            self.radar = None;
        }
        if !map {
            self.cars = None;
        }
        let mut sample = if slow {
            let mut result = json!(self);
            let fields = result.as_object_mut().unwrap();
            if !map { fields.remove("cars"); }
            if !radar { fields.remove("radar"); }
            result
        } else {
            json!({})
        };
        if let Some(fields) = race {
            sample["race"] = packet.map_or(serde_json::Value::Null, |v| v.selected(fields));
        }
        if slow {
            return sample;
        }
        if instruments {
            sample["speedKmh"] = json!(self.speed_kmh);
            sample["gear"] = json!(self.gear);
            sample["rpm"] = json!(self.rpm);
            sample["maxRpm"] = json!(self.max_rpm);
        }
        if controls {
            sample["brake"] = json!(self.brake);
            sample["throttle"] = json!(self.throttle);
            sample["clutch"] = json!(self.clutch);
            sample["steering"] = json!(self.steering);
            sample["excessSteeringPct"] = json!(self.excess_steering_pct);
        }
        if radar { sample["radar"] = json!(self.radar); }
        if map { sample["cars"] = json!(self.cars); }
        sample
    }
}

const FLAGS: [&str; 9] = [
    "Нет флага",
    "Синий флаг",
    "Жёлтый флаг",
    "Чёрный флаг",
    "Белый флаг",
    "Клетчатый флаг",
    "Штраф",
    "Зелёный флаг",
    "Оранжевый флаг",
];

pub struct PageView<'a>(pub &'a [u8]);

impl PageView<'_> {
    pub fn int(&self, at: usize) -> Option<i32> {
        self.0
            .get(at..at + 4)?
            .try_into()
            .ok()
            .map(i32::from_le_bytes)
    }

    pub fn id(&self) -> Option<u32> {
        self.int(0).map(|id| id as u32)
    }

    fn float(&self, at: usize) -> Option<f32> {
        let value = f32::from_le_bytes(self.0.get(at..at + 4)?.try_into().ok()?);
        value.is_finite().then_some(value)
    }

    pub fn integer(&self, at: usize, range: RangeInclusive<i32>) -> Option<i32> {
        self.int(at).filter(|value| range.contains(value))
    }

    fn real(&self, at: usize, range: RangeInclusive<f32>) -> Option<f32> {
        self.float(at).filter(|value| range.contains(value))
    }

    pub fn boolean(&self, at: usize) -> Option<bool> {
        self.integer(at, 0..=1).map(|value| value == 1)
    }

    fn values<const N: usize>(
        &self,
        at: usize,
        range: RangeInclusive<f32>,
    ) -> Option<[Option<f32>; N]> {
        let values = std::array::from_fn(|i| self.real(at + 4 * i, range.clone()));
        values.iter().any(Option::is_some).then_some(values)
    }

    fn label(&self, at: usize, labels: &'static [&'static str]) -> Option<&'static str> {
        let index: usize = self.int(at)?.try_into().ok()?;
        labels.get(index).copied()
    }

    fn point(&self, at: usize) -> Option<Point3> {
        Some(Point3 {
            x: self.real(at, -100_000.0..=100_000.0)?,
            y: self.real(at + 4, -100_000.0..=100_000.0)?,
            z: self.real(at + 8, -100_000.0..=100_000.0)?,
        })
    }

    pub fn session_key(&self) -> Option<(i32, i32)> {
        Some((self.integer(8, 0..=8)?, self.integer(1320, 0..=10_000)?))
    }

    pub fn player_in_pit(&self) -> Option<bool> {
        Some(self.boolean(160)? || self.boolean(1236)?)
    }

    pub fn ac_player_in_pit(&self) -> Option<bool> {
        Some(self.boolean(160)? || self.boolean(276)?)
    }

    pub fn ac_spatial(&self) -> Option<SpatialFrame> {
        SpatialFrame::new(vec![(0, self.point(252)?)], 0)
    }

    pub fn spatial(&self) -> Option<SpatialFrame> {
        let count = self.integer(252, 1..=60)? as usize;
        let player_id = self.integer(1216, 0..=i32::MAX)?;
        // Positions and IDs are paired by slot, not by the identifier's numeric value.
        let cars = (0..count)
            .filter_map(|index| {
                Some((
                    self.integer(976 + index * 4, 0..=i32::MAX)?,
                    self.point(256 + index * 12)?,
                ))
            })
            .collect();
        SpatialFrame::new(cars, player_id)
    }

    pub fn wheel_contacts(&self) -> Option<[Point3; 4]> {
        Some([
            self.point(420)?,
            self.point(432)?,
            self.point(444)?,
            self.point(456)?,
        ])
    }


    fn flag(&self) -> Option<&'static str> {
        for (offset, flag) in [
            (1528, "Красный флаг"),
            (1524, "Клетчатый флаг"),
            (1500, "Жёлтый флаг"),
        ] {
            if self.boolean(offset) == Some(true) {
                return Some(flag);
            }
        }

        if let Some(flag) = self.label(1224, &FLAGS)
            && flag != FLAGS[0]
        {
            return Some(flag);
        }

        let sector = self.integer(164, 0..=2).map(|index| index as usize);
        let yellow_flags = [
            (1504, "Жёлтый флаг · сектор 1"),
            (1508, "Жёлтый флаг · сектор 2"),
            (1512, "Жёлтый флаг · сектор 3"),
        ];
        if let Some(index) = sector
            && self.boolean(yellow_flags[index].0) == Some(true)
        {
            return Some(yellow_flags[index].1);
        }
        for (offset, flag) in yellow_flags
            .into_iter()
            .chain([(1516, "Белый флаг"), (1520, "Зелёный флаг")])
        {
            if self.boolean(offset) == Some(true) {
                return Some(flag);
            }
        }
        self.integer(1224, 0..=0).map(|_| FLAGS[0])
    }
}

impl Metrics {
    pub(super) fn update_common_physics(&mut self, page: &PageView<'_>) {
        self.suspension_mm = page.values::<4>(184, -1.0..=1.0)
            .map(|wheels| wheels.map(|v| v.map(|m| m * 1000.0)));
        self.throttle = page.real(4, 0.0..=1.0);
        self.brake = page.real(8, 0.0..=1.0);
        self.fuel_liters = page.real(12, 0.0..=250.0);
        self.gear = page.integer(16, 0..=12).map(|raw| raw - 1);
        self.rpm = page.integer(20, 0..=20_000);
        self.steering = page.real(24, -1.0..=1.0);
        self.speed_kmh = page.real(28, 0.0..=1_000.0);
        self.pressure_psi = page.values(88, 0.01..=100.0);
        self.tyre_temp_c = page.values(152, 0.01..=250.0);
        self.damage = page.values(224, 0.0..=10_000.0);
        self.pit_limiter = page.boolean(248);
        self.air_temp_c = page.real(288, -60.0..=100.0);
        self.road_temp_c = page.real(292, -60.0..=120.0);
        self.brake_temp_c = page.values(348, 0.01..=2_000.0);
        // Shared Memory reports clutch closure; the HUD shows pedal travel.
        self.clutch = page.real(364, 0.0..=1.0).map(|closed| 1.0 - closed);
    }

    pub(super) fn update_physics(&mut self, page: &PageView<'_>, turn: &mut Turn, now: u64) {
        self.update_common_physics(page);
        self.coolant_c = page.real(712, 0.01..=200.0);
        self.pad_mm = page.values(740, 0.01..=60.0);
        self.disc_mm = page.values(756, 0.01..=60.0);
        self.excess_steering_pct = turn.observe(now, page, self, steering::Tyres::acc(page));
        self.slip_ratio = self.speed_kmh.filter(|speed| *speed >= 2.0)
            .and_then(|_| page.values(640, -10.0..=10.0));
    }

    fn update_common_graphics(&mut self, page: &PageView<'_>) {
        self.lap = page.integer(132, 0..=10_000).map(|laps| laps + 1);
        self.position = page.integer(136, 1..=250);
        self.current_lap_ms = page.integer(140, 0..=LAP_TIME_LIMIT);
        self.last_lap_ms = page.integer(144, 1..=LAP_TIME_LIMIT);
        self.best_lap_ms = page.integer(148, 1..=LAP_TIME_LIMIT);
        self.session_ms = page
            .real(152, 0.0..=172_800_000.0)
            .map(|ms| ms.round() as u32);
        self.sector = page.integer(164, 0..=9).map(|index| index + 1);
        self.sector_ms = page.integer(168, 1..=LAP_TIME_LIMIT);
        self.progress = page.real(248, 0.0..=1.0);
    }

    pub(super) fn update_ac_graphics(&mut self, page: &PageView<'_>) {
        self.update_common_graphics(page);
        self.flag = page.label(268, &FLAGS[..7]);
        self.in_pit_lane = page.boolean(276);
    }

    pub(super) fn update_graphics(&mut self, page: &PageView<'_>) {
        self.update_common_graphics(page);
        self.current_tyre_set = page.integer(1572, 1..=100);
        self.strategy_tyre_set = page.integer(1576, 1..=100);
        self.flag = page.flag();
        self.in_pit_lane = page.boolean(1236);
        self.tc_level = page.integer(1268, 0..=30);
        self.tc_cut = page.integer(1272, 0..=30);
        self.engine_map = page.integer(1276, 0..=30);
        self.abs_level = page.integer(1280, 0..=30);
        self.fuel_per_lap = page.real(1284, 0.01..=100.0);
        self.delta_ms = match (self.best_lap_ms, page.integer(1396, 1..=LAP_TIME_LIMIT)) {
            (Some(_), Some(_)) => page.integer(1360, -LAP_TIME_LIMIT..=LAP_TIME_LIMIT),
            _ => None,
        };
        self.valid_lap = page.boolean(1408);
        self.fuel_laps = page.real(1412, 0.0..=10_000.0);
        self.mandatory_pits = (page.integer(8, 0..=8) == Some(2))
            .then(|| page.integer(1484, 0..=50))
            .flatten();
        self.grip = page.label(
            1556,
            &[
                "Зелёный асфальт",
                "Быстрая трасса",
                "Оптимальное сцепление",
                "Скользко",
                "Сыро",
                "Мокро",
                "Залито водой",
            ],
        );
        self.rain = page.label(
            1560,
            &[
                "Без дождя",
                "Морось",
                "Слабый дождь",
                "Дождь",
                "Сильный дождь",
                "Гроза",
            ],
        );
        self.gap_ahead_ms = page.integer(1580, 1..=LAP_TIME_LIMIT);
        self.gap_behind_ms = page.integer(1584, 1..=LAP_TIME_LIMIT);
    }
}
