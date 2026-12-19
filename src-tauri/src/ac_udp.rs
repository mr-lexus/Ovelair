//! Kunos Remote Telemetry v1. The shared memory TC/ABS fields in AC are slip
//! thresholds. Only RTCarInfo reports actual interventions.
use super::{PageView, Slip, Tyres};
use std::io;
use std::net::{Ipv4Addr, UdpSocket};

fn command(socket: &UdpSocket, operation: u8) -> io::Result<usize> {
    socket.send(&[1, 0, 0, 0, 1, 0, 0, 0, operation, 0, 0, 0])
}

fn handshake(bytes: &[u8]) -> bool {
    // Character width differs between the original spec and the Windows build.
    let at = match bytes.len() {
        208 => 100,
        408 => 200,
        808 => 400,
        _ => return false,
    };
    let p = PageView(bytes);
    p.int(at) == Some(4242) && p.int(at + 4) == Some(1)
}

fn car_info(bytes: &[u8]) -> Option<([bool; 2], Slip)> {
    let p = PageView(bytes);
    if bytes.len() != 328
        || bytes[0] != b'a'
        || p.int(4) != Some(328)
        || bytes[21] > 1
        || bytes[22] > 1
    {
        return None;
    }
    let slip = Slip {
        ratios: p.values(132, -10.0..=10.0),
        tyres: Tyres {
            source: "ac-udp",
            age_ms: None,
            slip_angle: p.values(100, -180.0..=180.0),
            nd_slip: p.values(164, 0.0..=1e4),
            load: p.values(180, 0.0..=1e6),
            mz: p.values(212, -1e6..=1e6),
        },
    };
    Some(([bytes[22] == 1, bytes[21] == 1], slip))
}

#[derive(Default)]
pub(super) struct Remote {
    socket: Option<UdpSocket>,
    subscribed: bool,
    retry: u64,
    pub(super) updated: Option<u64>,
    pending: Option<[bool; 2]>,
    pub(super) slip: Option<Slip>,
}

impl Remote {
    pub(super) fn poll(&mut self, now: u64) {
        if self.updated.is_some_and(|t| now.saturating_sub(t) > 150) {
            self.updated = None;
            self.pending = None;
            self.slip = None;
        }
        if self.socket.is_none() && now < self.retry {
            return;
        }
        if self.receive(now).is_err() {
            *self = Self::default();
            self.retry = now + 1500;
        }
    }

    fn receive(&mut self, now: u64) -> io::Result<()> {
        if self.socket.is_none() {
            let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
            socket.connect((Ipv4Addr::LOCALHOST, 9996))?;
            socket.set_nonblocking(true)?;
            self.socket = Some(socket);
        }
        let Some(socket) = &self.socket else {
            return Ok(());
        };
        if now >= self.retry {
            command(socket, 0)?;
            self.retry = now + 1500;
        }
        let mut bytes = [0; 1024];
        for _ in 0..16 {
            let len = match socket.recv(&mut bytes) {
                Ok(len) => len,
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => break,
                Err(err) => return Err(err),
            };
            let packet = &bytes[..len];
            if handshake(packet) {
                command(socket, 1)?;
                self.subscribed = true;
            } else if self.subscribed
                && let Some((active, slip)) = car_info(packet)
            {
                self.updated = Some(now);
                self.retry = now + 1500;
                self.slip = Some(slip);
                // Keep short pulses between two distinct physics packets.
                for (held, on) in self
                    .pending
                    .get_or_insert([false; 2])
                    .iter_mut()
                    .zip(active)
                {
                    *held |= on;
                }
            }
        }
        Ok(())
    }

    pub(super) fn take_lights(&mut self) -> Option<[Option<bool>; 2]> {
        // Between datagrams do not re-trigger the hold timer or invent a falling edge.
        // On timeout explicitly withdraw both signals.
        if self.updated.is_none() {
            return Some([None; 2]);
        }
        self.pending.take().map(|lights| lights.map(Some))
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        if self.subscribed
            && let Some(socket) = &self.socket
        {
            // Best effort, the game may already have exited.
            let _ = command(socket, 3);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ac_combines_four_udp_angles_with_shared_force_and_rejects_stale_angles() {
        use super::super::{Metrics, State, Turn};
        let mut ac = State::default();
        let mut turn = Turn::default();
        let mut data = Metrics {
            in_pit_lane: Some(false),
            ..Default::default()
        };
        let mut raw = [0; crate::platform::AC_PHYSICS_END];
        raw[16] = 4;
        raw[24..28].copy_from_slice(&0.3f32.to_le_bytes());
        raw[28..32].copy_from_slice(&90f32.to_le_bytes());
        let mut packet = [0; 328];
        packet[0] = b'a';
        packet[4..8].copy_from_slice(&328i32.to_le_bytes());
        for i in 0..100u64 {
            let heading = i.min(50) as f32 * -0.005;
            raw[32..36].copy_from_slice(&(heading.sin() * 25.).to_le_bytes());
            raw[40..44].copy_from_slice(&(heading.cos() * 25.).to_le_bytes());
            let (force, front) = if i < 50 { (0.8f32, 3f32) } else { (0.2, 8.) };
            raw[308..312].copy_from_slice(&force.to_le_bytes());
            for (j, angle) in [front, front, 2.5, 2.5].into_iter().enumerate() {
                let at = 100 + j * 4;
                packet[at..at + 4].copy_from_slice(&angle.to_le_bytes());
                packet[at + 80..at + 84].copy_from_slice(&3000f32.to_le_bytes());
            }
            ac.remote.updated = Some(i * 10);
            ac.remote.slip = Some(car_info(&packet).unwrap().1);
            ac.physics(&mut data, &PageView(&raw), &mut turn, i * 10);
        }
        assert_eq!(data.excess_steering_pct, Some(75.));
        ac.physics(&mut data, &PageView(&raw), &mut turn, 1070);
        assert_eq!(data.excess_steering_pct, None);
        assert!(
            data.slip_ratio.is_some(),
            "unrelated wheel readings retain their own timeout"
        );
    }

    #[test]
    fn loopback_stream_preserves_pulses_expires_and_resubscribes() {
        let server = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        server
            .set_read_timeout(Some(std::time::Duration::from_secs(1)))
            .unwrap();
        let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        server.connect(socket.local_addr().unwrap()).unwrap();
        socket.connect(server.local_addr().unwrap()).unwrap();
        socket.set_nonblocking(true).unwrap();
        let mut remote = Remote::default();
        remote.socket = Some(socket);
        let check_command = |op| {
            let mut buf = [0; 12];
            assert_eq!(server.recv(&mut buf).unwrap(), 12);
            assert_eq!(buf, [1, 0, 0, 0, 1, 0, 0, 0, op, 0, 0, 0]);
        };
        let mut ack = [0; 408];
        ack[200..204].copy_from_slice(&4242i32.to_le_bytes());
        ack[204] = 1;
        let mut packet = [0; 328];
        packet[0] = b'a';
        packet[4..8].copy_from_slice(&328i32.to_le_bytes());
        let deliver = |remote: &mut Remote, packet: &[u8], now| {
            server.send(packet).unwrap();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
            while remote
                .socket
                .as_ref()
                .unwrap()
                .peek(&mut [0; 1024])
                .is_err()
            {
                assert!(std::time::Instant::now() < deadline);
                std::thread::yield_now();
            }
            remote.poll(now);
        };
        for start in [0, 2000] {
            remote.poll(start);
            check_command(0);
            deliver(&mut remote, &ack, start + 5);
            check_command(1);
            packet[21] = 1;
            deliver(&mut remote, &packet, start + 8);
            packet[21] = 0;
            deliver(&mut remote, &packet, start + 10);
            assert_eq!(remote.take_lights(), Some([Some(false), Some(true)]));
            assert_eq!(remote.take_lights(), None);
            packet[22] = 1;
            deliver(&mut remote, &packet, start + 12);
            assert_eq!(remote.take_lights(), Some([Some(true), Some(false)]));
            packet[22] = 0;
            remote.poll(start + 140);
            assert_eq!(remote.take_lights(), None);
            remote.poll(start + 200);
            assert_eq!(remote.take_lights(), Some([None, None]));
            assert!(remote.slip.is_none());
        }
        drop(remote);
        check_command(3);
    }

    #[test]
    fn only_interventions_light_up_and_only_from_well_formed_packets() {
        let mut ack = [0; 408];
        ack[200..204].copy_from_slice(&4242i32.to_le_bytes());
        ack[204] = 1;
        assert!(handshake(&ack));
        assert!(!handshake(&ack[..407]));
        let mut packet = [0; 328];
        packet[0] = b'a';
        packet[4..8].copy_from_slice(&328i32.to_le_bytes());
        packet[20] = 1;
        packet[23] = 1;
        assert_eq!(car_info(&packet).unwrap().0, [false, false]);
        packet[22] = 1;
        packet[100..104].copy_from_slice(&0.125f32.to_le_bytes());
        packet[112..116].copy_from_slice(&(-0.02f32).to_le_bytes());
        packet[132..136].copy_from_slice(&(-0.25f32).to_le_bytes());
        packet[164..168].copy_from_slice(&1.2f32.to_le_bytes());
        packet[184..188].copy_from_slice(&3700f32.to_le_bytes());
        packet[212..216].copy_from_slice(&(-32f32).to_le_bytes());
        let (lights, slip) = car_info(&packet).unwrap();
        assert_eq!(lights, [true, false]);
        assert_eq!(
            slip.tyres.slip_angle.unwrap(),
            [Some(0.125), Some(0.), Some(0.), Some(-0.02)]
        );
        assert_eq!(slip.tyres.nd_slip.unwrap()[0], Some(1.2));
        assert_eq!(slip.tyres.load.unwrap()[1], Some(3700.));
        assert_eq!(slip.tyres.mz.unwrap()[0], Some(-32.));
        assert_eq!(slip.ratios.unwrap()[0], Some(-0.25));
        assert!(car_info(&packet[..327]).is_none());
        packet[21] = 2;
        assert!(car_info(&packet).is_none());
    }
}
