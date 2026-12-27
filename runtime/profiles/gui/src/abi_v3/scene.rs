//! 立体の場面を読む。メッシュは参照だけを保持し、初めて見る値のときに中身を読む。
use super::*;

/// 描画するまで Reml の値を保持する。
#[derive(Debug)]
struct Held(Value);
impl Held {
    /// # Safety
    /// 有効な Reml の値を渡す。
    unsafe fn new(value: Value) -> Self {
        unsafe { crate::inc_ref(value) };
        Self(value)
    }
}
impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: new で増やした参照を1回だけ返す。
        unsafe { crate::dec_ref(self.0) }
    }
}

#[derive(Debug)]
struct Item {
    lists: std::rc::Rc<(Held, Held)>,
    instances: Vec<f32>,
}

#[derive(Debug)]
pub(super) struct Scene {
    view: space::View,
    items: Vec<Item>,
}

unsafe fn float(value: Value) -> Result<f32, GuiError> {
    unsafe {
        if value.is_null() || crate::reml_get_type_tag(value) != crate::REML_TAG_FLOAT {
            return Err(invalid());
        }
        Ok(crate::reml_unbox_float(value) as f32)
    }
}
unsafe fn floats(list: Value) -> Result<Vec<f32>, GuiError> {
    unsafe { elements(list)?.into_iter().map(|v| float(v)).collect() }
}
unsafe fn geometry(vertices: Value, indices: Value) -> Result<space::Geometry, GuiError> {
    unsafe {
        let indices = elements(indices)?
            .into_iter()
            .map(|v| u32::try_from(int(v).ok_or_else(invalid)?).map_err(|_| invalid()))
            .collect::<Result<_, _>>()?;
        space::Geometry::new(floats(vertices)?, indices).map_err(GuiError::from)
    }
}

impl Scene {
    unsafe fn read(value: Value) -> Result<Self, GuiError> {
        unsafe {
            let get = |name: &std::ffi::CStr| crate::reml_field_access(value, name.as_ptr());
            let background = u32::try_from(int(get(c"background")).ok_or_else(invalid)?)
                .map_err(|_| invalid())?;
            let [_, r, g, b] = background.to_be_bytes();
            let view = space::View {
                matrix: floats(get(c"view"))?.try_into().map_err(|_| invalid())?,
                fov_y: float(get(c"fov_y"))?,
                near: float(get(c"near"))?,
                far: float(get(c"far"))?,
                ambient: float(get(c"ambient"))?,
                background: [r, g, b].map(|c| f32::from(c) / 255.),
                lights: floats(get(c"lights"))?,
            };
            let items = elements(get(c"meshes"))?
                .into_iter()
                .map(|mesh| {
                    let field =
                        |name: &std::ffi::CStr| crate::reml_field_access(mesh, name.as_ptr());
                    let (vertices, indices) = (field(c"vertices"), field(c"indices"));
                    if vertices.is_null() || indices.is_null() {
                        return Err(space::Invalid.into());
                    }
                    Ok(Item {
                        lists: std::rc::Rc::new((Held::new(vertices), Held::new(indices))),
                        instances: floats(field(c"instances"))?,
                    })
                })
                .collect::<Result<_, GuiError>>()?;
            Ok(Self { view, items })
        }
    }

    /// 仮想提供元では描かずに、中身だけを調べる。
    fn inspect(&self) -> Result<(), GuiError> {
        space::check(&self.view, self.items.iter().map(|i| &i.instances[..]))?;
        for item in &self.items {
            // SAFETY: Held が両方のリストを保持している。
            unsafe { geometry(item.lists.0 .0, item.lists.1 .0)? };
        }
        Ok(())
    }

    #[cfg(all(reml_gui_canvas, reml_gui_desktop))]
    pub(super) fn draw(&self, canvas: &mut frame::Canvas<'_>) -> Result<(), frame::FrameError> {
        let loads: Vec<_> = self
            .items
            .iter()
            .map(|item| {
                // SAFETY: Held が両方のリストを保持している。
                move || {
                    unsafe { geometry(item.lists.0 .0, item.lists.1 .0) }
                        .map_err(|_| frame::FrameError::InvalidScene)
                }
            })
            .collect();
        let items: Vec<_> = self
            .items
            .iter()
            .zip(&loads)
            .map(|(item, load)| frame::scene::Item {
                source: frame::scene::Source {
                    key: (item.lists.0 .0 as usize, item.lists.1 .0 as usize),
                    hold: item.lists.clone(),
                    load,
                },
                instances: &item.instances,
            })
            .collect();
        canvas.scene(&self.view, &items)
    }
}

#[no_mangle]
pub extern "C" fn reml_profile_gui_paint_scene_v4(owner: Value, scene: Value) -> Value {
    invoke(
        || {
            // SAFETY: 呼び出し中は引数のレコードが有効。以後に使うリストは Held が保持する。
            let scene = unsafe { Scene::read(scene)? };
            // SAFETY: 所有表に登録した描画先だけを読む。
            let simulated = unsafe {
                with_value_ref(owner, |value| {
                    matches!(value, GuiAbiValue::Canvas(recording)
                        if recording.window.application.provider == GraphicsProfileProvider::Conformance)
                })
            };
            if simulated == Some(true) {
                scene.inspect()?;
            }
            paint::append(owner, paint::Command::Scene(scene))
        },
        |_| ptr::null_mut(),
    )
}
