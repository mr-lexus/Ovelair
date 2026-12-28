use std::collections::HashMap;
use windows::{
    Win32::{
        Foundation::{HMODULE, HWND},
        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D::*,
            Direct3D11::*,
            DirectComposition::*,
            DirectWrite::*,
            Dxgi::{Common::*, *},
            Imaging::*,
        },
        System::Com::*,
    },
    core::{Interface, Result, w},
};
use windows_numerics::{Matrix3x2, Vector2};

use super::{Data, Region, Scene};

pub type Color = u32;
pub const WHITE: Color = 0xf6f8fc;
pub const MUTED: Color = 0xabb9cb;
pub const GOOD: Color = 0x47edb0;
pub const HOT: Color = 0xff6273;
pub const WARN: Color = 0xffbf4b;
pub const BLUE: Color = 0x62baff;
pub const DARK: Color = 0x0b0e13;

// Custom accents can be as dark as the instrument background.
pub fn contrast(bg: Color) -> Color {
    let lightness = ((bg >> 16) & 255) * 299 + ((bg >> 8) & 255) * 587 + (bg & 255) * 114;
    if lightness >= 145_000 { DARK } else { WHITE }
}

fn rgba(rgb: Color, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((rgb >> 16) & 255) as f32 / 255.,
        g: ((rgb >> 8) & 255) as f32 / 255.,
        b: (rgb & 255) as f32 / 255.,
        a,
    }
}
pub fn color(value: &serde_json::Value, default: Color) -> Color {
    value
        .as_str()
        .and_then(|s| u32::from_str_radix(s.strip_prefix('#')?, 16).ok())
        .unwrap_or(default)
}

pub struct Painter {
    target: ID2D1RenderTarget,
    brush: ID2D1SolidColorBrush,
    fonts: IDWriteFactory,
    opacity_layer: Option<ID2D1Layer>,
    formats: HashMap<(u32, bool, i32), IDWriteTextFormat>,
    pub lcd: bool,
    pub value_scale: f32,
    pub label_scale: f32,
    pub opacity: f32,
    pub origin: (f32, f32, f32),
}
pub(super) struct OpacityGroup(ID2D1RenderTarget);
impl Drop for OpacityGroup {
    fn drop(&mut self) {
        unsafe { self.0.PopLayer() }
    }
}

impl Painter {
    pub fn group(&mut self, width: f32, height: f32, opacity: f32) -> Result<Option<OpacityGroup>> {
        if opacity >= 1. {
            return Ok(None);
        }
        unsafe {
            if self.opacity_layer.is_none() {
                self.opacity_layer = Some(self.target.CreateLayer(None)?);
            }
            self.target.PushLayer(
                &D2D1_LAYER_PARAMETERS {
                    contentBounds: rect(0., 0., width, height),
                    opacity,
                    maskTransform: Matrix3x2 {
                        M11: 1.,
                        M22: 1.,
                        ..Default::default()
                    },
                    ..Default::default()
                },
                self.opacity_layer.as_ref(),
            );
        }
        Ok(Some(OpacityGroup(self.target.clone())))
    }
    pub fn outline(&self, width: f32, height: f32, radius: f32, c: Color) {
        unsafe {
            self.target.DrawRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: rect(0.5, 0.5, width - 1., height - 1.),
                    radiusX: radius,
                    radiusY: radius,
                },
                self.ink(c),
                1.,
                None,
            );
        }
    }
    unsafe fn new(target: ID2D1RenderTarget) -> Result<Self> {
        unsafe {
            let fonts = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let brush = target.CreateSolidColorBrush(&rgba(WHITE, 1.), None)?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            Ok(Self {
                target,
                brush,
                fonts,
                opacity_layer: None,
                formats: HashMap::new(),
                lcd: false,
                value_scale: 1.,
                label_scale: 1.,
                opacity: 1.,
                origin: (0., 0., 1.),
            })
        }
    }
    pub fn transform(&mut self, x: f32, y: f32, scale: f32) {
        self.origin = (x, y, scale);
        unsafe {
            self.target.SetTransform(&Matrix3x2 {
                M11: scale,
                M22: scale,
                M31: x,
                M32: y,
                ..Default::default()
            })
        }
    }
    // Shear the whole strip so adjacent LEDs keep parallel, level edges.
    pub fn rev_strip(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        count: u32,
        fraction: f64,
        on: Color,
        off: Color,
    ) {
        let (ox, oy, scale) = self.origin;
        let skew = 0.32;
        let step = (w - skew * h) / count as f32;
        let set = |shear: f32| unsafe {
            self.target.SetTransform(&Matrix3x2 {
                M11: scale,
                M22: scale,
                M21: -shear * scale,
                M31: ox + (y + h) * shear * scale,
                M32: oy,
                ..Default::default()
            })
        };
        set(skew);
        for i in 0..count {
            let lit = fraction * count as f64 >= (i + 1) as f64;
            self.rect(
                x + step * i as f32,
                y,
                step - 1.5,
                h,
                if lit { on } else { off },
            );
        }
        set(0.);
    }
    fn ink(&self, c: Color) -> &ID2D1SolidColorBrush {
        // Preserve luminance contrast across all embedded fields of an LCD panel.
        let c = if self.lcd {
            let luma = ((c >> 16) & 255) * 3 + ((c >> 8) & 255) * 6 + (c & 255);
            match luma {
                0..=170 => 0x10180f,
                171..=380 => 0x202d1a,
                381..=900 => 0x41542b,
                901..=1899 => 0xb4cd72,
                _ => 0xe3ff98,
            }
        } else {
            c
        };
        unsafe { self.brush.SetColor(&rgba(c, self.opacity)) };
        &self.brush
    }
    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32, c: Color) {
        if w > 0. && h > 0. {
            unsafe { self.target.FillRectangle(&rect(x, y, w, h), self.ink(c)) }
        }
    }
    pub fn rounded(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Color) {
        unsafe {
            self.target.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: rect(x, y, w, h),
                    radiusX: r,
                    radiusY: r,
                },
                self.ink(c),
            )
        }
    }
    pub fn line(&self, a: (f32, f32), b: (f32, f32), width: f32, c: Color) {
        unsafe {
            self.target.DrawLine(
                Vector2 { X: a.0, Y: a.1 },
                Vector2 { X: b.0, Y: b.1 },
                self.ink(c),
                width,
                None,
            )
        }
    }
    pub fn circle(&self, x: f32, y: f32, r: f32, c: Color, fill: bool) {
        let ellipse = D2D1_ELLIPSE {
            point: Vector2 { X: x, Y: y },
            radiusX: r,
            radiusY: r,
        };
        unsafe {
            if fill {
                self.target.FillEllipse(&ellipse, self.ink(c))
            } else {
                self.target.DrawEllipse(&ellipse, self.ink(c), 1., None)
            }
        }
    }
    pub fn text(
        &mut self,
        s: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        c: Color,
        bold: bool,
        center: bool,
    ) -> Result<()> {
        let align = if center {
            DWRITE_TEXT_ALIGNMENT_CENTER
        } else {
            DWRITE_TEXT_ALIGNMENT_LEADING
        };
        self.aligned_text(s, x, y, w, h, size, c, bold, align)
    }
    pub fn right(
        &mut self,
        s: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        c: Color,
        bold: bool,
    ) -> Result<()> {
        self.aligned_text(s, x, y, w, h, size, c, bold, DWRITE_TEXT_ALIGNMENT_TRAILING)
    }
    fn format(
        &mut self,
        size: f32,
        bold: bool,
        align: DWRITE_TEXT_ALIGNMENT,
    ) -> Result<IDWriteTextFormat> {
        let key = (size.to_bits(), bold, align.0);
        if !self.formats.contains_key(&key) {
            let format = unsafe {
                self.fonts.CreateTextFormat(
                    if bold {
                        w!("Bahnschrift")
                    } else {
                        w!("Segoe UI")
                    },
                    None,
                    if bold {
                        DWRITE_FONT_WEIGHT_BOLD
                    } else {
                        DWRITE_FONT_WEIGHT_SEMI_BOLD
                    },
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!(""),
                )?
            };
            unsafe {
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                format.SetTextAlignment(align)?;
            }
            self.formats.insert(key, format);
        }
        Ok(self.formats[&key].clone())
    }
    pub fn text_width(&mut self, s: &str, size: f32, bold: bool) -> Result<f32> {
        let utf16: Vec<_> = s.encode_utf16().collect();
        let format = self.format(size, bold, DWRITE_TEXT_ALIGNMENT_LEADING)?;
        self.measure_width(&utf16, &format)
    }

    fn measure_width(&self, text: &[u16], format: &IDWriteTextFormat) -> Result<f32> {
        let mut metrics = DWRITE_TEXT_METRICS::default();
        unsafe {
            self.fonts
                .CreateTextLayout(text, format, 4096., 256.)?
                .GetMetrics(&mut metrics)?;
        }
        Ok(metrics.width)
    }

    fn aligned_text(
        &mut self,
        s: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        c: Color,
        bold: bool,
        align: DWRITE_TEXT_ALIGNMENT,
    ) -> Result<()> {
        if s.is_empty() || w <= 0. || h <= 0. {
            return Ok(());
        }
        let utf16: Vec<_> = s.encode_utf16().collect();
        let scale = if bold {
            self.value_scale
        } else {
            self.label_scale
        };
        let mut size = size;
        if scale != 1. {
            // Measure the actual glyphs. Quantize fitted sizes to bound the format cache.
            let format = self.format(size, bold, align)?;
            let width_limit = size * w / self.measure_width(&utf16, &format)?.max(1.);
            let height_limit = h * if bold { 1. } else { 0.84 };
            size = ((size * scale).min(width_limit).min(height_limit) * 4.)
                .floor()
                .max(1.)
                / 4.;
        }
        let format = self.format(size, bold, align)?;
        // Centre Bahnschrift's cap height within the numeric readout.
        let y = if bold { y - size * 0.065 } else { y };
        unsafe {
            self.target.DrawText(
                &utf16,
                &format,
                &rect(x, y, w, h),
                self.ink(c),
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            )
        }
        Ok(())
    }
    pub fn render(
        &mut self,
        scene: &Scene,
        data: &Data,
        w: f32,
        h: f32,
        dpi: f32,
    ) -> Result<Vec<Region>> {
        unsafe {
            self.target.SetDpi(dpi, dpi);
            self.target.BeginDraw();
            self.target.Clear(Some(&rgba(0, 0.)));
        }
        let regions = super::draw(self, scene, data, w, h);
        unsafe {
            self.target.EndDraw(None, None)?;
        }
        regions
    }
}
fn rect(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
fn props() -> D2D1_RENDER_TARGET_PROPERTIES {
    D2D1_RENDER_TARGET_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        ..Default::default()
    }
}

// Tauri worker threads may already own a different COM apartment.
struct Apartment(bool);
impl Apartment {
    fn enter() -> Result<Self> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr == windows::Win32::Foundation::RPC_E_CHANGED_MODE {
            return Ok(Self(false));
        }
        hr.ok()?;
        Ok(Self(true))
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}

pub fn bitmap(
    scene: &Scene,
    data: &Data,
    width: u32,
    height: u32,
    scale: f32,
) -> Result<(Vec<u8>, Vec<Region>)> {
    let _apartment = Apartment::enter()?;
    unsafe {
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let bmp = wic.CreateBitmap(
            width,
            height,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapCacheOnLoad,
        )?;
        let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let target = factory.CreateWicBitmapRenderTarget(&bmp, &props())?;
        let regions = Painter::new(target)?.render(
            scene,
            data,
            width as f32 / scale,
            height as f32 / scale,
            96. * scale,
        )?;
        let mut pixels = vec![0; width as usize * height as usize * 4];
        bmp.CopyPixels(std::ptr::null(), width * 4, &mut pixels)?;
        for p in pixels.chunks_exact_mut(4) {
            p.swap(0, 2);
            let alpha = u32::from(p[3]);
            if alpha != 0 && alpha != 255 {
                for c in &mut p[..3] {
                    *c = ((u32::from(*c) * 255 + alpha / 2) / alpha).min(255) as u8;
                }
            }
        }
        Ok((pixels, regions))
    }
}

pub struct GameSurface {
    painter: Painter,
    chain: IDXGISwapChain1,
    _visual: IDCompositionVisual,
    _target: IDCompositionTarget,
    _composition: IDCompositionDevice,
    pub size: (u32, u32),
    _apartment: Apartment,
}
impl GameSurface {
    pub fn new(hwnd: HWND, width: u32, height: u32) -> Result<Self> {
        let apartment = Apartment::enter()?;
        unsafe {
            let mut device = None;
            let make_device = |driver, device: &mut Option<ID3D11Device>| {
                D3D11CreateDevice(
                    None,
                    driver,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(device),
                    None,
                    None,
                )
            };
            make_device(D3D_DRIVER_TYPE_HARDWARE, &mut device)
                .or_else(|_| make_device(D3D_DRIVER_TYPE_WARP, &mut device))?;
            let device = device.unwrap();
            let dxgi: IDXGIDevice = device.cast()?;
            let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let chain = factory.CreateSwapChainForComposition(
                &device,
                &DXGI_SWAP_CHAIN_DESC1 {
                    Width: width,
                    Height: height,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    BufferCount: 2,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                    AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                    Scaling: DXGI_SCALING_STRETCH,
                    ..Default::default()
                },
                None,
            )?;
            let comp: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
            let target = comp.CreateTargetForHwnd(hwnd, true)?;
            let visual = comp.CreateVisual()?;
            visual.SetContent(&chain)?;
            target.SetRoot(&visual)?;
            comp.Commit()?;
            let surface: IDXGISurface = chain.GetBuffer(0)?;
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let painter = Painter::new(d2d.CreateDxgiSurfaceRenderTarget(&surface, &props())?)?;
            Ok(Self {
                painter,
                chain,
                _visual: visual,
                _target: target,
                _composition: comp,
                size: (width, height),
                _apartment: apartment,
            })
        }
    }
    pub fn present(&mut self, scene: &Scene, data: &Data, dpi: f32) -> Result<()> {
        let scale = dpi / 96.;
        self.painter.render(
            scene,
            data,
            self.size.0 as f32 / scale,
            self.size.1 as f32 / scale,
            dpi,
        )?;
        unsafe { self.chain.Present(0, DXGI_PRESENT(0)).ok() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WS_EX_NOREDIRECTIONBITMAP, WS_POPUP,
    };

    #[test]
    fn composition_buffer_and_preview_place_same_marker_within_one_pixel() {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP,
                class.as_ptr(),
                std::ptr::null(),
                WS_POPUP,
                0,
                0,
                200,
                120,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            );
            assert!(!hwnd.is_null());
            let scene:Scene=serde_json::from_value(json!({"widgets":[{"type":"guide","id":"g","at":{"x":0.37,"y":0.58},"color":"#55aaee"}]})).unwrap();
            let data = Data::default();
            for (w, h, dpi) in [(1920, 1080, 96.), (3440, 1440, 144.)] {
                let mut gpu = GameSurface::new(HWND(hwnd), w, h).unwrap();
                gpu.painter
                    .render(
                        &scene,
                        &data,
                        w as f32 * 96. / dpi,
                        h as f32 * 96. / dpi,
                        dpi,
                    )
                    .unwrap();
                let (rgba, _) = bitmap(&scene, &data, w, h, dpi / 96.).unwrap();
                let src: ID3D11Texture2D = gpu.chain.GetBuffer(0).unwrap();
                let device = src.GetDevice().unwrap();
                let ctx = device.GetImmediateContext().unwrap();
                let mut desc = D3D11_TEXTURE2D_DESC::default();
                src.GetDesc(&mut desc);
                desc.Usage = D3D11_USAGE_STAGING;
                desc.BindFlags = 0;
                desc.MiscFlags = 0;
                desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                let mut staging = None;
                device
                    .CreateTexture2D(&desc, None, Some(&mut staging))
                    .unwrap();
                let staging = staging.unwrap();
                ctx.CopyResource(&staging, &src);
                let mut map = D3D11_MAPPED_SUBRESOURCE::default();
                ctx.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut map))
                    .unwrap();
                let pixels = std::slice::from_raw_parts(
                    map.pData as *const u8,
                    map.RowPitch as usize * h as usize,
                );
                let (cx, cy) = (
                    (w as f32 * 0.37).round() as usize,
                    (h as f32 * 0.58).round() as usize,
                );
                let center = cy * map.RowPitch as usize + 4 * cx;
                assert_eq!(&pixels[center..center + 4], &[238, 170, 85, 255]);
                assert_eq!(pixels[3], 0);
                for y in cy - 9..=cy + 9 {
                    let extent = |row: &[u8]| {
                        (cx - 9..=cx + 9)
                            .filter(|x| row[x * 4 + 3] > 127)
                            .collect::<Vec<_>>()
                    };
                    let cpu = extent(&rgba[y * w as usize * 4..]);
                    let native = extent(&pixels[y * map.RowPitch as usize..]);
                    if let (Some(a), Some(b)) = (cpu.first(), native.first()) {
                        assert!(a.abs_diff(*b) <= 1);
                    }
                    assert!(cpu.len().abs_diff(native.len()) <= 2);
                }
                ctx.Unmap(&staging, 0);
                gpu.present(&scene, &data, dpi).unwrap();
            }
            DestroyWindow(hwnd);
        }
    }
}
