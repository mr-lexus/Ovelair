use super::Events;
use super::{
    Connected, Mobile, Pending, Transport,
    protocol::{Client, Hello, VERSION, Wire, viewport},
    stream::Stream,
};
use crate::{signals::Phase, telemetry::now_ms};
use serde_json::json;
use std::{
    io::{self, ErrorKind, Read, Write},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};

const SILENCE: Duration = Duration::from_secs(10);

fn reject<S: Read + Write, T>(wire: &mut Wire<S>, message: &str) -> io::Result<T> {
    wire.send(&json!({"type":"error","message":message}))?;
    Err(ErrorKind::PermissionDenied.into())
}

fn authenticate<S: Read + Write>(
    app: &impl Events,
    mobile: &Mobile,
    generation: u64,
    lease: u64,
    wire: &mut Wire<S>,
    transport: Transport,
    pin: &str,
) -> io::Result<(String, u16, bool)> {
    let start = Instant::now();
    let mut hello: Hello = loop {
        if start.elapsed() >= Duration::from_secs(5) {
            return Err(ErrorKind::TimedOut.into());
        }
        if !mobile.session.lock().unwrap().active(generation) {
            return Err(ErrorKind::Interrupted.into());
        }
        if let Some(first) = wire.receive(true)? {
            match first.hello(transport, pin) {
                Ok(hello) => break hello,
                Err(message) => return reject(wire, message),
            }
        }
        thread::sleep(Duration::from_millis(10));
    };
    let grant = &hello.grant;
    let mut announced = false;
    let mut last_input = Instant::now();
    loop {
        {
            let mut s = mobile.session.lock().unwrap();
            if !s.active(generation) {
                return Err(ErrorKind::Interrupted.into());
            }
            if let Some(e) = &s.profile_error {
                let message = e.clone();
                drop(s);
                return reject(wire, &message);
            }
            if let Some(device) = s.permissions.as_ref().ok().and_then(|p| p.resolve(grant)) {
                let id = device.id.clone();
                // A fresh authenticated connection replaces only its own old lease.
                s.status.connections.retain(|c| c.device.id != id);
                s.status.connections.push(Connected {
                    device,
                    lease,
                    safe: hello.safe,
                    transport,
                    width: hello.width,
                    height: hello.height,
                    hz: 0,
                    bytes_per_second: 0,
                });
                s.notify(app);
                return Ok((id, hello.fps, hello.analytics));
            }
            if !announced {
                if s.status
                    .requests
                    .iter()
                    .any(|p| p.device.id == grant.device.id)
                {
                    drop(s);
                    return reject(wire, "Pairing already pending");
                }
                s.status.requests.push(Pending {
                    lease,
                    device: grant.device.clone(),
                    transport,
                    code: hello.code.clone(),
                    token_hash: grant.token_hash,
                });
                s.notify(app);
            } else if !s.status.requests.iter().any(|p| p.lease == lease) {
                drop(s);
                return reject(wire, "Pairing rejected");
            }
        }
        if !announced {
            wire.send(&json!({"type":"pending","code":hello.code}))?;
            announced = true;
        }
        if start.elapsed() >= Duration::from_secs(120) || last_input.elapsed() >= SILENCE {
            return Err(ErrorKind::TimedOut.into());
        }
        if let Some(message) = wire.receive(true)? {
            last_input = Instant::now();
            match message {
                Client::Ping { time } => wire.send(&json!({"type":"pong","time":time}))?,
                Client::Viewport {
                    width,
                    height,
                    safe,
                    fps,
                } if viewport(width, height, safe) => {
                    hello.fps = fps;
                    hello.safe = safe;
                    hello.width = width;
                    hello.height = height;
                }
                _ => return reject(wire, "Pairing required"),
            }
        }
        thread::sleep(Duration::from_millis(30));
    }
}

pub fn serve<S: Read + Write>(
    app: &impl Events,
    mobile: &Mobile,
    generation: u64,
    socket: S,
    transport: Transport,
    pin: &str,
) -> io::Result<()> {
    static NEXT_LEASE: AtomicU64 = AtomicU64::new(1);
    let lease = NEXT_LEASE.fetch_add(1, Ordering::Relaxed);
    let mut wire = Wire::new(socket);
    let result = authenticate(app, mobile, generation, lease, &mut wire, transport, pin).and_then(
        |(device, fps, analytics)| {
            stream_panel(app, mobile, lease, &device, wire, transport, fps, analytics)
        },
    );
    let mut s = mobile.session.lock().unwrap();
    // Stale readers must not clear a newer connection, even for the same phone.
    if s.connected(lease) || s.status.requests.iter().any(|p| p.lease == lease) {
        s.status.requests.retain(|p| p.lease != lease);
        s.status.connections.retain(|c| c.lease != lease);
        s.notify(app);
    }
    result
}

fn has_new_widgets(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Object(o) => {
            o.get("key")
                .and_then(|k| k.as_str())
                .is_some_and(acc_overlay::hud::is_analysis)
                || o.values().any(has_new_widgets)
        }
        serde_json::Value::Array(a) => a.iter().any(has_new_widgets),
        _ => false,
    }
}
fn compatible(
    profile: &serde_json::Value,
    analytics: bool,
) -> std::borrow::Cow<'_, serde_json::Value> {
    if analytics || !has_new_widgets(profile) {
        return std::borrow::Cow::Borrowed(profile);
    }
    let mut copy = profile.clone();
    if let Some(layouts) = copy["layouts"].as_object_mut() {
        for layout in layouts.values_mut() {
            if let Some(widgets) = layout["extras"].as_array_mut() {
                widgets.retain(|w| !has_new_widgets(w));
            }
        }
    }
    std::borrow::Cow::Owned(copy)
}
fn frame_period(transport: Transport, fps: u16) -> Duration {
    let requested = if fps == 0 { 60 } else { fps };
    let capacity = if transport == Transport::Tcp { 240 } else { 25 };
    Duration::from_secs_f64(1.0 / requested.clamp(10, capacity) as f64)
}

fn stream_panel<S: Read + Write>(
    app: &impl Events,
    mobile: &Mobile,
    lease: u64,
    device: &str,
    mut wire: Wire<S>,
    transport: Transport,
    fps: u16,
    analytics: bool,
) -> io::Result<()> {
    let mut revision = None;
    let mut preview_version = None;
    let mut page_offset = None;
    let mut stream = Stream::default();
    let mut frames = 0;
    let mut last_input = Instant::now();
    let mut stats = last_input;
    let mut next = last_input;
    let mut period = frame_period(transport, fps);
    let mut welcomed = false;
    loop {
        let input = if welcomed { wire.receive(false)? } else { None };
        if input.is_some() {
            last_input = Instant::now();
        }
        if last_input.elapsed() >= SILENCE {
            return Err(ErrorKind::TimedOut.into());
        }
        let mut messages = Vec::new();
        if let Some(input) = input {
            let mut s = mobile.session.lock().unwrap();
            let Some(connected) = s.status.connections.iter_mut().find(|c| c.lease == lease) else {
                return Err(ErrorKind::Interrupted.into());
            };
            match input {
                Client::Ping { time } => messages.push(json!({"type":"pong","time":time})),
                Client::Viewport {
                    width,
                    height,
                    safe,
                    fps,
                } if viewport(width, height, safe) => {
                    period = frame_period(transport, fps);
                    connected.width = width;
                    connected.height = height;
                    connected.safe = safe;
                    s.notify(app);
                }
                Client::Page { step, widget_id } if matches!(step, -1 | 1) => {
                    drop(s);
                    // The router can address other screens and the desktop. It must
                    // run outside the session lock, after checking the sender.
                    if let Some(result) = app.swipe(device, widget_id.as_deref(), step) {
                        if let Err(message) = result {
                            messages.push(json!({"type":"error","message":message}));
                        }
                    } else {
                        let mut s = mobile.session.lock().unwrap();
                        if s.connected(lease) {
                            s.turn(device, widget_id.as_slice(), step)
                                .map_err(io::Error::other)?;
                            s.notify(app);
                        }
                    }
                }
                command @ (Client::Save { .. } | Client::Reset { .. }) => {
                    if !analytics
                        && s.panel(device)
                            .is_ok_and(|p| has_new_widgets(&p.saved.profile))
                    {
                        drop(s);
                        wire.send(&json!({"type":"error","message":"Update Ovelair Mobile to edit this layout."}))?;
                        continue;
                    }
                    drop(s);
                    let result = mobile.change(app, Some(lease), |book| match command {
                        Client::Save { revision, profile } => book.save(device, profile, revision),
                        Client::Reset {
                            revision,
                            layout_id,
                            path,
                        } => book.manage(device, revision, &layout_id, false, path.as_deref()),
                        _ => unreachable!(),
                    });
                    if let Err(message) = result {
                        messages.push(json!({"type":"error","message":message}));
                        revision = None;
                    }
                }
                _ => return Err(ErrorKind::InvalidData.into()),
            }
        }
        {
            let mut s = mobile.session.lock().unwrap();
            if !s.connected(lease) {
                return Err(ErrorKind::Interrupted.into());
            }
            let panel = s.panel(device).map_err(io::Error::other)?;
            let saved = &panel.saved;
            if revision != Some(saved.revision) {
                let kind = if welcomed { "profile" } else { "welcome" };
                let profile = compatible(&saved.profile, analytics);
                messages.push(json!({
                    "type":kind, "version":VERSION, "profile":profile, "revision":saved.revision,
                    "links":saved.links,
                }));
                revision = Some(saved.revision);
                welcomed = true;
                stream = Stream::from_profile(&profile);
                if panel.preview {
                    preview_version = None;
                }
                if page_offset
                    .as_ref()
                    .is_some_and(|p| p != &super::pages::Pages::default())
                {
                    page_offset = None;
                }
            }
            if preview_version != Some(panel.version) {
                if preview_version.is_some() || panel.preview {
                    let effective = compatible(&panel.effective, analytics);
                    messages.push(
                        json!({"type":"preview","profile":panel.preview.then_some(&effective)}),
                    );
                    stream = Stream::from_profile(&effective);
                }
                preview_version = Some(panel.version);
            }
            let pages = s.status.pages.get(device);
            let default_pages = super::pages::Pages::default();
            let current = pages.unwrap_or(&default_pages);
            if page_offset.as_ref() != Some(current) {
                page_offset = Some(current.clone());
                messages
                    .push(json!({"type":"page","offset":current.offset,"offsets":current.offsets}));
            }
            if stats.elapsed() >= Duration::from_secs(1) {
                let elapsed = stats.elapsed().as_secs_f64();
                let connected = s
                    .status
                    .connections
                    .iter_mut()
                    .find(|c| c.lease == lease)
                    .unwrap();
                connected.hz = (frames as f64 / elapsed).round() as u32;
                connected.bytes_per_second = (wire.sent as f64 / elapsed).round() as u64;
                s.notify(app);
                frames = 0;
                wire.sent = 0;
                stats = Instant::now();
            }
        }
        for message in messages {
            wire.bulk(&message, |wire| {
                if message["type"] != "welcome" {
                    stream.reading(&mobile.samples, wire, now_ms())?;
                    frames += 1;
                }
                Ok(())
            })?;
        }
        let phase = stream.send(&mobile.samples, &mut wire, now_ms())?;
        frames += 1;
        let interval = if matches!(phase, Phase::Live | Phase::Demo) {
            period
        } else {
            Duration::from_millis(100)
        };
        next += interval;
        let now = Instant::now();
        if next < now {
            next = now + interval;
        }
        thread::sleep(next - now);
    }
}

#[test]
fn legacy_peers_get_a_read_only_compatible_copy() {
    let source = json!({"layouts":{"one":{"extras":[{"key":"speed"},{"key":"fuel-margin"}]}}});
    assert_eq!(
        compatible(&source, false)["layouts"]["one"]["extras"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        compatible(&source, true)["layouts"]["one"]["extras"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        frame_period(Transport::Tcp, 0),
        Duration::from_secs_f64(1. / 60.)
    );
    assert_eq!(
        frame_period(Transport::Tcp, 120),
        Duration::from_secs_f64(1. / 120.)
    );
    assert_eq!(
        frame_period(Transport::Bluetooth, 120),
        Duration::from_millis(40)
    );
}
