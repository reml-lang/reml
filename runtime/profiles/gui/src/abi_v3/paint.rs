//! フレーム内の文字と小画像。記録順を保ち、一時資源を成否によらず返す。
use super::*;

#[cfg_attr(not(reml_gui_canvas), allow(dead_code))]
#[derive(Debug)]
pub(super) enum Command {
    Fill(Fill),
    Text {
        x: f32,
        baseline: f32,
        size: f64,
        argb: u32,
        label: String,
    },
    Image {
        x: f32,
        y: f32,
        width: u32,
        height: u32,
        scale: f32,
        rgba: Vec<u8>,
    },
    Scene(scene::Scene),
}

pub(super) fn append(owner: Value, command: Command) -> Result<(), GuiError> {
    // SAFETY: 所有表のロック中に検査した命令だけを記録する。
    unsafe {
        with_value_mut(owner, |value| {
            let GuiAbiValue::Canvas(recording) = value else {
                return Err(expired());
            };
            check_thread(&recording.window.application)?;
            #[cfg(all(reml_gui_canvas, reml_gui_desktop))]
            if let Some(composition) = &mut recording.composition {
                return composition.append(command);
            }
            recording.commands.push(command);
            Ok(())
        })
    }
    .ok_or_else(expired)?
}
fn field(item: Value, name: &std::ffi::CStr) -> Result<i64, GuiError> {
    unsafe {
        let v = crate::reml_field_access(item, name.as_ptr());
        if v.is_null() || crate::reml_get_type_tag(v) != crate::REML_TAG_INT {
            return Err(invalid());
        }
        Ok(crate::reml_unbox_i64(v))
    }
}
#[no_mangle]
pub extern "C" fn reml_profile_gui_paint_text_v3(owner: Value, item: Value) -> Value {
    invoke(
        || {
            let label = unsafe { string(crate::reml_field_access(item, c"label".as_ptr())) }
                .ok_or_else(invalid)?;
            let size = field(item, c"size")?;
            if !(1..=1024).contains(&size) || label.contains(['\0', '\r', '\n']) {
                return Err(invalid());
            }
            append(
                owner,
                Command::Text {
                    x: field(item, c"x")? as f32,
                    baseline: field(item, c"baseline")? as f32,
                    size: size as f64,
                    argb: field(item, c"argb")?.try_into().map_err(|_| invalid())?,
                    label,
                },
            )
        },
        |_| ptr::null_mut(),
    )
}
#[no_mangle]
pub extern "C" fn reml_profile_gui_paint_image_v3(owner: Value, item: Value) -> Value {
    invoke(
        || {
            let width = field(item, c"width")?;
            let height = field(item, c"height")?;
            let scale = field(item, c"scale")?;
            if !(1..=256).contains(&width)
                || !(1..=256).contains(&height)
                || !(1..=64).contains(&scale)
            {
                return Err(invalid());
            }
            let pixels = unsafe {
                let v = crate::reml_field_access(item, c"pixels".as_ptr());
                if v.is_null()
                    || !matches!(
                        crate::reml_get_type_tag(v),
                        crate::REML_TAG_ARRAY | crate::REML_TAG_LIST
                    )
                {
                    return Err(invalid());
                }
                crate::collections_list_abi::runtime_collect_ptr_list(v)
            };
            if pixels.len() != (width * height) as usize {
                return Err(invalid());
            }
            let mut rgba = Vec::with_capacity(pixels.len() * 4);
            for value in pixels {
                let argb = u32::try_from(unsafe { int(value) }.ok_or_else(invalid)?)
                    .map_err(|_| invalid())?;
                let [a, r, g, b] = argb.to_be_bytes();
                rgba.extend([r, g, b, a]);
            }
            append(
                owner,
                Command::Image {
                    x: field(item, c"x")? as f32,
                    y: field(item, c"y")? as f32,
                    width: width as u32,
                    height: height as u32,
                    scale: scale as f32,
                    rgba,
                },
            )
        },
        |_| ptr::null_mut(),
    )
}

#[cfg(all(reml_gui_canvas, reml_gui_desktop))]
#[derive(Default)]
pub(super) struct Assets {
    fonts: Vec<frame::FontId>,
    images: Vec<frame::ImageId>,
}

#[cfg(all(reml_gui_canvas, reml_gui_desktop))]
pub(super) struct Prepared<'a> {
    commands: &'a [Command],
    texts: Vec<frame::TextId>,
    images: Vec<frame::ImageId>,
}

#[cfg(all(reml_gui_canvas, reml_gui_desktop))]
impl Assets {
    pub(super) fn prepare<'a>(
        &mut self,
        r: &mut frame::Resources,
        commands: &'a [Command],
    ) -> Result<Prepared<'a>, frame::FrameError> {
        let mut texts = Vec::new();
        let mut images = Vec::new();
        for cmd in commands {
            match cmd {
                Command::Text { label, size, .. } => {
                    let font = r.font(None, *size)?;
                    self.fonts.push(font);
                    texts.push(r.text(font, label)?);
                }
                Command::Image {
                    width,
                    height,
                    rgba,
                    ..
                } => {
                    let id = r.image(*width, *height, rgba)?;
                    self.images.push(id);
                    images.push(id);
                }
                Command::Fill(_) | Command::Scene(_) => (),
            }
        }
        Ok(Prepared {
            commands,
            texts,
            images,
        })
    }

    pub(super) fn release(self, window: &Window) -> Result<(), GuiError> {
        if self.fonts.is_empty() && self.images.is_empty() {
            return Ok(());
        }
        window.with_resources(|r| {
            for font in self.fonts {
                r.remove_font(font);
            }
            for image in self.images {
                r.remove_image(image);
            }
            Ok(())
        })
    }
}

#[cfg(all(reml_gui_canvas, reml_gui_desktop))]
impl Prepared<'_> {
    pub(super) fn draw(&self, c: &mut frame::Canvas<'_>) -> Result<(), frame::FrameError> {
        let mut lines = self.texts.iter();
        let mut bitmaps = self.images.iter();
        for cmd in self.commands {
            match cmd {
                Command::Fill(f) => c.fill(f.x, f.y, f.width, f.height, f.argb),
                Command::Scene(scene) => scene.draw(c)?,
                Command::Text {
                    x, baseline, argb, ..
                } => c.text(
                    *lines.next().ok_or(frame::FrameError::Stale)?,
                    *x,
                    *baseline,
                    *argb,
                )?,
                Command::Image { x, y, scale, .. } => {
                    c.save();
                    c.translate(*x, *y);
                    c.scale(*scale, *scale);
                    let result = c.image(*bitmaps.next().ok_or(frame::FrameError::Stale)?, 0., 0.);
                    c.restore();
                    result?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(all(reml_gui_canvas, reml_gui_desktop))]
pub(super) fn execute(window: &Window, commands: &[Command]) -> Result<Option<()>, GuiError> {
    let mut resources = Assets::default();
    let result = (|| {
        let scene = if commands
            .iter()
            .any(|c| matches!(c, Command::Text { .. } | Command::Image { .. }))
        {
            window.with_resources(|r| resources.prepare(r, commands))?
        } else {
            Prepared {
                commands,
                texts: Vec::new(),
                images: Vec::new(),
            }
        };
        window.with_frame(None, |c| scene.draw(c))
    })();
    let cleanup = resources.release(window);
    if result.is_ok() {
        cleanup?;
    }
    result
}

#[cfg(all(test, reml_gui_canvas, reml_gui_desktop))]
#[test]
fn component_image_clips_at_local_origin_and_expires_after_release() {
    use crate::profile_gui::frame::{CpuSurface, Rect};
    let mut target = CpuSurface::new(3, 1).unwrap();
    let generation = target.resize(12., 8., 2.).unwrap();
    let full = Rect {
        x: 0.,
        y: 0.,
        width: 12.,
        height: 8.,
    };
    let part = Rect {
        x: 3.,
        y: 1.,
        width: 3.,
        height: 4.,
    };
    target
        .with_frame(generation, full, |c| {
            c.fill(0., 0., 12., 8., 0xff0000ff);
            Ok(())
        })
        .unwrap();
    target.take_damage();
    let mut assets = Assets::default();
    let commands = [Command::Image {
        x: -1.,
        y: 0.,
        width: 1,
        height: 1,
        scale: 6.,
        rgba: vec![255, 0, 0, 255],
    }];
    let layer = assets.prepare(target.resources(), &commands).unwrap();
    target
        .with_frame(generation, part, |c| {
            c.save();
            c.clip(3., 1., 3., 4.);
            c.translate(3., 1.);
            layer.draw(c)?;
            c.restore();
            Ok(())
        })
        .unwrap();
    let dirty = target.take_damage().unwrap();
    assert_eq!((dirty.x, dirty.y, dirty.width, dirty.height), (6, 2, 6, 8));
    let (pixels, stride) = target.pixels().unwrap();
    let pixel = |x: usize| &pixels[4 * stride + 4 * x..4 * stride + 4 * x + 4];
    assert_eq!(pixel(5), [0, 0, 255, 255]);
    assert_eq!(pixel(6), [255, 0, 0, 255]);
    assert_eq!(pixel(11), [255, 0, 0, 255]);
    assert_eq!(pixel(12), [0, 0, 255, 255]);
    assert!(target.resources().remove_image(assets.images[0]));
    assert!(target
        .with_frame(generation, part, |canvas| layer.draw(canvas))
        .is_err());
    assert!(target.take_damage().is_none());
}
