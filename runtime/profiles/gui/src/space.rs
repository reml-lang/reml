//! 立体の場面を表す値。描画機能を組み込まない構成でも、同じ規則で調べる。
// libraries/native/libraries/libdraw/include/draw/scene.h と同じ値。
pub const VERTEX_FLOATS: usize = 6;
pub const INSTANCE_FLOATS: usize = 18;
pub const LIGHT_FLOATS: usize = 7;
pub const MAX_LIGHTS: usize = 8;

/// 視点と光。行列は行優先、色は 0〜1 の sRGB。
#[derive(Clone, Debug)]
pub struct View {
    pub matrix: [f32; 16],
    pub fov_y: f32,
    pub near: f32,
    pub far: f32,
    pub ambient: f32,
    pub background: [f32; 3],
    pub lights: Vec<f32>,
}

/// 位置3・法線3の頂点と、三角形の添字。
#[derive(Debug, PartialEq)]
pub struct Geometry {
    vertices: Vec<f32>,
    indices: Vec<u32>,
}
impl Geometry {
    pub fn new(vertices: Vec<f32>, indices: Vec<u32>) -> Result<Self, Invalid> {
        let count = vertices.len() / VERTEX_FLOATS;
        let finite = vertices.iter().all(|v| v.is_finite());
        if vertices.is_empty()
            || indices.is_empty()
            || vertices.len() % VERTEX_FLOATS != 0
            || indices.len() % 3 != 0
            || indices.len() > i32::MAX as usize
            || !finite
            || indices.iter().any(|&i| i as usize >= count)
        {
            return Err(Invalid);
        }
        Ok(Self { vertices, indices })
    }
    pub fn vertices(&self) -> &[f32] {
        &self.vertices
    }
    pub fn indices(&self) -> &[u32] {
        &self.indices
    }
}

/// 描けない値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Invalid;
impl From<Invalid> for super::GuiError {
    fn from(_: Invalid) -> Self {
        Self::new(
            super::GuiErrorKind::InvalidOptions,
            "profile.gui.invalid_scene",
            "立体の場面に、描けない値が含まれています。",
        )
    }
}

/// メッシュの中身を除いて、描ける値かを調べる。
pub fn check<'a>(
    view: &View,
    instances: impl IntoIterator<Item = &'a [f32]>,
) -> Result<(), Invalid> {
    let finite = |values: &[f32]| values.iter().all(|v| v.is_finite());
    let scalars = [view.fov_y, view.near, view.far, view.ambient];
    let valid = finite(&view.matrix)
        && finite(&scalars)
        && finite(&view.background)
        && finite(&view.lights)
        && view.fov_y > 0.
        && view.fov_y < std::f32::consts::PI
        && view.near > 0.
        && view.far > view.near
        && view.ambient >= 0.
        && view.lights.len() % LIGHT_FLOATS == 0
        && view.lights.len() / LIGHT_FLOATS <= MAX_LIGHTS
        && instances
            .into_iter()
            .all(|places| places.len() % INSTANCE_FLOATS == 0 && finite(places));
    valid.then_some(()).ok_or(Invalid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_broken_geometry() {
        for (vertices, indices) in [
            (vec![], vec![0, 1, 2]),
            (vec![0.; 17], vec![0, 1, 2]),
            (vec![0.; 18], vec![0, 1]),
            (vec![0.; 18], vec![0, 1, 3]),
            (vec![f32::NAN; 18], vec![0, 1, 2]),
        ] {
            assert_eq!(Geometry::new(vertices, indices), Err(Invalid));
        }
    }
}
