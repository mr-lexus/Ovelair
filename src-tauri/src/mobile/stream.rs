//! Only the newest sample matters. Never hold the publisher's mutex during
//! serialization, profile handling, or socket I/O.
use super::protocol::Wire;
use crate::{
    platform::Simulator,
    runtime::Samples,
    signals::Phase,
    telemetry::{RaceSubscription, Snapshot},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::io::{self, Read, Write};

#[derive(Default)]
pub struct Stream {
    instruments: bool,
    controls: bool,
    slow: bool,
    radar: bool,
    map: bool,
    epoch: Option<u64>,
    path_id: Option<u64>,
    next_slow: u64,
    next_positions: u64,
    race: RaceSubscription,
    next_race: u64,
    clear_race: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Telemetry {
    r#type: &'static str,
    simulator: Option<Simulator>,
    phase: Phase,
    car_model: String,
    source_epoch: u64,
    sample_ms: Option<u64>,
    tc_active: Option<bool>,
    abs_active: Option<bool>,
    last_rise_ms: Option<u64>,
    track_path_id: Option<u64>,
    sample: Option<Value>,
}

impl Stream {
    pub fn from_profile(profile: &Value) -> Self {
        let mut result = Self::default();
        let layout = &profile["layouts"][profile["activeLayoutId"].as_str().unwrap_or("")];
        if let Some(extras) = layout["extras"].as_array() {
            for w in extras.iter().filter(|w| w["enabled"] != false) {
                if let Some(cells) = w["dashboard"]["cells"].as_array() {
                    for cell in cells.iter().filter(|cell| cell["enabled"] != false) {
                        result.include(&cell["key"]);
                    }
                } else {
                    result.include(&w["key"]);
                }
            }
        }
        // Android retains omitted sample fields across profile/preview changes.
        // Drop the previous layout's names and history on the first new frame.
        result.clear_race = !result.race.enabled;
        result
    }

    fn include(&mut self, key: &Value) {
        let key = key.as_str().unwrap_or("");
        self.race.include(key);
        match key {
            "speed" | "rpm" | "gear" | "shift-lights" | "speed-dial" | "tach-dial" => {
                self.instruments = true
            }
            "pedals" | "inputs" | "steering" | "control-pad" | "understeer" | "steering-force" => {
                self.controls = true
            }
            "radar" | "side-lights" => self.radar = true,
            "grid-check" => { self.controls = true; self.instruments = true; }
            "map" => self.map = true,
            name if name.starts_with("dash-") => {
                self.instruments = true;
                self.controls = true;
                self.slow = true;
            }
            _ => self.slow = true,
        }
    }

    fn frame(&mut self, simulator: Option<Simulator>, s: Snapshot, now: u64) -> Telemetry {
        let slow = self.slow && now >= self.next_slow;
        let positions = now >= self.next_positions;
        let race = self.race.enabled && s.sample.is_some() && now >= self.next_race;
        if s.sample.is_none() {
            self.next_race = 0;
        }
        if race {
            self.next_race = now + 250;
        }
        if slow {
            self.next_slow = now + 100;
        }
        if positions {
            self.next_positions = now + 50;
        }
        let sample = s.sample.map(|m| {
            let mut delta = m.mobile_sample(
                self.instruments,
                self.controls,
                slow,
                self.radar && positions,
                self.map && positions,
                race.then_some(&self.race),
            );
            if std::mem::take(&mut self.clear_race) {
                delta["race"] = Value::Null;
            }
            delta
        });
        Telemetry {
            r#type: "telemetry",
            simulator,
            phase: s.phase,
            car_model: s.car_model,
            source_epoch: s.source_epoch,
            sample_ms: s.sample_ms,
            tc_active: s.tc_active,
            abs_active: s.abs_active,
            last_rise_ms: s.last_rise_ms,
            track_path_id: if self.map { s.track_path_id } else { None },
            sample,
        }
    }

    pub fn reading<S: Read + Write>(
        &mut self,
        samples: &Samples,
        wire: &mut Wire<S>,
        now: u64,
    ) -> io::Result<(Phase, Option<u64>)> {
        let ((game, _), snapshot) = samples.lock().unwrap().clone();
        if self.epoch != Some(snapshot.source_epoch) {
            self.epoch = Some(snapshot.source_epoch);
            self.next_slow = 0;
            self.next_positions = 0;
            self.next_race = 0;
            self.path_id = None;
        }
        let packet = self.frame(game.simulator, snapshot, now);
        wire.send(&packet)?;
        Ok((packet.phase, packet.track_path_id))
    }

    pub fn send<S: Read + Write>(
        &mut self,
        samples: &Samples,
        wire: &mut Wire<S>,
        now: u64,
    ) -> io::Result<Phase> {
        let (phase, path_id) = self.reading(samples, wire, now)?;
        if self.path_id != path_id {
            self.path_id = path_id;
            if let Some(id) = path_id {
                let path = samples.lock().unwrap().1.track_path.clone();
                if path.as_ref().is_some_and(|p| p.id == id) {
                    wire.bulk(&json!({"type":"trackPath","path":path}), |wire| {
                        self.reading(samples, wire, crate::telemetry::now_ms())
                            .map(|_| ())
                    })?;
                } else {
                    self.path_id = None;
                }
            }
        }
        Ok(phase)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn only_panels_with_a_classification_get_driver_names_at_four_hz() {
        let mut feed = crate::telemetry::Feed::default();
        feed.mobile_test_sample(10);
        let snapshot = feed.mobile_test_sample(260);
        let profile = |key: &str| {
            json!({
                "activeLayoutId":"x","layouts":{"x":{"extras":[
                    {"key":"leaderboard","enabled":false},
                    {"key":"dash-custom","dashboard":{"cells":[{"key":"speed"},{"key":key}]}}
                ]}}
            })
        };
        for key in [
            "leaderboard",
            "relative",
            "battle",
            "lap-history",
            "weather-pro",
            "rpm",
        ] {
            let mut stream = Stream::from_profile(&profile(key));
            for now in [0, 20, 110, 220, 250] {
                let sample = stream.frame(None, snapshot.clone(), now).sample.unwrap();
                assert!(sample.get("speedKmh").is_some());
                let sent = now % 250 == 0 && key != "rpm";
                assert_eq!(sample["race"].is_object(), sent);
                if key == "rpm" && now == 0 {
                    assert_eq!(sample.get("race"), Some(&Value::Null));
                } else if !sent {
                    assert!(sample.get("race").is_none());
                }
                let packet = &sample["race"];
                assert_eq!(
                    packet["standings"].is_array(),
                    sent && matches!(key, "leaderboard" | "relative" | "battle")
                );
                assert_eq!(packet["weather"].is_array(), sent && key == "weather-pro");
                assert_eq!(packet["history"].is_array(), sent && key == "lap-history");
            }
        }
    }

    #[test]
    fn independent_analytics_subscriptions_never_require_another_widget() {
        let catalog:Value=serde_json::from_str(include_str!("../../../src/widgets/catalog-data.json")).unwrap();
        let mut feed=crate::telemetry::Feed::default();
        feed.mobile_test_sample(10);
        let snapshot=feed.mobile_test_sample(260);
        let mut count=0;
        for entry in catalog.as_array().unwrap().iter().filter(|w| w["analysis"]==true) {
            let key=&entry["key"];
            let mut stream=Stream::from_profile(&json!({"activeLayoutId":"x","layouts":{"x":{"extras":[{"key":key}]}}}));
            let sample=stream.frame(None,snapshot.clone(),0).sample.unwrap();
            assert!(sample["race"].is_object(),"{key}");
            assert!(stream.frame(None,snapshot.clone(),20).sample.unwrap().get("race").is_none());
            if key=="fuel-margin" {
                assert!(sample.get("fuelLiters").is_some());
                assert!(sample["race"].get("fuelToFinish").is_some());
                assert!(sample["race"].get("standings").is_none());
                assert!(sample["race"].get("analysis").is_none());
            }
            if key=="assist-trace" {
                assert!(sample["race"]["analysis"].get("assist").is_some());
                assert!(sample["race"]["analysis"].get("rivals").is_none());
            }
            count+=1;
        }
        assert_eq!(count,48);
    }

    #[test]
    fn recovering_a_live_sample_publishes_the_current_race_immediately() {
        let mut feed = crate::telemetry::Feed::default();
        feed.mobile_test_sample(10);
        let snapshot = feed.mobile_test_sample(260);
        let mut stream = Stream::from_profile(&json!({
            "activeLayoutId":"x","layouts":{"x":{"extras":[{"key":"leaderboard"}]}}
        }));
        assert!(
            stream.frame(None, snapshot.clone(), 20).sample.unwrap()["race"]["standings"]
                .is_array()
        );
        assert!(stream.frame(None, Snapshot::default(), 40).sample.is_none());
        assert!(stream.frame(None, snapshot, 60).sample.unwrap()["race"]["standings"].is_array());
    }

    #[test]
    fn mobile_subscription_respects_disabled_widgets_and_dashboard_cells() {
        let selected = Stream::from_profile(&json!({
            "activeLayoutId":"x", "layouts":{"x":{"extras":[
                {"key":"radar","enabled":false},
                {"key":"dash-custom","dashboard":{"cells":[{"key":"map"},{"key":"speed"}]}}
            ]}}
        }));
        assert!(selected.map && selected.instruments);
        assert!(!selected.radar && !selected.controls && !selected.slow);
    }

    #[test]
    fn independent_rates_and_nulls_are_preserved_on_wire() {
        let samples = Samples::default();
        let mut s = samples.lock().unwrap();
        s.1.sample = Some(Default::default());
        s.1.phase = Phase::Live;
        s.1.tc_active = Some(false);
        drop(s);
        let mut stream = Stream {
            instruments: true,
            radar: true,
            slow: true,
            ..Default::default()
        };
        for time in [0, 17, 50, 100] {
            let mut socket = Cursor::new(Vec::new());
            stream
                .send(&samples, &mut Wire::new(&mut socket), time)
                .unwrap();
            let packet: Value = rmp_serde::from_slice(&socket.get_ref()[4..]).unwrap();
            assert_eq!(packet["type"], "telemetry");
            assert_eq!(packet["phase"], "live");
            assert_eq!(packet["tcActive"], false);
            assert!(packet["absActive"].is_null());
            assert!(packet["sample"].get("speedKmh").is_some());
            assert_eq!(packet["sample"].get("radar").is_some(), time % 50 == 0);
            assert_eq!(
                packet["sample"].get("fuelLiters").is_some(),
                time % 100 == 0
            );
            assert!(packet["sample"].get("cars").is_none());
        }
    }
}
