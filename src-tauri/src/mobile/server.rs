use super::{Endpoint, Mobile, PORT, Transport, bluetooth, identity::Identity};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use mdns_sd::{IfKind, ServiceDaemon, ServiceInfo};
use qrcode::{QrCode, render::svg};
use rustls::{ServerConnection, StreamOwned};
use std::{
    io::{self, ErrorKind},
    net::{IpAddr, Ipv4Addr, TcpListener, TcpStream},
    path::Path,
    sync::{Arc, mpsc::Receiver},
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};

fn local(ip: IpAddr) -> bool {
    matches!(ip, IpAddr::V4(a) if a.is_private() || a.is_link_local() || a.is_loopback())
}

fn addresses() -> io::Result<Vec<String>> {
    let mut list: Vec<_> = if_addrs::get_if_addrs()?
        .into_iter()
        .map(|i| i.ip())
        .filter(|ip| local(*ip) && !ip.is_loopback())
        .map(|ip| ip.to_string())
        .collect();
    list.sort();
    list.dedup();
    Ok(list)
}

fn endpoint(address: String, pin: &str) -> Endpoint {
    let link = format!("ovelair://connect?host={address}&port={PORT}&pin={pin}");
    let qr = QrCode::new(link)
        .expect("fixed QR payload")
        .render::<svg::Color>()
        .build();
    Endpoint {
        address,
        qr: format!("data:image/svg+xml;base64,{}", STANDARD.encode(qr)),
    }
}

struct Advertisement(ServiceDaemon, String);

impl Advertisement {
    fn new(pin: &str) -> Result<Self, mdns_sd::Error> {
        let label = format!("Ovelair-{}", &pin[..8]);
        let service = ServiceInfo::new(
            "_ovelair._tcp.local.",
            &label,
            &format!("{label}.local."),
            "",
            PORT,
            &[("version", "1")][..],
        )?
        .enable_addr_auto();
        let name = service.get_fullname().to_owned();
        let ad = Self(ServiceDaemon::new()?, name);
        ad.0.disable_interface(IfKind::IPv6)?;
        ad.0.register(service)?;
        Ok(ad)
    }
}

impl Drop for Advertisement {
    fn drop(&mut self) {
        let _ = self.0.unregister(&self.1);
        let _ = self.0.shutdown();
    }
}

struct Network {
    listener: TcpListener,
    identity: Arc<Identity>,
}

impl Network {
    fn open(dir: &Path) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, PORT))?;
        listener.set_nonblocking(true)?;
        let identity = Arc::new(Identity::open(dir)?);
        Ok(Self { listener, identity })
    }
}

fn accept(
    net: Option<&Network>,
    bt: Option<&bluetooth::Listener>,
) -> io::Result<Option<(TcpStream, Option<Arc<Identity>>)>> {
    if let Some(net) = net {
        match net.listener.accept() {
            Ok((socket, from)) if local(from.ip()) => {
                socket.set_nodelay(true)?;
                return Ok(Some((socket, Some(net.identity.clone()))));
            }
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::WouldBlock => {}
            Err(e) => return Err(e),
        }
    }
    if let Some(bt) = bt {
        match bt.accept() {
            Ok(socket) => return Ok(Some((socket, None))),
            Err(e) if e.kind() == ErrorKind::WouldBlock => {}
            Err(e) => return Err(e),
        }
    }
    Ok(None)
}

fn client(app: AppHandle, generation: u64, socket: TcpStream, identity: Option<Arc<Identity>>) {
    let mobile = app.state::<Mobile>();
    let _ = if let Some(identity) = identity {
        ServerConnection::new(identity.tls.clone())
            .map_err(io::Error::other)
            .and_then(|tls| {
                super::client::serve(
                    &app,
                    &mobile,
                    generation,
                    StreamOwned::new(tls, socket),
                    Transport::Tcp,
                    &identity.pin,
                )
            })
    } else {
        super::client::serve(
            &app,
            &mobile,
            generation,
            socket,
            Transport::Bluetooth,
            "bluetooth",
        )
    };
}

pub fn run(app: AppHandle, wait: Receiver<()>) {
    let mobile = app.state::<Mobile>();
    loop {
        let generation = {
            let s = mobile.session.lock().unwrap();
            if !s.status.enabled {
                drop(s);
                if wait.recv().is_err() {
                    return;
                }
                continue;
            }
            s.generation
        };
        // One listener per transport, with a bounded number of independent readers.
        let net = Network::open(&mobile.dir);
        let bt = bluetooth::Listener::bind();
        let mut warnings = Vec::new();
        if let Err(e) = &net {
            warnings.push(format!("TCP: {e}"));
        }
        if let Err(e) = &bt {
            warnings.push(format!("Bluetooth: {e}"));
        }
        let net = net.ok();
        let bt = bt.ok();
        let _ad = net
            .as_ref()
            .and_then(|n| match Advertisement::new(&n.identity.pin) {
                Ok(a) => Some(a),
                Err(e) => {
                    warnings.push(format!("mDNS: {e}"));
                    None
                }
            });
        let mut next_scan = Instant::now();
        let mut previous = None;
        let mut workers: Vec<thread::JoinHandle<()>> = Vec::new();
        while mobile.session.lock().unwrap().active(generation) {
            if Instant::now() >= next_scan {
                next_scan = Instant::now() + Duration::from_secs(4);
                let mut warning = warnings.join(". ");
                let addresses = if net.is_some() {
                    addresses().unwrap_or_else(|e| {
                        warning.push_str(&format!(" IPv4: {e}"));
                        Vec::new()
                    })
                } else {
                    Vec::new()
                };
                if previous.as_ref() != Some(&addresses) {
                    let endpoints = net
                        .as_ref()
                        .map(|n| {
                            addresses
                                .iter()
                                .map(|ip| endpoint(ip.clone(), &n.identity.pin))
                                .collect()
                        })
                        .unwrap_or_default();
                    previous = Some(addresses);
                    let mut s = mobile.session.lock().unwrap();
                    if !s.active(generation) {
                        break;
                    }
                    s.status.endpoints = endpoints;
                    s.status.bluetooth = bt.is_some();
                    s.status.warning = warning;
                    s.notify(&app);
                }
            }
            workers.retain(|worker| !worker.is_finished());
            match accept(net.as_ref(), bt.as_ref()) {
                Ok(Some((socket, identity))) if workers.len() < 16 => {
                    let app = app.clone();
                    workers.push(thread::spawn(move || {
                        if socket.set_nonblocking(true).is_ok() {
                            client(app, generation, socket, identity);
                        }
                    }));
                }
                Err(e) => {
                    let mut s = mobile.session.lock().unwrap();
                    if s.active(generation) && s.status.warning != e.to_string() {
                        s.status.warning = e.to_string();
                        s.notify(&app);
                    }
                }
                _ => {}
            }
            let _ = wait.recv_timeout(Duration::from_millis(80));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        mobile::{self, Events, Saved, Status},
        platform::Simulator,
        telemetry::{Feed, now_ms},
    };
    use serde_json::{Value, json};
    use std::{
        io::{Read, Write},
        sync::mpsc,
    };

    // Pause a real socket inside write() so the test cannot pass just because
    // the kernel's send buffer absorbed a few frames from a slow reader.
    struct PausableSocket {
        socket: TcpStream,
        pause: Receiver<(mpsc::Sender<()>, Receiver<()>)>,
    }

    impl Read for PausableSocket {
        fn read(&mut self, data: &mut [u8]) -> io::Result<usize> {
            self.socket.read(data)
        }
    }

    impl Write for PausableSocket {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            if let Ok((blocked, resume)) = self.pause.try_recv() {
                blocked.send(()).unwrap();
                resume.recv_timeout(Duration::from_secs(3)).unwrap();
            }
            self.socket.write(data)
        }
        fn flush(&mut self) -> io::Result<()> {
            self.socket.flush()
        }
    }

    struct TestEvents;
    impl Events for TestEvents {
        fn status(&self, _: &Status) {}
        fn saved(&self, _: &str, _: &Saved) {}
    }

    fn read_control(socket: &mut TcpStream) -> Value {
        for _ in 0..100 {
            let mut size = [0; 4];
            socket.read_exact(&mut size).unwrap();
            let mut frame = vec![0; u32::from_be_bytes(size) as usize];
            socket.read_exact(&mut frame).unwrap();
            let msg: Value = rmp_serde::from_slice(&frame).unwrap();
            if msg["type"] != "telemetry" {
                return msg;
            }
        }
        panic!("no control message");
    }

    #[test]
    fn approval_save_conflict_page_and_revoke() {
        let dir = tempfile::tempdir().unwrap();
        let (mobile, _wait) = mobile::load(dir.path().into(), Default::default(), true);
        mobile
            .session
            .lock()
            .unwrap()
            .update_access(&mobile.dir, |p| p.enabled = true)
            .unwrap();
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let mut phone = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        phone
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let (socket, _) = listener.accept().unwrap();
        socket.set_nonblocking(true).unwrap();
        let id = "2f115488-7596-4f4a-9b72-220f8ad5a7c7";
        thread::scope(|scope| {
            let worker = scope.spawn(|| {
                mobile::client::serve(
                    &TestEvents,
                    &mobile,
                    0,
                    socket,
                    Transport::Bluetooth,
                    "bluetooth",
                )
            });
            let mut wire = mobile::protocol::Wire::new(phone.try_clone().unwrap());
            wire.send(&json!({"type":"hello","version":1,"id":id,"name":"Phone",
                "token":"fa".repeat(32),"width":960,"height":420}))
                .unwrap();
            let pending = read_control(&mut phone);
            assert_eq!(pending["type"], "pending");
            let mut s = mobile.session.lock().unwrap();
            assert!(s.approve(&mobile.dir, id, "bad", true, None).is_err());
            assert!(s.status.devices.is_empty());
            s.approve(
                &mobile.dir,
                id,
                pending["code"].as_str().unwrap(),
                true,
                None,
            )
            .unwrap();
            drop(s);
            let welcome = read_control(&mut phone);
            assert_eq!(welcome["type"], "welcome");
            assert_eq!(read_control(&mut phone)["offset"], 0);
            let mut save = json!({"type":"save","revision":0,"profile":welcome["profile"]});
            save["profile"]["units"]["speed"] = json!("mph");
            wire.send(&save).unwrap();
            let saved = read_control(&mut phone);
            assert_eq!(saved["revision"], 1);
            assert_eq!(saved["profile"]["units"]["speed"], "mph");
            assert_eq!(read_control(&mut phone)["type"], "preview");
            wire.send(&save).unwrap();
            assert_eq!(read_control(&mut phone)["type"], "error");
            assert_eq!(read_control(&mut phone), saved);
            wire.send(&json!({"type":"page","step":-1})).unwrap();
            assert_eq!(read_control(&mut phone)["offset"], 4);

            mobile
                .change(&TestEvents, None, |book| {
                    book.distribute("", 0, &[id.into()], true)
                })
                .unwrap();
            let linked = read_control(&mut phone);
            assert_eq!(linked["revision"], 2);
            let layout = linked["profile"]["activeLayoutId"].as_str().unwrap();
            assert_eq!(linked["links"][layout]["template"], "default");
            assert_eq!(read_control(&mut phone)["type"], "preview");
            assert_eq!(read_control(&mut phone)["offset"], 0);
            let mut profile = linked["profile"].clone();
            let rpm = &mut profile["layouts"][layout]["extras"][0];
            rpm["frame"]["height"] = json!(0.4);
            rpm["options"]["shiftAt"] = json!(80);
            wire.send(&json!({"type":"save","revision":2,"profile":profile}))
                .unwrap();
            let result = read_control(&mut phone);
            assert_eq!(
                result["links"][layout]["overrides"]
                    .as_array()
                    .unwrap()
                    .len(),
                2
            );
            assert_eq!(read_control(&mut phone)["type"], "preview");
            wire.send(&json!({"type":"reset","revision":3,"layoutId":layout,
                "path":["extras","rpm","frame","height"]}))
                .unwrap();
            let result = read_control(&mut phone);
            assert_eq!(
                result["profile"]["layouts"][layout]["extras"][0]["frame"],
                json!({"width":1,"height":0.47})
            );
            assert_eq!(
                result["links"][layout]["overrides"],
                json!([["extras", "rpm", "options", "shiftAt"]])
            );
            assert_eq!(read_control(&mut phone)["type"], "preview");
            wire.send(&json!({"type":"reset","revision":4,"layoutId":layout}))
                .unwrap();
            let result = read_control(&mut phone);
            assert_eq!(result["profile"], linked["profile"]);
            assert_eq!(result["links"], linked["links"]);
            assert_eq!(read_control(&mut phone)["type"], "preview");
            assert!(
                mobile
                    .session
                    .lock()
                    .unwrap()
                    .revoke(&mobile.dir, id)
                    .unwrap()
            );
            assert_eq!(
                worker.join().unwrap().unwrap_err().kind(),
                ErrorKind::Interrupted
            );
            assert!(
                mobile::Permissions::open(&mobile.dir)
                    .unwrap()
                    .grants
                    .is_empty()
            );
        });
        let (restored, _) = mobile::load(dir.path().into(), Default::default(), true);
        let archived = restored.session.lock().unwrap();
        assert!(archived.panels[id].saved.links.is_empty());
        assert_eq!(
            archived.panels[id].saved.profile["layouts"]
                .as_object()
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn four_panels_pair_save_reconnect_and_disconnect_independently() {
        let dir = tempfile::tempdir().unwrap();
        let (mobile, _wait) = mobile::load(dir.path().into(), Default::default(), true);
        mobile
            .session
            .lock()
            .unwrap()
            .update_access(&mobile.dir, |p| p.enabled = true)
            .unwrap();
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let ids: Vec<_> = (0..4)
            .map(|i| format!("2f115488-7596-4f4a-9b72-220f8ad5a7c{i}"))
            .collect();
        thread::scope(|scope| {
            let mobile = &mobile;
            // Use the real codec, authentication and session loop over localhost;
            // no installed games, Bluetooth adapter, firewall or actual profiles.
            let connect = |i: usize, transport: Transport| {
                let mut phone = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
                phone
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let (socket, _) = listener.accept().unwrap();
                socket.set_nonblocking(true).unwrap();
                let (pause, signal) = mpsc::channel();
                let socket = PausableSocket {
                    socket,
                    pause: signal,
                };
                scope.spawn(move || {
                    mobile::client::serve(&TestEvents, mobile, 0, socket, transport, "test")
                });
                let mut wire = mobile::protocol::Wire::new(phone.try_clone().unwrap());
                wire.send(&json!({"type":"hello","version":1,"id":ids[i],"name":"Phone",
                    "token":format!("{i:02}").repeat(32),"width":960+i,"height":420,"safe":[i,0,0,0]})).unwrap();
                let message = read_control(&mut phone);
                (phone, wire, message, pause)
            };
            let mut peers: Vec<_> = (0..4)
                .map(|i| {
                    connect(
                        i,
                        if i == 0 {
                            Transport::Bluetooth
                        } else {
                            Transport::Tcp
                        },
                    )
                })
                .collect();
            for i in [3, 0, 2, 1] {
                let pending = &peers[i].2;
                assert_eq!(pending["type"], "pending");
                mobile
                    .session
                    .lock()
                    .unwrap()
                    .approve(
                        &mobile.dir,
                        &ids[i],
                        pending["code"].as_str().unwrap(),
                        true,
                        None,
                    )
                    .unwrap();
            }
            for (i, (phone, wire, _, _)) in peers.iter_mut().enumerate() {
                let welcome = read_control(phone);
                assert_eq!(welcome["type"], "welcome");
                assert_eq!(read_control(phone)["offset"], 0);
                let mut profile = welcome["profile"].clone();
                profile["layouts"]["default"]["name"] = json!(format!("Screen {i}"));
                profile["layouts"]["default"]["extras"] = json!([
                    {"id":"left","type":"extra","key":"dash-apex","at":{"x":0.2,"y":0.5},"options":{}},
                    {"id":"right","type":"extra","key":"dash-apex","at":{"x":0.8,"y":0.5},"options":{}}
                ]);
                wire.send(&json!({"type":"save","profile":profile,"revision":0}))
                    .unwrap();
            }
            for (i, (phone, _, _, _)) in peers.iter_mut().enumerate() {
                let saved = read_control(phone);
                assert_eq!(saved["revision"], 1);
                assert_eq!(
                    saved["profile"]["layouts"]["default"]["name"],
                    format!("Screen {i}")
                );
                assert_eq!(read_control(phone)["type"], "preview");
            }
            {
                let mut s = mobile.session.lock().unwrap();
                assert_eq!(s.status.connections.len(), 4);
                for c in &s.status.connections {
                    assert_eq!(c.width, 960 + c.safe[0]);
                }
                let panel = s.panels.get_mut(&ids[1]).unwrap();
                let mut preview = panel.saved.profile.clone();
                preview["layouts"]["default"]["name"] = json!("Draft");
                panel.preview(Some(preview));
            }
            let preview = read_control(&mut peers[1].0);
            assert_eq!(preview["type"], "preview");
            assert_eq!(preview["profile"]["layouts"]["default"]["name"], "Draft");
            let (blocked, paused) = mpsc::channel();
            let (release, resume) = mpsc::channel();
            peers[0].3.send((blocked, resume)).unwrap();
            paused.recv_timeout(Duration::from_secs(3)).unwrap();
            peers[2]
                .1
                .send(&json!({"type":"page","step":1,"widgetId":"right"}))
                .unwrap();
            let page = read_control(&mut peers[2].0);
            release.send(()).unwrap();
            assert_eq!(page["offsets"], json!({"left":0,"right":1}));
            assert_eq!(mobile.page_targets().len(), 4);
            assert_eq!(mobile.page_offsets(&ids[2])["right"], 1);
            assert!(mobile.page_offsets(&ids[0]).is_empty());
            let (mut again, _, saved, _) = connect(2, Transport::Tcp);
            assert_eq!(saved["type"], "welcome");
            assert_eq!(saved["revision"], 1);
            assert_eq!(read_control(&mut again)["offsets"]["right"], 1);
            mobile
                .session
                .lock()
                .unwrap()
                .revoke(&mobile.dir, &ids[0])
                .unwrap();
            peers[1].0.shutdown(std::net::Shutdown::Both).unwrap();
            peers[3].1.send(&json!({"type":"ping","time":71})).unwrap();
            assert_eq!(
                read_control(&mut peers[3].0),
                json!({"type":"pong","time":71})
            );
            let deadline = Instant::now() + Duration::from_secs(3);
            while mobile.page_targets().len() != 2 && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(mobile.page_targets().len(), 2);
            assert_eq!(mobile.page_offsets(&ids[2])["right"], 1);
            mobile.session.lock().unwrap().status.connections.clear();
        });
        let (restored, _) = mobile::load(dir.path().into(), Default::default(), true);
        let s = restored.session.lock().unwrap();
        assert_eq!(s.status.devices.len(), 3);
        for (i, id) in ids.iter().enumerate().skip(1) {
            assert_eq!(
                s.panels[id].saved.profile["layouts"]["default"]["name"],
                format!("Screen {i}")
            );
        }
    }

    // Test-only TLS peer for the JVM compatibility suite. No mDNS, RFCOMM,
    // external interfaces, real profiles or credentials are used here.
    #[test]
    #[ignore = "requires an external JVM client"]
    fn android_loopback() {
        serve_android(false, false);
    }

    #[test]
    #[ignore = "requires an external Android client for the leaderboard benchmark"]
    fn android_grid_loopback() {
        serve_android(true, false);
    }

    // Pair the test APK, save a layout on the phone and disconnect. Install
    // the distribution APK and pair with the second address printed here.
    #[test]
    #[ignore = "requires two Android installations on a disposable device"]
    fn android_reinstall_loopback() {
        serve_android(true, true);
    }

    fn serve_android(with_grid: bool, reinstall: bool) {
        let dir = tempfile::tempdir().unwrap();
        let (mobile, _wait) = mobile::load(dir.path().into(), Default::default(), !reinstall);
        if with_grid {
            let mut s = mobile.session.lock().unwrap();
            let mut saved = s.panel("").unwrap().saved.as_ref().clone();
            let layout = &mut saved.profile["layouts"]["default"];
            let presets: Value =
                serde_json::from_str(include_str!("../../../src/mobile-presets.json")).unwrap();
            layout["extras"] = presets["timing"]["extras"].clone();
            layout["name"] = json!(if reinstall { "Timing" } else { "Хронометраж" });
            saved.advance().unwrap();
            s.panels.insert(String::new(), mobile::Panel::new(saved));
        }
        mobile
            .session
            .lock()
            .unwrap()
            .update_access(&mobile.dir, |p| p.enabled = true)
            .unwrap();
        serve_phone(&mobile, with_grid, None);
        if reinstall {
            let id = mobile.session.lock().unwrap().status.devices[0].id.clone();
            let saved = mobile.saved_copy(&id).unwrap();
            assert!(saved.revision > mobile.saved_copy("").unwrap().revision);
            let (restarted, _wait) = mobile::load(dir.path().into(), Default::default(), false);
            assert_eq!(restarted.saved_copy(&id).unwrap().profile, saved.profile);
            serve_phone(&restarted, with_grid, Some(&id));
            assert_eq!(restarted.session.lock().unwrap().status.devices.len(), 1);
            assert_eq!(restarted.saved_copy(&id).unwrap().profile, saved.profile);
        }
    }

    fn serve_phone(mobile: &mobile::Mobile, with_grid: bool, restore: Option<&str>) {
        let identity = Identity::open(&mobile.dir).unwrap();
        // Keep integration tests isolated even when the real overlay is running.
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        println!("{} pin={}", listener.local_addr().unwrap(), identity.pin);
        let start = Instant::now();
        let socket = loop {
            match listener.accept() {
                Ok((s, addr)) => {
                    assert!(addr.ip().is_loopback());
                    break s;
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    assert!(start.elapsed() < Duration::from_secs(180), "No Android client");
                    thread::sleep(Duration::from_millis(25));
                }
                Err(e) => panic!("{e}"),
            }
        };
        socket.set_nonblocking(true).unwrap();
        socket.set_nodelay(true).unwrap();
        let tls = ServerConnection::new(identity.tls).unwrap();
        thread::scope(|scope| {
            let worker = scope.spawn(|| {
                mobile::client::serve(
                    &TestEvents,
                    mobile,
                    0,
                    StreamOwned::new(tls, socket),
                    Transport::Tcp,
                    &identity.pin,
                )
            });
            let mut feed = Feed::default();
            let mut paired = false;
            while !worker.is_finished() {
                let mut s = mobile.session.lock().unwrap();
                if let Some(p) = s.status.requests.first().cloned() {
                    assert_ne!(restore, Some(p.device.id.as_str()));
                    s.approve(&mobile.dir, &p.device.id, &p.code, true, restore)
                        .unwrap();
                    paired = true;
                }
                if start.elapsed() > Duration::from_secs(300) {
                    s.status.enabled = false;
                }
                drop(s);
                let mut sample = mobile.samples.lock().unwrap();
                sample.0.0.simulator = Some(Simulator::Competizione);
                sample.1 = feed.mobile_test_sample(now_ms());
                if with_grid {
                    sample.1.add_test_grid();
                }
                drop(sample);
                thread::sleep(Duration::from_millis(8));
            }
            let result = worker.join().unwrap();
            assert!(paired, "JVM client did not pair: {result:?}");
            assert!(result.is_err_and(|e| matches!(
                e.kind(),
                ErrorKind::UnexpectedEof
                    | ErrorKind::ConnectionReset
                    | ErrorKind::ConnectionAborted
                    | ErrorKind::BrokenPipe
            )));
        });
    }
    #[test]
    fn restricts_peers_and_builds_a_scannable_qr() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.42.2",
            "169.254.1.2",
        ] {
            assert!(local(ip.parse().unwrap()));
        }
        assert!(!local("203.0.113.1".parse().unwrap()));
        let endpoint = endpoint("192.168.42.2".into(), &"a".repeat(64));
        assert!(endpoint.qr.starts_with("data:image/svg+xml;base64,"));
    }
}
