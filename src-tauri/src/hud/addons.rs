use super::{Data, Scene, Widget, graphics::Painter};
use crate::DrawResult as Result;

// Register build-time extensions here. See docs/widgets.md.
pub(super) fn draw(
    _p: &mut Painter,
    _scene: &Scene,
    _widget: &Widget,
    _data: &Data,
    _width: f32,
    _height: f32,
) -> Result<bool> {
    Ok(false)
}
