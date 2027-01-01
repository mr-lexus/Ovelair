use crate::{platform::Bounds, telemetry::Snapshot};
use acc_overlay::hud::{Data, GameSurface, Probe, Scene};
use serde_json::Value;
use std::{collections::HashMap, sync::Arc};
use windows::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    HWND_TOPMOST, SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowPos, ShowWindow,
};

pub struct DrivingHud {
    hwnd: isize,
    surface: Option<GameSurface>,
    visible: Option<Bounds>,
    scene: Scene,
    profile: Option<Arc<Value>>,
    car: String,
    aspect: f64,
    dpi: u32,
    needs_sample: bool,
    data: Data,
    source: Option<u64>,
    path: Option<u64>,
    last_sample: Option<u64>,
}
impl DrivingHud {
    pub fn new(hwnd: isize) -> Self {
        Self {
            hwnd,
            surface: None,
            visible: None,
            scene: Scene::default(),
            profile: None,
            car: String::new(),
            aspect: 0.,
            dpi: 0,
            needs_sample: false,
            data: Data::default(),
            source: None,
            path: None,
            last_sample: None,
        }
    }
    pub fn hide(&mut self) {
        if self.visible.take().is_some() {
            unsafe {
                ShowWindow(self.hwnd as _, SW_HIDE);
            }
        }
        self.data.history.clear();
        self.last_sample = None;
    }
    pub fn reset(&mut self) {
        self.hide();
        self.surface = None;
    }
    pub fn present(
        &mut self,
        profile: &Arc<Value>,
        s: &Snapshot,
        area: Bounds,
        dpi: u32,
        page_offset: u8,
        page_offsets: &HashMap<String, u8>,
    ) -> Result<bool, String> {
        let aspect = area.w as f64 / area.h as f64;
        let scene_changed = self
            .profile
            .as_ref()
            .is_none_or(|old| !Arc::ptr_eq(old, profile))
            || self.car != s.car_model
            || self.aspect != aspect;
        if scene_changed {
            self.scene = Scene::from_profile(
                profile,
                &s.car_model,
                aspect,
                profile["locale"].as_str().unwrap_or("ru"),
            )?;
            self.needs_sample = self.scene.widgets.iter().any(|w| w.kind == "extra");
            self.profile = Some(profile.clone());
            self.car.clone_from(&s.car_model);
            self.aspect = aspect;
        }
        self.scene.page_offset = page_offset;
        if self.scene.page_offsets != *page_offsets {
            self.scene.page_offsets.clone_from(page_offsets);
        }
        // DirectComposition retains the last frame for static guides and unchanged lamps.
        if !self.needs_sample
            && !scene_changed
            && self.visible == Some(area)
            && self.dpi == dpi
            && self.data.tc_active == s.tc_active
            && self.data.abs_active == s.abs_active
        {
            return Ok(false);
        }
        if self
            .surface
            .as_ref()
            .is_none_or(|g| g.size != (area.w, area.h))
        {
            self.surface = None;
            self.surface = Some(
                GameSurface::new(HWND(self.hwnd as _), area.w, area.h)
                    .map_err(|e| e.to_string())?,
            );
        }
        self.data.tc_active = s.tc_active;
        self.data.abs_active = s.abs_active;
        if self.needs_sample {
            let source_changed = self.source != Some(s.source_epoch);
            if source_changed
                || self
                    .last_sample
                    .zip(s.sample_ms)
                    .is_some_and(|(last, t)| t < last)
            {
                self.data.history.clear();
                self.last_sample = None;
            }
            if source_changed || self.path != s.track_path_id {
                self.data.track_path =
                    serde_json::to_value(&s.track_path).map_err(|e| e.to_string())?;
                self.path = s.track_path_id;
            }
            self.source = Some(s.source_epoch);
            s.hud_sample(&mut self.data.sample)?;
            if let Some(t) = s.sample_ms.filter(|t| {
                self.last_sample
                    .is_none_or(|last| t.saturating_sub(last) >= 40)
            }) {
                let ms = t as i64;
                while self
                    .data
                    .history
                    .front()
                    .is_some_and(|p| ms - p.time > 12000)
                {
                    self.data.history.pop_front();
                }
                let v = &self.data.sample;
                self.data.history.push_back(Probe {
                    time: ms,
                    throttle: v["throttle"].as_f64(),
                    brake: v["brake"].as_f64(),
                    clutch: v["clutch"].as_f64(),
                    tc: s.tc_active == Some(true),
                    abs: s.abs_active == Some(true),
                });
                self.last_sample = Some(t);
            }
        }
        self.surface
            .as_mut()
            .unwrap()
            .present(&self.scene, &self.data, dpi as f32)
            .map_err(|e| e.to_string())?;
        if self.visible != Some(area) {
            if unsafe {
                SetWindowPos(
                    self.hwnd as _,
                    HWND_TOPMOST,
                    area.x,
                    area.y,
                    area.w as i32,
                    area.h as i32,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                )
            } == 0
            {
                return Err(std::io::Error::last_os_error().to_string());
            }
            self.visible = Some(area);
        }
        self.dpi = dpi;
        Ok(true)
    }
}
