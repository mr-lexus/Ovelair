//! One length-prefixed MessagePack map per message on either transport.
use super::{Device, Grant, Transport};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    io::{self, ErrorKind, Read, Write},
    thread,
    time::{Duration, Instant},
};

const LIMIT: usize = 1024 * 1024;
const HEADER: usize = 4;
pub const VERSION: u32 = 1;

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Client {
    Hello {
        version: u32,
        #[serde(default)]
        analytics: bool,
        id: String,
        name: String,
        token: String,
        width: u32,
        height: u32,
        #[serde(default)]
        safe: [u32; 4],
        #[serde(default)]
        fps: u16,
    },
    Save {
        revision: u64,
        profile: Value,
    },
    Page {
        step: i8,
        #[serde(rename = "widgetId", default)]
        widget_id: Option<String>,
    },
    Reset {
        #[serde(rename = "layoutId")]
        layout_id: String,
        revision: u64,
        path: Option<Vec<String>>,
    },
    Ping {
        time: u64,
    },
    Viewport {
        width: u32,
        height: u32,
        #[serde(default)]
        safe: [u32; 4],
        #[serde(default)]
        fps: u16,
    },
}

pub struct Hello {
    pub grant: Grant,
    pub fps: u16,
    pub analytics: bool,
    pub code: String,
    pub width: u32,
    pub height: u32,
    pub safe: [u32; 4],
}

pub fn viewport(width: u32, height: u32, safe: [u32; 4]) -> bool {
    (1..=16_384).contains(&width)
        && (1..=16_384).contains(&height)
        && safe[0].saturating_add(safe[2]) < width
        && safe[1].saturating_add(safe[3]) < height
}

impl Client {
    pub fn hello(self, transport: Transport, pin: &str) -> Result<Hello, &'static str> {
        let Client::Hello {
            version,
            fps,
            analytics,
            id,
            name,
            token,
            width,
            height,
            safe,
        } = self
        else {
            return Err("Expected hello");
        };
        if version != VERSION {
            return Err("Unsupported protocol version");
        }
        let uuid = id.len() == 36
            && id.bytes().enumerate().all(|(i, b)| {
                if matches!(i, 8 | 13 | 18 | 23) {
                    b == b'-'
                } else {
                    b.is_ascii_hexdigit()
                }
            });
        if !uuid
            || token.len() != 64
            || !token.bytes().all(|c| c.is_ascii_hexdigit())
            || name.trim().is_empty()
            || name.chars().count() > 96
            || name.chars().any(char::is_control)
            || !viewport(width, height, safe)
        {
            return Err("Invalid device parameters");
        }
        // The phone computes this independently from the TLS peer certificate
        // (or a bonded RFCOMM socket). Never send the device token back.
        let code = format!(
            "{:X}",
            Sha256::digest(format!("Ovelair v1\n{pin}\n{token}"))
        )[..12]
            .to_owned();
        Ok(Hello {
            fps,
            analytics,
            grant: Grant {
                device: Device { id, name },
                panel_id: None,
                transport,
                token_hash: Sha256::digest(token).into(),
            },
            code,
            width,
            height,
            safe,
        })
    }
}

pub struct Wire<S> {
    stream: S,
    input: Vec<u8>,
    output: Vec<u8>,
    pub sent: u64,
}

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, message.to_string())
}

impl<S: Read + Write> Wire<S> {
    pub fn new(stream: S) -> Self {
        Self {
            stream,
            input: Vec::new(),
            output: Vec::new(),
            sent: 0,
        }
    }

    pub fn receive(&mut self, hello: bool) -> io::Result<Option<Client>> {
        let mut bytes = [0; 8192];
        loop {
            if let Some(header) = self.input.get(..HEADER) {
                let size = u32::from_be_bytes(header.try_into().unwrap()) as usize;
                if size == 0 || size > (if hello { 2048 } else { LIMIT }) {
                    return Err(invalid("Frame too large or empty"));
                }
                if let Some(frame) = self.input.get(HEADER..HEADER + size) {
                    let mut decoder = rmp_serde::Deserializer::new(io::Cursor::new(frame));
                    decoder.set_max_depth(24);
                    let message = Client::deserialize(&mut decoder).map_err(invalid)?;
                    if decoder.position() != size as u64 {
                        return Err(invalid("Trailing bytes after message"));
                    }
                    self.input.drain(..HEADER + size);
                    return Ok(Some(message));
                }
            }
            match self.stream.read(&mut bytes) {
                Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
                Ok(size) => self.input.extend_from_slice(&bytes[..size]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(None),
                Err(e) => return Err(e),
            }
        }
    }

    pub fn send(&mut self, message: &impl Serialize) -> io::Result<()> {
        self.encode(message)?;
        self.transmit(0)
    }

    fn encode(&mut self, message: &impl Serialize) -> io::Result<()> {
        self.output.clear();
        self.output.resize(HEADER, 0);
        rmp_serde::encode::write_named(&mut self.output, message).map_err(invalid)?;
        let size = self.output.len() - HEADER;
        if size > LIMIT {
            return Err(invalid("Frame too large"));
        }
        Ok(())
    }

    // At most one fragmented message per connection, always PC -> Android.
    // A regular telemetry frame can be read independently between fragments.
    pub fn bulk(
        &mut self,
        message: &impl Serialize,
        mut refresh: impl FnMut(&mut Self) -> io::Result<()>,
    ) -> io::Result<()> {
        const CHUNK: usize = 4096;
        const FRAGMENT: u32 = 1 << 31;
        const LAST: u32 = 1 << 30;
        self.encode(message)?;
        if self.output.len() <= CHUNK + HEADER {
            return self.transmit(0);
        }
        let payload = std::mem::take(&mut self.output);
        let mut last = Instant::now();
        let mut chunks = payload[HEADER..].chunks(CHUNK).peekable();
        while let Some(chunk) = chunks.next() {
            self.output.clear();
            self.output.resize(HEADER, 0);
            self.output.extend_from_slice(chunk);
            let more = chunks.peek().is_some();
            self.transmit(if more { FRAGMENT } else { FRAGMENT | LAST })?;
            if more && last.elapsed() >= Duration::from_millis(17) {
                refresh(self)?;
                last = Instant::now();
            }
        }
        Ok(())
    }

    fn transmit(&mut self, flags: u32) -> io::Result<()> {
        let size = self.output.len() - HEADER;
        self.output[..HEADER].copy_from_slice(&(flags | size as u32).to_be_bytes());

        // No queue. A delayed write skips sample periods. Abandon the entire
        // stream on timeout rather than following a partial frame with another.
        let deadline = Instant::now()
            + if size > 8192 {
                Duration::from_secs(5)
            } else {
                Duration::from_millis(750)
            };
        let mut rest = self.output.as_slice();
        loop {
            if Instant::now() >= deadline {
                return Err(ErrorKind::TimedOut.into());
            }
            let result = if rest.is_empty() {
                self.stream.flush().map(|_| 0)
            } else {
                self.stream.write(rest)
            };
            match result {
                Ok(0) if rest.is_empty() => break,
                Ok(0) => return Err(ErrorKind::WriteZero.into()),
                Ok(n) => rest = &rest[n..],
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(3))
                }
                Err(e) => return Err(e),
            }
        }
        self.sent += self.output.len() as u64;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Cursor;

    #[test]
    fn safe_insets_leave_a_visible_area_in_both_orientations() {
        assert!(viewport(960, 432, [32, 0, 0, 16]));
        assert!(viewport(432, 960, [0, 32, 0, 16]));
        assert!(!viewport(960, 432, [480, 0, 480, 0]));
        assert!(!viewport(432, 960, [0, 30, 0, u32::MAX]));
    }

    #[test]
    fn framing_roundtrips_multiple_messages_and_rejects_bad_sizes() {
        let mut wire = Wire::new(Cursor::new(Vec::new()));
        for time in [3, 5] {
            wire.send(&json!({"type":"ping","time":time})).unwrap();
        }
        wire.stream.set_position(0);
        for expected in [3, 5] {
            assert!(
                matches!(wire.receive(false).unwrap(), Some(Client::Ping {time}) if time == expected)
            );
        }
        for len in [0u32, LIMIT as u32 + 1] {
            let mut wire = Wire::new(Cursor::new(len.to_be_bytes()));
            assert!(wire.receive(false).is_err());
        }
        let mut frame = wire.stream.into_inner();
        let len = frame.len() as u32 - HEADER as u32;
        frame[..HEADER].copy_from_slice(&len.to_be_bytes());
        assert!(Wire::new(Cursor::new(frame)).receive(false).is_err());
    }

    #[test]
    fn code_binds_the_device_secret_to_the_certificate() {
        let hello = |pin: &str, version| {
            Client::Hello {
                id: "2f115488-7596-4f4a-9b72-220f8ad5a7c7".into(),
                name: "Phone".into(),
                width: 960,
                height: 540,
                safe: [0; 4],
                fps: 0,
                analytics: false,
                token: "01".repeat(32),
                version,
            }
            .hello(Transport::Tcp, pin)
        };
        let a = hello("aa", VERSION).unwrap();
        let b = hello("bb", VERSION).unwrap();
        assert_ne!(a.code, b.code);
        assert!(hello("aa", 2).is_err());
        let mut permissions = super::super::Permissions::default();
        assert!(!permissions.trusted(&a.grant));
        permissions.allow(a.grant.clone());
        assert!(permissions.trusted(&a.grant));
        let mut other = a.grant.clone();
        other.transport = Transport::Bluetooth;
        assert!(!permissions.trusted(&other));
        permissions.allow(other);
        assert_eq!(permissions.devices().len(), 1);
    }
}
