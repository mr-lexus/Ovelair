use super::*;
use crate::platform::{GRAPHICS_SIZE, Mapping, PHYSICS_SIZE, STATIC_SIZE};
use std::{ffi::c_void, ptr};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, INVALID_HANDLE_VALUE},
    System::Memory::{
        CreateFileMappingW, FILE_MAP_WRITE, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile,
        PAGE_READWRITE, UnmapViewOfFile,
    },
};
pub(super) struct Publisher {
    handle: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    len: usize,
}
impl Publisher {
    pub(super) fn new(page: &str, len: usize) -> (Self, Mapping) {
        let name = format!(r"Local\ACCOverlay-Test-{}-{}", std::process::id(), page);
        let wide: Vec<_> = name.encode_utf16().chain(Some(0)).collect();
        assert!(Mapping::open(&name, len).is_err());
        unsafe {
            let handle = CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                ptr::null(),
                PAGE_READWRITE,
                0,
                len as u32,
                wide.as_ptr(),
            );
            assert!(!handle.is_null());
            assert_ne!(GetLastError(), ERROR_ALREADY_EXISTS);
            let view = MapViewOfFile(handle, FILE_MAP_WRITE, 0, 0, len);
            assert!(!view.Value.is_null());
            (
                Self { handle, view, len },
                Mapping::open(&name, len).unwrap(),
            )
        }
    }
    pub(super) fn put(&mut self, i: usize, bytes: &[u8]) {
        assert!(i + bytes.len() <= self.len);
        unsafe {
            ptr::copy_nonoverlapping(
                bytes.as_ptr(),
                (self.view.Value as *mut c_void).cast::<u8>().add(i),
                bytes.len(),
            );
        }
    }
    fn string(&mut self, i: usize, s: &str) {
        self.put(
            i,
            &s.encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>(),
        );
    }
}
impl Drop for Publisher {
    fn drop(&mut self) {
        unsafe {
            UnmapViewOfFile(self.view);
            CloseHandle(self.handle);
        }
    }
}
#[test]
fn mapped_pages_drive_a_live_frame_and_reject_an_unknown_layout() {
    let (mut physics, p) = Publisher::new("physics", PHYSICS_SIZE);
    let (mut graphics, g) = Publisher::new("graphics", GRAPHICS_SIZE);
    let (mut info, i) = Publisher::new("static", STATIC_SIZE);
    info.string(0, "1.9");
    info.string(68, "ford_mustang_gt3");
    graphics.put(4, &2_i32.to_le_bytes());
    let mut source = GameSource::new(Simulator::Competizione);
    source.pages = Some(Pages {
        physics: p,
        graphics: g,
        info: i,
    });
    source.poll(0);
    assert_eq!(source.feed.snapshot(0).phase, Phase::Stale);
    graphics.put(0, &2_u32.to_le_bytes());
    physics.put(0, &6_u32.to_le_bytes());
    physics.put(204, &1_f32.to_le_bytes());
    physics.put(28, &176.5_f32.to_le_bytes());
    physics.put(16, &5_i32.to_le_bytes());
    physics.put(364, &0.75_f32.to_le_bytes());
    physics.put(88, &26.4_f32.to_le_bytes());
    physics.put(92, &f32::NAN.to_le_bytes());
    physics.put(96, &27.0_f32.to_le_bytes());
    graphics.put(1360, &(-275_i32).to_le_bytes());
    graphics.put(1396, &104_725_i32.to_le_bytes());
    graphics.put(148, &105_000_i32.to_le_bytes());
    graphics.put(140, &30_000_i32.to_le_bytes());
    graphics.put(152, &450_000_f32.to_le_bytes());
    graphics.put(1580, &653_i32.to_le_bytes());
    physics.put(184, &0.03125_f32.to_le_bytes());
    physics.put(640, &(-0.125_f32).to_le_bytes());
    physics.put(712, &88.5_f32.to_le_bytes());
    physics.put(740, &24.0_f32.to_le_bytes());
    physics.put(756, &31.0_f32.to_le_bytes());
    graphics.put(1572, &2_i32.to_le_bytes());
    source.poll(12);
    let active = source.feed.snapshot(17);
    assert_eq!(active.phase, Phase::Live);
    assert_eq!(active.car_model, "ford_mustang_gt3");
    assert_eq!(
        (active.tc_active, active.abs_active),
        (Some(true), Some(false))
    );
    let json = serde_json::to_value(&active).unwrap();
    let sample = &json["sample"];
    assert_eq!(sample["speedKmh"], 176.5);
    assert_eq!(sample["gear"], 4);
    assert_eq!(sample["clutch"], 0.25);
    assert_eq!(sample["pressurePsi"][2], 27.0);
    assert!(sample["pressurePsi"][1].is_null());
    assert_eq!(sample["deltaMs"], -275);
    assert_eq!(sample["sessionMs"], 450_000);
    assert_eq!(sample["gapAheadMs"], 653);
    assert_eq!(sample["suspensionMm"][0], 31.25);
    assert_eq!(sample["slipRatio"][0], -0.125);
    assert_eq!(sample["coolantC"], 88.5);
    assert_eq!(sample["padMm"][0], 24.0);
    assert_eq!(sample["discMm"][0], 31.0);
    assert_eq!(sample["currentTyreSet"], 2);
    assert!(sample["strategyTyreSet"].is_null());
    graphics.put(4, &3_i32.to_le_bytes());
    graphics.put(0, &3_u32.to_le_bytes());
    source.poll(25);
    let paused = source.feed.snapshot(25);
    assert_eq!(paused.tc_active, None);
    assert!(serde_json::to_value(&paused).unwrap()["sample"].is_null());
    info.string(0, "9.9");
    source.poll(260);
    assert_eq!(source.feed.snapshot(260).phase, Phase::Unsupported);
}

#[test]
fn original_assetto_corsa_reads_player_telemetry_and_rejects_acc_pages() {
    let (mut physics, p) = Publisher::new("ac-physics", AC_PHYSICS_END);
    let (mut graphics, g) = Publisher::new("ac-graphics", AC_GRAPHICS_END);
    let (mut info, i) = Publisher::new("ac-static", AC_STATIC_END);
    info.string(0, "1.7");
    info.string(30, "1.16.4");
    info.string(68, "ks_mclaren_570s");
    info.string(134, "ks_nurburgring");
    info.string(524, "layout_gp_a");
    info.put(412, &8_500_i32.to_le_bytes());
    info.put(680, &10_i32.to_le_bytes());

    graphics.put(4, &2_i32.to_le_bytes());
    graphics.put(8, &2_i32.to_le_bytes());
    graphics.put(132, &1_i32.to_le_bytes());
    graphics.put(136, &3_i32.to_le_bytes());
    graphics.put(140, &30_000_i32.to_le_bytes());
    graphics.put(148, &95_000_i32.to_le_bytes());
    graphics.string(176, "Semislicks (SM)");
    graphics.put(280, &1_f32.to_le_bytes());
    graphics.put(288, &3.5_f32.to_le_bytes());
    graphics.put(152, &60_000_f32.to_le_bytes());
    graphics.put(248, &0.25_f32.to_le_bytes());
    graphics.put(252, &100_f32.to_le_bytes());
    graphics.put(260, &(-50_f32).to_le_bytes());
    graphics.put(268, &1_i32.to_le_bytes());

    let mut source = GameSource::new(Simulator::AssettoCorsa);
    source.pages = Some(Pages {
        physics: p,
        graphics: g,
        info: i,
    });
    source.poll(0);
    assert_eq!(source.feed.snapshot(0).phase, Phase::Stale);
    assert_eq!(source.feed.track.1, "layout_gp_a");

    physics.put(0, &5_u32.to_le_bytes());
    physics.put(4, &0.5_f32.to_le_bytes());
    physics.put(8, &0.125_f32.to_le_bytes());
    physics.put(12, &25_f32.to_le_bytes());
    physics.put(16, &4_i32.to_le_bytes());
    physics.put(20, &5_500_i32.to_le_bytes());
    physics.put(28, &102.5_f32.to_le_bytes());
    physics.put(88, &28_f32.to_le_bytes());
    physics.put(152, &83_f32.to_le_bytes());
    physics.put(204, &0.1_f32.to_le_bytes());
    physics.put(252, &0.15_f32.to_le_bytes());
    physics.put(312, &(-0.174_f32).to_le_bytes());
    physics.put(564, &0.5_f32.to_le_bytes());
    physics.put(348, &200_f32.to_le_bytes());
    physics.put(364, &0.75_f32.to_le_bytes());
    graphics.put(0, &2_u32.to_le_bytes());
    source.poll(12);

    let active = source.feed.snapshot(12);
    assert_eq!(active.phase, Phase::Live);
    assert_eq!(active.car_model, "ks_mclaren_570s");
    assert_eq!((active.tc_active, active.abs_active), (None, None));
    let json = serde_json::to_value(&active).unwrap();
    let sample = &json["sample"];
    assert_eq!(sample["throttle"], 0.5);
    assert_eq!(sample["brake"], 0.125);
    assert_eq!(sample["fuelLiters"], 25.0);
    assert_eq!(sample["gear"], 3);
    assert_eq!(sample["rpm"], 5_500);
    assert_eq!(sample["maxRpm"], 8_500);
    assert_eq!(sample["speedKmh"], 102.5);
    assert_eq!(sample["pressurePsi"][0], 28.0);
    assert_eq!(sample["tyreTempC"][0], 83.0);
    assert_eq!(sample["brakeTempC"][0], 200.0);
    assert_eq!(sample["clutch"], 0.25);
    assert_eq!(sample["lap"], 2);
    assert_eq!(sample["position"], 3);
    assert_eq!(sample["currentLapMs"], 30_000);
    assert_eq!(sample["sessionMs"], 60_000);
    assert_eq!(sample["progress"], 0.25);
    assert_eq!(sample["flag"], "Синий флаг");
    assert_eq!(sample["deltaMs"], -174);
    assert_eq!(sample["ac"]["compound"], "Semislicks (SM)");
    assert_eq!(sample["ac"]["brakeBiasPct"], 50.0);
    assert_eq!(sample["ac"]["tcLimitPct"], 10.0);
    assert_eq!(sample["ac"]["peakBrakeC"][0], 200.0);
    assert_eq!(sample["ac"]["gripPct"], 100.0);
    assert_eq!(sample["ac"]["windMs"], 3.5);
    assert_eq!(sample["mandatoryPits"], 1);
    assert_eq!(sample["inPitLane"], false);
    assert_eq!(
        sample["cars"],
        serde_json::json!([{"id": 0, "x": 100.0, "y": -50.0, "player": true}])
    );
    for unavailable in [
        "radar",
        "validLap",
        "gapAheadMs",
        "currentTyreSet",
        "slipRatio",
        "coolantC",
    ] {
        assert!(sample[unavailable].is_null(), "{unavailable}");
    }

    graphics.put(4, &3_i32.to_le_bytes());
    graphics.put(0, &3_u32.to_le_bytes());
    source.poll_pages(24);
    let paused = source.feed.snapshot(24);
    assert_eq!(paused.phase, Phase::Paused);
    assert!(paused.sample.is_none());

    info.string(0, "1.9");
    source.poll(250);
    let incompatible = source.feed.snapshot(250);
    assert_eq!(incompatible.phase, Phase::Unsupported);
    assert!(incompatible.car_model.is_empty());
    assert!(incompatible.sample.is_none());
    assert!(source.pages.is_none());
}
