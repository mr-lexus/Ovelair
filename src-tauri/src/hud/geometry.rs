use super::Widget;
use serde::Deserialize;

#[derive(Clone, Copy, Deserialize, Debug)]
pub struct Frame {
    pub width: f32,
    pub height: f32,
}

pub(super) struct Bounds {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub scale: f32,
    pub insets: [f32; 4],
}

// Keep a small widget out of an unsafe strip. Larger widgets can extend their
// background into the strip, but all labels and instruments use the inner box.
fn axis(anchor: f32, extent: f32, screen: f32, start: f32, end: f32) -> (f32, f32, f32) {
    let start = start.clamp(0., screen * 0.45);
    let end = end.clamp(0., screen * 0.45);
    let remaining = (screen - extent).max(0.);
    let keep = (extent * 0.5).min(screen - start - end);
    let min = (start + keep - extent).max(0.);
    let max = (screen - end - keep).min(remaining).max(min);
    let position = (anchor * remaining).clamp(min, max);
    (
        position,
        (start - position).max(0.),
        (position + extent - (screen - end)).max(0.),
    )
}

pub(super) fn bounds(
    w: &Widget,
    (bw, bh): (f32, f32),
    (screen_w, screen_h): (f32, f32),
    safe: [f32; 4],
) -> Bounds {
    let scale = w.scale.unwrap_or(1.).clamp(0.05, 64.);
    if w.kind != "extra" {
        return Bounds {
            x: w.at.x * screen_w - bw * scale * 0.5,
            y: w.at.y * screen_h - bh * scale * 0.5,
            width: bw * scale,
            height: bh * scale,
            scale,
            insets: [0.; 4],
        };
    }
    let (screen_w, screen_h) = (screen_w.max(1.), screen_h.max(1.));
    let (width, height) = if let Some(frame) = w.frame {
        (
            (screen_w * frame.width).clamp(1., screen_w),
            (screen_h * frame.height).clamp(1., screen_h),
        )
    } else {
        // Only fit the displayed size. The saved scale survives screen rotation.
        let fit = scale.min(screen_w / bw).min(screen_h / bh);
        ((bw * fit).min(screen_w), (bh * fit).min(screen_h))
    };
    let (x, left, right) = axis(w.at.x, width, screen_w, safe[0], safe[2]);
    let (y, top, bottom) = axis(w.at.y, height, screen_h, safe[1], safe[3]);
    let scale = ((width - left - right) / bw).min((height - top - bottom) / bh);
    Bounds {
        x,
        y,
        width,
        height,
        scale,
        insets: [left, top, right, bottom],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Point;

    fn weather() -> Widget {
        Widget {
            kind: "extra".into(),
            key: "conditions".into(),
            at: Point { x: 1., y: 0.5 },
            scale: Some(4.),
            ..Default::default()
        }
    }

    #[test]
    fn proportional_size_survives_rotation() {
        let w = weather();
        let rect = bounds(&w, (194., 90.), (960., 432.), [0.; 4]);
        assert_eq!(
            (rect.x, rect.y, rect.width, rect.height, rect.scale),
            (184., 36., 776., 360., 4.)
        );
        let portrait = bounds(&w, (194., 90.), (432., 960.), [0.; 4]);
        assert!((portrait.width - 432.).abs() < 0.001);
        assert!((portrait.height / portrait.width - 90. / 194.).abs() < 0.001);
        assert_eq!(w.scale, Some(4.));
    }

    #[test]
    fn full_width_frame_and_local_insets() {
        let mut w = weather();
        w.frame = Some(Frame {
            width: 1.,
            height: 0.25,
        });
        let screen = (960., 432.);
        let safe = [34., 20., 12., 0.];
        let rect = bounds(&w, (194., 90.), screen, safe);
        assert_eq!(
            (rect.x, rect.y, rect.width, rect.height),
            (0., 162., 960., 108.)
        );
        assert_eq!(rect.insets, [34., 0., 12., 0.]);
        assert_eq!(rect.scale, 1.2);
        w.frame = Some(Frame {
            width: 0.5,
            height: 1.,
        });
        let rect = bounds(&w, (194., 90.), screen, safe);
        assert_eq!(rect.insets, [0., 20., 12., 0.]);
        assert_eq!(rect.x, 480.);
    }

    #[test]
    fn tiny_widget_remains_visible_next_to_cutout() {
        let mut w = weather();
        w.frame = Some(Frame {
            width: 0.01,
            height: 0.01,
        });
        let rect = bounds(&w, (194., 90.), (960., 432.), [0., 0., 48., 0.]);
        assert!(rect.scale.is_finite() && rect.scale > 0.);
        assert!(rect.x < 912.);
    }
}
