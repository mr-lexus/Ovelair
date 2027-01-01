use hud_core::{Data, Probe};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::Cursor;

pub fn unpack(bytes: &[u8]) -> Result<Value, String> {
    let mut decoder = rmp_serde::Deserializer::new(Cursor::new(bytes));
    decoder.set_max_depth(32);
    let value = Value::deserialize(&mut decoder).map_err(|e| e.to_string())?;
    if decoder.position() != bytes.len() as u64 || !value["type"].is_string() {
        return Err("Invalid frame".into());
    }
    Ok(value)
}

/// A null is a value, a missing key retains its previous reading until the
/// slower sampling group publishes again.
#[derive(Default)]
pub struct Stream {
    pub data: Data,
    source: Option<u64>,
    last_time: Option<u64>,
    path_id: Option<u64>,
}

impl Stream {
    pub fn update(&mut self, mut packet: Value) {
        if packet["type"] == "trackPath" {
            if packet["path"]["id"].as_u64() == self.path_id {
                self.data.track_path = packet["path"].take();
            }
            return;
        }
        let epoch = packet["sourceEpoch"].as_u64();
        let time = packet["sampleMs"].as_u64();
        if self.source != epoch || time.zip(self.last_time).is_some_and(|(t, last)| t < last) {
            *self = Self::default();
            self.source = epoch;
        }
        let path = packet["trackPathId"].as_u64();
        if path != self.path_id {
            self.data.track_path = Value::Null;
            self.path_id = path;
        }
        if packet["trackPath"].is_object() {
            self.data.track_path = packet["trackPath"].take();
        }
        self.data.tc_active = packet["tcActive"].as_bool();
        self.data.abs_active = packet["absActive"].as_bool();
        let sample = packet["sample"].take();
        match (self.data.sample.as_object_mut(), sample) {
            (Some(current), Value::Object(delta)) if packet["phase"] != "demo" => {
                current.extend(delta)
            }
            (_, v) => self.data.sample = v,
        }
        if let Some(t) = time.filter(|t| {
            self.last_time
                .is_none_or(|last| t.saturating_sub(last) >= 40)
        }) {
            let history = &mut self.data.history;
            while history
                .front()
                .is_some_and(|p| t.saturating_sub(p.time as u64) > 12000)
            {
                history.pop_front();
            }
            let v = &self.data.sample;
            history.push_back(Probe {
                time: t as i64,
                throttle: v["throttle"].as_f64(),
                brake: v["brake"].as_f64(),
                clutch: v["clutch"].as_f64(),
                tc: self.data.tc_active == Some(true),
                abs: self.data.abs_active == Some(true),
            });
            self.last_time = Some(t);
        }
        if !matches!(packet["phase"].as_str(), Some("demo" | "live")) {
            self.data.sample = Value::Null;
            self.data.history.clear();
            self.last_time = None;
            self.data.tc_active = None;
            self.data.abs_active = None;
        }
    }
}

/// Keep at most one delta ahead of the merged state. No history or track
/// geometry is cloned. Every delta is applied even if the UI skips a frame.
#[derive(Default)]
pub struct LiveStream {
    merged: Stream,
    pending: Option<Value>,
    sequence: i64,
    last_live_ms: Option<u64>,
}

impl LiveStream {
    fn advance(&mut self) {
        if let Some(packet) = self.pending.take() {
            self.merged.update(packet);
        }
    }

    pub fn receive(&mut self, packet: Value) -> Value {
        self.advance();
        if packet["type"] == "trackPath" {
            self.merged.update(packet);
            return Value::Null;
        }
        self.sequence += 1;
        let notice =
            json!({"type":"telemetry","phase":packet["phase"],"simulator":packet["simulator"]});
        let now = packet["sampleMs"]
            .as_u64()
            .filter(|_| packet["phase"] == "live");
        let adjacent = now.zip(self.last_live_ms).is_some_and(|(t, prev)| {
            t >= prev && t - prev <= 25 && self.merged.source == packet["sourceEpoch"].as_u64()
        });
        self.last_live_ms = now;
        if adjacent {
            self.pending = Some(packet);
        } else {
            self.merged.update(packet);
        }
        notice
    }

    pub fn sample(&mut self, sequence: i64) -> &Data {
        // A zero request (preview/forced refresh) always selects the latest.
        if sequence <= 0 || sequence >= self.sequence {
            self.advance();
        }
        &self.merged.data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_sample_lookahead_preserves_deltas_and_never_replays_stale_sources() {
        let mut live = LiveStream::default();
        let frame = |ms, source, sample| {
            json!({"type":"telemetry", "phase":"live",
            "sampleMs":ms, "sourceEpoch":source, "sample":sample})
        };
        live.receive(frame(0, 1, json!({"rpm":4000})));
        live.receive(frame(17, 1, json!({"rpm":4200,"fuelLiters":41})));
        live.receive(frame(33, 1, json!({"rpm":4400})));
        assert_eq!(live.sample(2).sample["rpm"], 4200);
        assert_eq!(live.sample(3).sample["rpm"], 4400);
        assert_eq!(live.sample(3).sample["fuelLiters"], 41);
        live.receive(frame(50, 1, json!({"rpm":4700})));
        live.receive(frame(66, 2, json!({"rpm":1700})));
        assert_eq!(live.sample(4).sample["rpm"], 1700);
        assert!(live.sample(4).sample["fuelLiters"].is_null());
        live.receive(frame(200, 2, json!({"rpm":5100})));
        assert_eq!(live.sample(5).sample["rpm"], 5100);
        live.receive(json!({"type":"telemetry","phase":"paused"}));
        assert!(live.sample(6).sample.is_null());
    }
    #[test]
    fn slow_fields_nulls_phases_and_new_source() {
        let mut s = Stream::default();
        for (t, sample) in [
            (0, json!({"gear":2,"fuelLiters":12})),
            (40, json!({"gear":3})),
        ] {
            let p = json!({"type":"telemetry","sourceEpoch":1,"sampleMs":t,"sample":sample,
                "phase":"live","tcActive":true,"absActive":false,"trackPathId":5});
            s.update(unpack(&rmp_serde::to_vec_named(&p).unwrap()).unwrap());
        }
        assert_eq!(s.data.sample["fuelLiters"], 12);
        assert_eq!(s.data.sample["gear"], 3);
        assert_eq!(s.data.history.len(), 2);
        s.update(json!({"type":"trackPath","path":{"id":5,"points":[]}}));
        assert_eq!(s.data.track_path["id"], 5);
        s.update(
            json!({"sourceEpoch":1,"sampleMs":80,"phase":"live","sample":{"fuelLiters":null}}),
        );
        assert!(s.data.sample["fuelLiters"].is_null());
        assert_eq!(s.data.sample["gear"], 3);
        assert!(s.data.track_path.is_null());
        s.update(json!({"sourceEpoch":2,"sampleMs":1,"phase":"live","sample":{}}));
        assert!(s.data.sample.get("gear").is_none());
        assert_eq!(s.data.history.len(), 1);
        s.update(json!({"phase":"paused","sample":{"gear":2},"tcActive":true}));
        assert!(s.data.sample.is_null() && s.data.tc_active.is_none() && s.data.history.is_empty());
        assert!(unpack(&[0x80, 0x80]).is_err());
    }
}
