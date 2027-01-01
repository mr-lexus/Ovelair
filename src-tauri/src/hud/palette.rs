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

pub fn color(value: &serde_json::Value, default: Color) -> Color {
    value
        .as_str()
        .and_then(|s| u32::from_str_radix(s.strip_prefix('#')?, 16).ok())
        .unwrap_or(default)
}

pub fn tint(c: Color, lcd: bool) -> Color {
    // Preserve luminance contrast across all embedded fields of an LCD panel.
    if lcd {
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
    }
}
