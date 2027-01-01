use serde::Serialize;
use std::{ffi::c_void, io, ptr};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, HWND, LPARAM, POINT, RECT},
    Graphics::Gdi::ClientToScreen,
    System::{
        Memory::{
            FILE_MAP_READ, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, OpenFileMappingW,
            UnmapViewOfFile,
        },
        Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
    },
    UI::WindowsAndMessaging::{
        EnumWindows, GetClientRect, GetForegroundWindow, GetWindowThreadProcessId, HWND_TOP,
        IsIconic, IsWindow, IsWindowVisible, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SetForegroundWindow, SetWindowPos,
    },
};
pub const PHYSICS_SIZE: usize = 800;
pub const GRAPHICS_SIZE: usize = 1588;
pub const STATIC_SIZE: usize = 820;
pub const AC_PHYSICS_END: usize = 568;
pub const AC_GRAPHICS_END: usize = 296;
pub const AC_STATIC_END: usize = 684;

pub struct Mapping {
    handle: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    len: usize,
}
impl Mapping {
    pub fn open(name: &str, len: usize) -> io::Result<Self> {
        let wide: Vec<_> = name.encode_utf16().chain(Some(0)).collect();
        unsafe {
            let handle = OpenFileMappingW(FILE_MAP_READ, 0, wide.as_ptr());
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            let view = MapViewOfFile(handle, FILE_MAP_READ, 0, 0, len);
            if view.Value.is_null() {
                let e = io::Error::last_os_error();
                CloseHandle(handle);
                return Err(e);
            }
            Ok(Self { handle, view, len })
        }
    }
    fn copy(&self, out: &mut [u8]) {
        debug_assert!(out.len() <= self.len);
        for (i, byte) in out.iter_mut().enumerate() {
            // The producer is another process and can update either page independently.
            *byte = unsafe { ptr::read_volatile(self.view.Value.cast::<u8>().add(i)) };
        }
    }
    pub fn stable<const N: usize>(&self) -> Option<[u8; N]> {
        assert!(N <= self.len);
        let mut first = [0; N];
        let mut second = [0; N];
        for _ in 0..3 {
            self.copy(&mut first);
            std::sync::atomic::fence(std::sync::atomic::Ordering::Acquire);
            self.copy(&mut second);
            if first == second {
                return Some(first);
            }
        }
        None
    }
}
impl Drop for Mapping {
    fn drop(&mut self) {
        unsafe {
            UnmapViewOfFile(self.view);
            CloseHandle(self.handle);
        }
    }
}
pub struct Pages {
    pub physics: Mapping,
    pub graphics: Mapping,
    pub info: Mapping,
}
impl Pages {
    pub fn open(simulator: Simulator) -> io::Result<Self> {
        let (physics, graphics, info) = match simulator {
            Simulator::AssettoCorsa => (AC_PHYSICS_END, AC_GRAPHICS_END, AC_STATIC_END),
            Simulator::Competizione => (PHYSICS_SIZE, GRAPHICS_SIZE, STATIC_SIZE),
        };
        Ok(Self {
            physics: Mapping::open(r"Local\acpmf_physics", physics)?,
            graphics: Mapping::open(r"Local\acpmf_graphics", graphics)?,
            info: Mapping::open(r"Local\acpmf_static", info)?,
        })
    }
}
pub fn wide_field(bytes: &[u8]) -> String {
    let words: Vec<_> = bytes
        .chunks_exact(2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .take_while(|&w| w != 0)
        .collect();
    String::from_utf16_lossy(&words).trim().to_string()
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Simulator {
    AssettoCorsa,
    Competizione,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Game {
    pub hwnd: isize,
    pub simulator: Option<Simulator>,
}

pub fn window_path(hwnd: isize) -> Option<String> {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd as HWND, &mut pid) };
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return None;
    }
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len) };
    unsafe { CloseHandle(process) };
    (ok != 0).then(|| String::from_utf16_lossy(&buf[..len as usize]))
}

impl Game {
    fn from_window(hwnd: HWND) -> Option<Self> {
        if unsafe { IsWindowVisible(hwnd) } == 0 {
            return None;
        }
        let path = window_path(hwnd as isize)?;
        let name = path.rsplit('\\').next()?;
        let simulator = if name.eq_ignore_ascii_case("AC2-Win64-Shipping.exe") {
            Simulator::Competizione
        } else if name.eq_ignore_ascii_case("acs.exe") || name.eq_ignore_ascii_case("acs_x86.exe") {
            Simulator::AssettoCorsa
        } else {
            return None;
        };
        Some(Self {
            hwnd: hwnd as isize,
            simulator: Some(simulator),
        })
    }

    pub fn find(self) -> Self {
        let foreground = foreground_window();
        if foreground != self.hwnd
            && let Some(game) = Self::from_window(foreground as HWND)
        {
            return game;
        }
        if self.exists() && unsafe { IsWindowVisible(self.hwnd as HWND) } != 0 {
            return self;
        }
        unsafe extern "system" fn visit(hwnd: HWND, param: LPARAM) -> i32 {
            if let Some(game) = Game::from_window(hwnd) {
                unsafe { *(param as *mut Game) = game };
                return 0;
            }
            1
        }
        let mut game = Self::default();
        unsafe {
            EnumWindows(Some(visit), (&mut game as *mut Self) as LPARAM);
        }
        game
    }
    pub fn exists(self) -> bool {
        self.hwnd != 0 && unsafe { IsWindow(self.hwnd as HWND) } != 0
    }
    pub fn bounds(self) -> Option<Bounds> {
        let hwnd = self.hwnd as HWND;
        let mut r = RECT::default();
        let mut origin = POINT::default();
        unsafe {
            if !self.exists()
                || IsIconic(hwnd) != 0
                || GetClientRect(hwnd, &mut r) == 0
                || ClientToScreen(hwnd, &mut origin) == 0
                || r.right <= 0
                || r.bottom <= 0
            {
                return None;
            }
        }
        Some(Bounds {
            x: origin.x,
            y: origin.y,
            w: r.right as u32,
            h: r.bottom as u32,
        })
    }
    pub fn foreground(self) -> bool {
        self.hwnd != 0 && foreground_window() == self.hwnd
    }
    pub fn raise_for_edit(self) -> io::Result<()> {
        let ok = unsafe {
            SetWindowPos(
                self.hwnd as HWND,
                HWND_TOP,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_ASYNCWINDOWPOS,
            )
        };
        if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }
    pub fn focus(self) {
        if self.exists() {
            unsafe {
                SetForegroundWindow(self.hwnd as *mut c_void);
            }
        }
    }
}

pub fn foreground_window() -> isize {
    (unsafe { GetForegroundWindow() }) as isize
}
