//! ローカル座標の親子変換。兄弟は z の昇順、同値なら追加順に描く。
use super::super::frame::{Canvas, FrameError, ImageId, TextId};

#[derive(Debug, Copy, Clone)]
pub struct Transform {
    pub position: (f32, f32),
    pub degrees: f32,
    pub scale: (f32, f32),
}
impl Default for Transform {
    fn default() -> Self {
        Self {
            position: (0., 0.),
            degrees: 0.,
            scale: (1., 1.),
        }
    }
}

#[derive(Debug, Copy, Clone)]
pub enum Sprite {
    Image(ImageId),
    Text(TextId, u32),
}
#[derive(Default)]
pub struct Scene {
    pub transform: Transform,
    pub sprite: Option<Sprite>,
    children: Vec<(i32, Scene)>,
}
impl Scene {
    pub fn at(x: f32, y: f32, sprite: Option<Sprite>) -> Self {
        Self {
            transform: Transform {
                position: (x, y),
                ..Default::default()
            },
            sprite,
            ..Default::default()
        }
    }
    pub fn add(&mut self, z: i32, child: Scene) {
        let index = self.children.partition_point(|(order, _)| *order <= z);
        self.children.insert(index, (z, child));
    }
    pub fn draw(&self, canvas: &mut Canvas<'_>) -> Result<(), FrameError> {
        self.visit(canvas, 0)
    }
    fn visit(&self, c: &mut Canvas<'_>, depth: u16) -> Result<(), FrameError> {
        let Transform {
            position: (x, y),
            scale: (sx, sy),
            degrees,
        } = self.transform;
        if depth >= 128 || ![x, y, sx, sy, degrees].iter().all(|v| v.is_finite()) {
            return Err(FrameError::InvalidSize);
        }
        c.save();
        c.translate(x, y);
        if degrees != 0. {
            c.rotate(degrees);
        }
        if (sx, sy) != (1., 1.) {
            c.scale(sx, sy);
        }
        let result = (|| {
            match self.sprite {
                Some(Sprite::Image(id)) => c.image(id, 0., 0.)?,
                Some(Sprite::Text(id, color)) => c.text(id, 0., 0., color)?,
                None => (),
            }
            for (_, child) in &self.children {
                child.visit(c, depth + 1)?;
            }
            Ok(())
        })();
        c.restore();
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile_gui::frame::{CpuSurface, Rect};
    #[test]
    fn parent_transform_and_stable_layers_do_not_leak() {
        let mut s = CpuSurface::new(1, 1).unwrap();
        let g = s.resize(48., 32., 1.).unwrap();
        let mut root = Scene::at(4., 8., None);
        root.transform.scale = (2., 2.);
        for (z, color) in [
            (3, [255, 0, 0, 255]),
            (1, [0, 0, 255, 255]),
            (3, [0, 255, 0, 255]),
        ] {
            let image = s.resources().image(4, 4, &color.repeat(16)).unwrap();
            root.add(z, Scene::at(3., 2., Some(Sprite::Image(image))));
        }
        s.with_frame(
            g,
            Rect {
                x: 0.,
                y: 0.,
                width: 48.,
                height: 32.,
            },
            |c| {
                c.fill(0., 0., 48., 32., 0xff000000);
                root.draw(c)?;
                c.fill(2., 2., 2., 2., 0xffffffff);
                Ok(())
            },
        )
        .unwrap();
        let (bytes, stride) = s.pixels().unwrap();
        let pixel = |x: usize, y: usize| &bytes[y * stride + x * 4..][..4];
        assert_eq!(pixel(13, 15), [0, 255, 0, 255]);
        assert_eq!(pixel(3, 3), [255; 4]);
        assert_eq!(pixel(20, 21), [0, 0, 0, 255]);
    }
}
