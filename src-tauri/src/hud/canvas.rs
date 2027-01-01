//! Android Canvas command stream. Coordinates are resolved here in scene units.
//! A single JNI call copies a frame to the view's direct buffer. This is never sent over the wire.
use crate::DrawResult as Result;
pub(super) use crate::palette::*;
use std::{cell::RefCell, rc::Rc};

type Buffer = Rc<RefCell<Vec<u8>>>;
pub struct Painter {
    bytes: Buffer,
    pub lcd: bool,
    pub value_scale: f32,
    pub label_scale: f32,
    pub opacity: f32,
    pub origin: (f32, f32, f32),
    // Widths measured once by Android Paint, in em, regular then bold.
    widths: [f32; 32],
}
pub(super) struct OpacityGroup(Buffer);

impl Drop for OpacityGroup {
    fn drop(&mut self) {
        self.0.borrow_mut().push(9);
    }
}

impl Painter {
    pub fn new(widths: [f32; 32]) -> Self {
        Self {
            bytes: Rc::new(RefCell::new(Vec::with_capacity(16384))),
            lcd: false,
            value_scale: 1.,
            label_scale: 1.,
            opacity: 1.,
            origin: (0., 0., 1.),
            widths,
        }
    }

    pub fn reset(&mut self) {
        self.bytes.borrow_mut().clear();
    }

    pub fn copy(&self, output: &mut [u8]) -> usize {
        let bytes = self.bytes.borrow();
        if let Some(to) = output.get_mut(..bytes.len()) {
            to.copy_from_slice(&bytes);
        }
        bytes.len()
    }

    pub fn transform(&mut self, x: f32, y: f32, scale: f32) {
        self.origin = (x, y, scale);
    }

    fn emit(&self, kind: u8, c: Color, args: &[f32]) {
        let mut dest = self.bytes.borrow_mut();
        let a = (self.opacity.clamp(0., 1.) * 255.).round() as u32;
        dest.push(kind);
        dest.extend_from_slice(&(a << 24 | tint(c, self.lcd)).to_le_bytes());
        for v in args {
            dest.extend_from_slice(&v.to_le_bytes());
        }
    }

    fn bounds(&self, x: f32, y: f32, w: f32, h: f32) -> [f32; 4] {
        let (ox, oy, s) = self.origin;
        [ox + x * s, oy + y * s, ox + (x + w) * s, oy + (y + h) * s]
    }

    pub fn group(&mut self, w: f32, h: f32, opacity: f32) -> Result<Option<OpacityGroup>> {
        if opacity >= 1. {
            return Ok(None);
        }
        self.emit(8, 0, &self.bounds(0., 0., w, h));
        Ok(Some(OpacityGroup(self.bytes.clone())))
    }

    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32, c: Color) {
        if w > 0. && h > 0. {
            self.emit(1, c, &self.bounds(x, y, w, h));
        }
    }

    pub fn rounded(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Color) {
        let [l, t, b, d] = self.bounds(x, y, w, h);
        self.emit(2, c, &[l, t, b, d, r * self.origin.2]);
    }

    pub fn outline(&self, w: f32, h: f32, r: f32, c: Color) {
        let [l, t, b, d] = self.bounds(0.5, 0.5, w - 1., h - 1.);
        self.emit(3, c, &[l, t, b, d, r * self.origin.2, self.origin.2]);
    }

    pub fn line(&self, a: (f32, f32), b: (f32, f32), width: f32, c: Color) {
        let (x, y, s) = self.origin;
        self.emit(
            4,
            c,
            &[
                x + a.0 * s,
                y + a.1 * s,
                x + b.0 * s,
                y + b.1 * s,
                width * s,
            ],
        );
    }

    pub fn circle(&self, x: f32, y: f32, r: f32, c: Color, fill: bool) {
        let (ox, oy, s) = self.origin;
        self.emit(
            if fill { 5 } else { 6 },
            c,
            &[ox + x * s, oy + y * s, r * s, s],
        );
    }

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
        let step = (w - 0.32 * h) / count as f32;
        self.emit(10, 0, &[self.origin.1 + (y + h) * self.origin.2]);
        for i in 0..count {
            self.rect(
                x + i as f32 * step,
                y,
                step - 1.5,
                h,
                if fraction * count as f64 >= (i + 1) as f64 {
                    on
                } else {
                    off
                },
            );
        }
        self.bytes.borrow_mut().push(9);
    }

    pub fn text_width(&mut self, text: &str, size: f32, bold: bool) -> Result<f32> {
        let base = if bold { 16 } else { 0 };
        Ok(text
            .chars()
            .map(|ch| {
                let idx = "0—KMHP/КМЧkmhpч."
                    .chars()
                    .position(|v| v == ch)
                    .unwrap_or(0);
                self.widths[base + idx] * size
            })
            .sum())
    }

    pub fn text(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        c: Color,
        bold: bool,
        center: bool,
    ) -> Result<()> {
        self.label(text, x, y, w, h, size, c, bold, u8::from(center))
    }

    pub fn right(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        c: Color,
        bold: bool,
    ) -> Result<()> {
        self.label(text, x, y, w, h, size, c, bold, 2)
    }

    fn label(
        &self,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        c: Color,
        bold: bool,
        align: u8,
    ) -> Result<()> {
        if text.is_empty() || w <= 0. || h <= 0. {
            return Ok(());
        }
        let [a, b, d, e] = self.bounds(x, y, w, h);
        let scale = if bold {
            self.value_scale
        } else {
            self.label_scale
        };
        self.emit(7, c, &[a, b, d, e, size * scale * self.origin.2]);
        let mut out = self.bytes.borrow_mut();
        out.push(align | if bold { 4 } else { 0 });
        let at = out.len();
        out.extend_from_slice(&[0, 0]);
        for ch in text.encode_utf16().take(u16::MAX as usize) {
            out.extend_from_slice(&ch.to_le_bytes());
        }
        let len = ((out.len() - at - 2) / 2) as u16;
        out[at..at + 2].copy_from_slice(&len.to_le_bytes());
        Ok(())
    }
}
