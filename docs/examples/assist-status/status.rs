use super::super::{Data, Scene, Widget, graphics::Painter};
use crate::DrawResult as Result;

pub(super) fn draw(
    p: &mut Painter,
    scene: &Scene,
    widget: &Widget,
    data: &Data,
    width: f32,
    height: f32,
) -> Result<bool> {
    let signal = match (data.tc_active == Some(true), data.abs_active == Some(true)) {
        (true, true) => "TC + ABS",
        (true, false) => "TC",
        (false, true) => "ABS",
        _ if scene.editing => "TC / ABS",
        _ => return Ok(false),
    };
    let caption = widget.options["caption"].as_str().unwrap_or("Электроника");
    p.rounded(0., 0., width, height, 4., 0x142016);
    p.text(
        &format!("{} · {signal}", scene.tr(caption)),
        4.,
        0.,
        width - 8.,
        height,
        12.,
        0xe6f1e0,
        false,
        true,
    )?;
    Ok(true)
}
