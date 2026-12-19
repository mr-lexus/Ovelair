//! Short in-memory recording. Only an explicit export writes to disk.
use super::{GameSource, Simulator, acc_data::steering::Trace};
use serde::Serialize;
use std::{
    collections::VecDeque,
    fs,
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

pub type Recording = Arc<Mutex<SteeringLog>>;

#[derive(Clone, Default, Serialize)]
pub struct SteeringLog {
    simulator: Option<Simulator>,
    car: String,
    track: (String, String),
    samples: VecDeque<Trace>,
}

impl GameSource {
    pub fn record_steering(&mut self, buffer: &Recording) {
        let Some(mut sample) = self.feed.turn.trace.take() else {
            return;
        };
        sample.epoch = self.feed.epoch;
        let mut log = buffer.lock().unwrap();
        if log.simulator != Some(self.simulator)
            || log.car != self.feed.car
            || log.track != self.feed.track
        {
            log.samples.clear();
            log.simulator = Some(self.simulator);
            log.car.clone_from(&self.feed.car);
            log.track.clone_from(&self.feed.track);
        }
        while log
            .samples
            .front()
            .is_some_and(|s| sample.ms.saturating_sub(s.ms) >= 120_000)
        {
            log.samples.pop_front();
        }
        log.samples.push_back(sample);
    }
}

impl SteeringLog {
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    pub fn save(&self, dir: &Path) -> io::Result<PathBuf> {
        fs::create_dir_all(dir)?;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_millis();
        let file = dir.join(format!("steering-{stamp}.json"));
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        let mut writer = BufWriter::new(&mut tmp);
        serde_json::to_writer(&mut writer, self)?;
        writer.flush()?;
        drop(writer);
        tmp.persist_noclobber(&file)?;
        Ok(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::{Layout, PHYSICS_END, Phase};

    #[test]
    fn exports_last_two_minutes_once_per_full_sample_and_survives_pause() {
        let mut source = GameSource::new(Simulator::Competizione);
        let buffer = Recording::default();
        let mut physics = [0; PHYSICS_END];
        physics[16] = 4;
        physics[308..312].copy_from_slice(&(-0.45f32).to_le_bytes());
        physics[668..672].copy_from_slice(&0.07f32.to_le_bytes());
        for (i, ms) in [0, 10, 1000, 120_010].into_iter().enumerate() {
            let id = (i + 1) as u32;
            source.feed.graphics(id, Phase::Live, ms);
            physics[0..4].copy_from_slice(&id.to_le_bytes());
            source
                .feed
                .read_physics(&physics, Layout::AccExtended, true, ms);
            source.record_steering(&buffer);
            source.record_steering(&buffer);
        }
        let epoch = source.feed.epoch;
        source.feed.graphics(5, Phase::Paused, 120_020);
        source.record_steering(&buffer);
        let dir = tempfile::tempdir().unwrap();
        let path = buffer.lock().unwrap().save(dir.path()).unwrap();
        let json: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        assert_eq!(json["simulator"], "competizione");
        let rows = json["samples"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["ms"], 1000);
        assert_eq!(rows[1]["ms"], 120_010);
        assert_eq!(rows[1]["finalFF"], -0.45);
        assert_eq!(rows[1]["tyres"]["slipAngle"][3], 0.07);
        assert!(rows[1]["excessSteeringPct"].is_null());
        assert_eq!(rows[1]["epoch"], epoch);
    }
}
