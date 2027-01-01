//! Read-only client for the ACC Broadcasting SDK, protocol version 4.
//! The game sends one UDP datagram per message. File access, registration
//! and protocol decoding stay off the shared memory sampling thread.
use super::race::{Board, Driver, History, intervals};
use crate::telemetry::now_ms;
use std::{
    collections::HashMap,
    io,
    net::{Ipv4Addr, UdpSocket},
    sync::{Arc, Mutex, Weak},
    thread,
    time::Duration,
};

const EXPIRE: u64 = 1500;
const MAX_CARS: usize = 256;

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (data, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(data)
    }
    fn byte(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn word(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }
    fn int(&mut self) -> Option<i32> {
        Some(i32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn string(&mut self) -> Option<&'a str> {
        let len = self.word()? as usize;
        std::str::from_utf8(self.take(len)?).ok()
    }
    fn lap(&mut self) -> Option<Lap> {
        let time_ms = time(self.int()?);
        self.take(4)?; // car and driver indices
        let mut sectors = [None; 3];
        for i in 0..self.byte()? {
            let t = time(self.int()?);
            if let Some(split) = sectors.get_mut(i as usize) {
                *split = t;
            }
        }
        let invalid = self.byte()?;
        let valid_for_best = self.byte()?;
        self.take(2)?; // out and in lap flags
        let valid = match (invalid, valid_for_best) {
            (1, _) => Some(false),
            (0, 1) => Some(true),
            _ => None,
        };
        Some(Lap {
            time_ms,
            sectors,
            valid,
        })
    }
}

fn time(ms: i32) -> Option<i32> {
    (1..=3_600_000).contains(&ms).then_some(ms)
}

struct Lap {
    time_ms: Option<i32>,
    sectors: [Option<i32>; 3],
    valid: Option<bool>,
}
struct Entry {
    number: Option<i32>,
    drivers: Vec<String>,
}
struct Update {
    row: Driver,
    index: usize,
    count: usize,
    at: u64,
}

fn entry(r: &mut Reader<'_>) -> Option<(i32, Entry)> {
    let id = r.word()? as i32;
    r.byte()?; // car model
    r.string()?; // team
    let number = Some(r.int()?).filter(|n| (0..=99999).contains(n));
    r.take(4)?; // cup, active driver, nationality
    let count = r.byte()?;
    if count > 64 {
        return None;
    }
    let mut drivers = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let first = r.string()?.trim();
        let last = r.string()?.trim();
        let short = r.string()?.trim();
        r.take(3)?; // category, nationality
        let full = format!("{first} {last}");
        let name = if full.trim().is_empty() {
            short
        } else {
            full.trim()
        };
        drivers.push(name.chars().filter(|c| !c.is_control()).take(96).collect());
    }
    Some((id, Entry { number, drivers }))
}

fn car(r: &mut Reader<'_>, at: u64) -> Option<Update> {
    let id = r.word()? as i32;
    let index = r.word()? as usize;
    let count = r.byte()? as usize;
    r.take(13)?; // gear, world coordinates, yaw
    let in_pit = match r.byte()? {
        1 => Some(false),
        2..=4 => Some(true),
        _ => None,
    };
    r.word()?; // speed
    let position = Some(r.word()? as i32).filter(|p| (1..=256).contains(p));
    r.take(4)?; // cup and track positions are not overall classification
    let progress = Some(f32::from_le_bytes(r.take(4)?.try_into().ok()?) as f64)
        .filter(|p| (0.0..=1.0).contains(p));
    let laps = Some(r.word()? as i32).filter(|l| *l <= 10_000);
    r.int()?; // personal delta, not the gap to the car in front
    let best = r.lap()?;
    let last = r.lap()?;
    r.lap()?;
    let row = Driver {
        id,
        in_pit,
        position,
        progress,
        laps,
        best_lap_ms: best.time_ms.filter(|_| best.valid != Some(false)),
        last_lap_ms: last.time_ms,
        last_sectors: last.sectors,
        last_valid: last.valid,
        ..Default::default()
    };
    Some(Update {
        row,
        index,
        count,
        at,
    })
}

#[derive(Default)]
struct Receiver {
    connection: Option<i32>,
    status: Option<&'static str>,
    last_packet: u64,
    request_at: u64,
    session: Option<(u16, u16, u8)>,
    best: Option<i32>,
    length: Option<f32>,
    entries: HashMap<i32, Entry>,
    updates: HashMap<i32, Update>,
    histories: HashMap<i32, History>,
}

impl Receiver {
    fn message(&mut self, bytes: &[u8], now: u64) -> Option<()> {
        let mut r = Reader(bytes);
        let kind = r.byte()?;
        if kind != 1 && self.connection.is_none() {
            return None;
        }
        match kind {
            1 => {
                let id = r.int()?;
                let success = r.byte()?;
                r.byte()?;
                r.string()?; // never log the server's reply or any credentials
                if success == 1 {
                    self.connection = Some(id);
                    self.request_at = 0;
                } else {
                    self.status = Some("denied");
                }
            }
            2 => {
                let key = (r.word()?, r.word()?, r.byte()?);
                r.take(13)?; // phase, session time, time left, focused car
                for _ in 0..3 {
                    r.string()?;
                }
                if r.byte()? != 0 {
                    r.take(8)?;
                }
                r.take(9)?; // time of day, temperatures, cloud, rain, wetness
                let best = r.lap()?;
                if self.session.replace(key).is_some_and(|old| old != key) {
                    self.entries.clear();
                    self.updates.clear();
                    self.histories.clear();
                    self.request_at = 0;
                }
                self.best = best.time_ms.filter(|_| best.valid != Some(false));
            }
            3 => {
                let update = car(&mut r, now)?;
                let id = update.row.id;
                if self.updates.len() >= MAX_CARS && !self.updates.contains_key(&id) {
                    return None;
                }
                // A disconnected car's slot can be reused by another driver.
                if self
                    .updates
                    .get(&id)
                    .is_some_and(|old| now.saturating_sub(old.at) > EXPIRE)
                {
                    self.entries.remove(&id);
                }
                if self
                    .entries
                    .get(&id)
                    .is_none_or(|e| e.drivers.len() != update.count)
                {
                    self.request_at = self.request_at.min(now + 1000);
                }
                if let Some(progress) = update.row.progress {
                    self.histories.entry(id).or_default().push(progress, now);
                } else {
                    self.histories.remove(&id);
                }
                self.updates.insert(id, update);
            }
            4 => {
                if Some(r.int()?) != self.connection {
                    return None;
                }
                let count = r.word()? as usize;
                if count > MAX_CARS {
                    return None;
                }
                let ids = (0..count)
                    .map(|_| r.word().map(i32::from))
                    .collect::<Option<Vec<_>>>()?;
                self.entries.retain(|id, _| ids.contains(id));
                self.updates.retain(|id, _| ids.contains(id));
                self.histories.retain(|id, _| ids.contains(id));
            }
            5 => {
                if Some(r.int()?) != self.connection {
                    return None;
                }
                r.string()?;
                r.int()?;
                self.length = Some(r.int()?)
                    .filter(|n| (50..=200_000).contains(n))
                    .map(|n| n as f32);
            }
            6 => {
                let (id, driver) = entry(&mut r)?;
                if self.entries.len() >= MAX_CARS && !self.entries.contains_key(&id) {
                    return None;
                }
                self.entries.insert(id, driver);
            }
            _ => return None,
        }
        self.last_packet = now;
        Some(())
    }

    fn board(&self, player: i32, race: bool, now: u64) -> Board {
        let mut board = Board {
            status: self.status.unwrap_or("waiting"),
            track_length_m: self.length,
            session_best_ms: self
                .best
                .filter(|_| now.saturating_sub(self.last_packet) <= EXPIRE),
            ..Default::default()
        };
        for u in self
            .updates
            .values()
            .filter(|u| now.saturating_sub(u.at) <= EXPIRE)
        {
            let mut row = u.row.clone();
            if let Some(entry) = self
                .entries
                .get(&row.id)
                .filter(|e| e.drivers.len() == u.count)
            {
                row.number = entry.number;
                row.name = entry
                    .drivers
                    .get(u.index)
                    .filter(|s| !s.is_empty())
                    .cloned();
            }
            board.updated = board.updated.max(u.at);
            board.rows.push(row);
        }
        if !board.rows.is_empty() {
            board.status = "live";
            intervals(
                &mut board.rows,
                player,
                &self.histories,
                board.updated,
                race,
            );
        }
        board
    }
}

pub(in crate::telemetry) struct Listener(Arc<Mutex<Receiver>>);

impl Listener {
    pub(in crate::telemetry) fn start() -> Self {
        let state = Arc::new(Mutex::new(Receiver::default()));
        let target = Arc::downgrade(&state);
        // Only a live ACC source starts the worker. Source changes drop the
        // last owning handle so an obsolete receiver cannot update a new feed.
        if !cfg!(test)
            && thread::Builder::new()
                .name("acc-broadcast".into())
                .spawn(move || worker(target))
                .is_err()
        {
            state.lock().unwrap().status = Some("unavailable");
        }
        Self(state)
    }
    pub(in crate::telemetry) fn board(&self, player: i32, race: bool, now: u64) -> Board {
        self.0.lock().unwrap().board(player, race, now)
    }
}

fn worker(target: Weak<Mutex<Receiver>>) {
    while target.strong_count() != 0 {
        let status = match crate::game_setup::broadcasting_config() {
            Ok((port, password)) => match listen(&target, port, &password) {
                Ok(()) => return,
                Err(e) if e.kind() == io::ErrorKind::PermissionDenied => "denied",
                Err(_) => "waiting",
            },
            Err(_) => "unavailable",
        };
        if let Some(state) = target.upgrade() {
            *state.lock().unwrap() = Receiver {
                status: Some(status),
                ..Default::default()
            };
        }
        thread::sleep(Duration::from_secs(3));
    }
}

fn command(socket: &UdpSocket, kind: u8, id: i32) -> io::Result<()> {
    let mut packet = [kind; 5];
    packet[1..].copy_from_slice(&id.to_le_bytes());
    socket.send(&packet).map(|_| ())
}

fn listen(target: &Weak<Mutex<Receiver>>, port: u16, password: &str) -> io::Result<()> {
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
    socket.connect((Ipv4Addr::LOCALHOST, port))?;
    socket.set_read_timeout(Some(Duration::from_millis(100)))?;
    let size = u16::try_from(password.len()).map_err(|_| io::ErrorKind::InvalidInput)?;
    let mut registration = vec![1, 4, 7, 0];
    registration.extend_from_slice(b"Ovelair");
    registration.extend_from_slice(&size.to_le_bytes());
    registration.extend_from_slice(password.as_bytes());
    registration.extend_from_slice(&100i32.to_le_bytes());
    registration.extend_from_slice(&[0, 0]); // Do not request command privileges.
    socket.send(&registration)?;
    if let Some(state) = target.upgrade() {
        *state.lock().unwrap() = Receiver {
            last_packet: now_ms(),
            ..Default::default()
        };
    }
    let mut buffer = [0; 8192];
    let mut connection = None;
    loop {
        let message = match socket.recv(&mut buffer) {
            Ok(n) => Some(&buffer[..n]),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                None
            }
            Err(e) => return Err(e),
        };
        let Some(state) = target.upgrade() else {
            if let Some(id) = connection {
                command(&socket, 9, id)?;
            }
            return Ok(());
        };
        let now = now_ms();
        let mut source = state.lock().unwrap();
        if let Some(bytes) = message {
            source.message(bytes, now);
        }
        if source.status == Some("denied") {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        if now.saturating_sub(source.last_packet) > 3000 {
            return Err(io::ErrorKind::TimedOut.into());
        }
        connection = source.connection;
        if let Some(id) = connection
            && now >= source.request_at
        {
            source.request_at = now + 15_000;
            drop(source);
            command(&socket, 10, id)?;
            command(&socket, 11, id)?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn string(out: &mut Vec<u8>, name: &str) {
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(name.as_bytes());
    }
    fn lap(out: &mut Vec<u8>, ms: i32) {
        out.extend_from_slice(&ms.to_le_bytes());
        out.extend_from_slice(&[42, 0, 1, 0, 3]);
        for split in [25_000_i32, 27_000, 28_000] {
            out.extend_from_slice(&split.to_le_bytes());
        }
        out.extend_from_slice(&[0, 1, 0, 0]);
    }
    fn car_update() -> Vec<u8> {
        let mut out = vec![3, 42, 0, 1, 0, 2];
        out.extend_from_slice(&[0; 13]);
        // Official position 3, class position 1, track position 7.
        out.extend_from_slice(&[1, 120, 0, 3, 0, 1, 0, 7, 0]);
        out.extend_from_slice(&0.85f32.to_le_bytes());
        out.extend_from_slice(&[17, 0, 0, 0, 0, 0]);
        lap(&mut out, i32::MAX);
        lap(&mut out, 80_000);
        lap(&mut out, 50_000);
        out
    }
    fn roster() -> Vec<u8> {
        let mut out = vec![6, 42, 0, 9];
        string(&mut out, "Team");
        out.extend_from_slice(&[14, 0, 0, 0, 0, 0, 0, 0, 2]);
        for name in ["D.", "Алексей"] {
            string(&mut out, name);
            string(&mut out, "Hart");
            string(&mut out, "HAR");
            out.extend_from_slice(&[0; 3]);
        }
        out
    }
    fn realtime(session: u8) -> Vec<u8> {
        let mut out = vec![2, 1, 0, session, 0, 2];
        out.extend_from_slice(&[0; 13]);
        for value in ["set", "camera", "hud"] {
            string(&mut out, value);
        }
        out.extend_from_slice(&[0; 10]);
        lap(&mut out, 77_800);
        out
    }

    #[test]
    fn v4_keeps_classification_separate_from_track_order_and_expires_each_car() {
        let mut source = Receiver::default();
        assert_eq!(source.message(&car_update(), 10), None);
        source.message(&[1, 17, 0, 0, 0, 1, 0, 0, 0], 20).unwrap();
        source.message(&realtime(1), 30).unwrap();
        source.message(&[4, 17, 0, 0, 0, 1, 0, 42, 0], 30).unwrap();
        source.message(&roster(), 40).unwrap();
        source.message(&car_update(), 50).unwrap();
        let mut track = vec![5, 17, 0, 0, 0];
        string(&mut track, "Spa");
        track.extend_from_slice(&[5, 0, 0, 0]);
        track.extend_from_slice(&7004i32.to_le_bytes());
        source.message(&track, 50).unwrap();
        let board = source.board(42, true, 100);
        assert_eq!(board.status, "live");
        assert_eq!(board.track_length_m, Some(7004.0));
        assert_eq!(board.session_best_ms, Some(77_800));
        let row = &board.rows[0];
        assert_eq!(row.name.as_deref(), Some("Алексей Hart"));
        assert_eq!(row.number, Some(14));
        assert_eq!(row.position, Some(3));
        assert_eq!(row.laps, Some(17));
        assert_eq!(row.best_lap_ms, None);
        assert_eq!(row.last_lap_ms, Some(80_000));
        assert_eq!(row.last_sectors, [25_000, 27_000, 28_000].map(Some));
        assert!(source.board(42, true, 1600).rows.is_empty());
        source.message(&car_update(), 1610).unwrap();
        assert_eq!(source.board(42, true, 1610).rows[0].name, None);
        source.message(&realtime(2), 1620).unwrap();
        assert!(source.board(42, true, 1620).rows.is_empty());
        assert!(source.entries.is_empty() && source.histories.is_empty());
    }

    #[test]
    fn malformed_packets_cannot_publish_partial_rows() {
        let mut source = Receiver {
            connection: Some(7),
            ..Default::default()
        };
        for packet in [car_update(), roster(), realtime(0)] {
            for n in 0..packet.len() {
                assert!(source.message(&packet[..n], 50).is_none());
            }
        }
        assert!(source.updates.is_empty() && source.entries.is_empty());
        assert_eq!(source.best, None);
        source.message(&[1, 1, 0, 0, 0, 0, 0, 0, 0], 100).unwrap();
        assert_eq!(source.status, Some("denied"));
    }

    #[test]
    fn loopback_registers_read_only_requests_metadata_and_unregisters() {
        let server = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        server
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let port = server.local_addr().unwrap().port();
        let state = Arc::new(Mutex::new(Receiver::default()));
        let target = Arc::downgrade(&state);
        let client = thread::spawn(move || listen(&target, port, ""));
        let mut buf = [0; 512];
        let (n, from) = server.recv_from(&mut buf).unwrap();
        let mut r = Reader(&buf[..n]);
        assert_eq!(r.take(2), Some([1, 4].as_slice()));
        assert_eq!(r.string(), Some("Ovelair"));
        assert_eq!(r.string(), Some(""));
        assert_eq!(r.int(), Some(100));
        assert_eq!(r.string(), Some(""));
        server.send_to(&[1, 77, 0, 0, 0, 1, 0, 0, 0], from).unwrap();
        for kind in [10, 11] {
            let (n, _) = server.recv_from(&mut buf).unwrap();
            assert_eq!(&buf[..n], &[kind, 77, 0, 0, 0]);
        }
        server.send_to(&roster(), from).unwrap();
        server.send_to(&car_update(), from).unwrap();
        for _ in 0..200 {
            if state.lock().unwrap().updates.len() == 1 {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            state.lock().unwrap().board(42, true, now_ms()).rows.len(),
            1
        );
        drop(state);
        let (n, _) = server.recv_from(&mut buf).unwrap();
        assert_eq!(&buf[..n], &[9, 77, 0, 0, 0]);
        client.join().unwrap().unwrap();
    }
}
