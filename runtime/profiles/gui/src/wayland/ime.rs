//! 入力座席は全窓で共有し、窓ごとに1つの入力欄を接続する。
use super::*;
use crate::profile_gui::{
    check_thread,
    edit::Field,
    frame::Rect,
    ime_client::Data,
    ime_wayland::{Binding, Seat},
    with_native,
};

#[repr(C)]
struct TextInput {
    registry: Raw,
    name: u32,
    version: u32,
    seat: Raw,
    surface: Raw,
}

extern "C" {
    fn wh_wayland_text_input(
        input: Raw,
        invalidate: unsafe extern "C" fn(Raw),
        out: *mut TextInput,
    ) -> i32;
}

unsafe extern "C" fn invalidate(data: Raw) {
    // SAFETY: 座席・サービスの消失時と入力の破棄前にのみ、UI スレッドから呼ばれる。
    let sink = unsafe { &*data.cast::<Sink>() };
    if sink.editor.take().is_some() {
        sink.send(Input::Redraw);
    }
}

pub(super) fn focus_changed(sink: &Sink, focused: bool) {
    sink.focused.set(focused);
    if let Some(editor) = sink.editor.borrow().as_ref() {
        if editor.focus(focused).is_err() {
            sink.send(Input::InputLost { count: 1 });
        }
    }
}

impl Application {
    fn bind_field(
        &mut self,
        key: WindowKey,
        field: Option<&Field>,
        bounds: Rect,
        size: f64,
    ) -> Result<(), GuiError> {
        let window = self.find(key)?;
        let sink = window.sink.clone();
        if let Some(field) = field {
            Data::validate(bounds, size).map_err(|_| ime_failure(1))?;
            if let Some(active) = sink.editor.borrow().as_ref() {
                if Rc::ptr_eq(&active.field().0, &field.0) {
                    return active.layout(bounds, size).map_err(ime_failure);
                }
            }
            if field.1.get() {
                return Err(ime_failure(4));
            }
        }
        if let Some(old) = sink.editor.borrow().as_ref() {
            old.commit().map_err(ime_failure)?;
        }
        sink.editor.take();
        let Some(field) = field else { return Ok(()) };
        let mut out = std::mem::MaybeUninit::uninit();
        // SAFETY: 入力は生存中で通知先は窓が保持する。成功時だけ借用情報を読む。
        let status = unsafe { wh_wayland_text_input(window.input, invalidate, out.as_mut_ptr()) };
        if status == 3 {
            return Err(GuiError::new(
                GuiErrorKind::Unavailable,
                "profile.gui.ime_unavailable",
                "Wayland の入力座席または text-input-v3 を利用できません。",
            ));
        }
        check(status)?;
        let input = unsafe { out.assume_init() };
        let seat = match self.seat.upgrade() {
            Some(seat) => seat,
            None => {
                // SAFETY: 座席が消える前に全窓の invalidate が呼ばれる。アプリには弱参照だけを残す。
                let seat =
                    unsafe { Seat::new(input.registry, input.name, input.version, input.seat) }
                        .map_err(ime_failure)?;
                self.seat = Rc::downgrade(&seat);
                seat
            }
        };
        let target = Rc::downgrade(&sink);
        let notify = move |body_changed| {
            let Some(sink) = target.upgrade() else { return };
            if body_changed {
                if let Some(app) = sink.app.upgrade() {
                    let _ = app.inbox(|q| q.advance_revision(sink.key));
                }
            }
            sink.send(Input::Redraw);
        };
        // SAFETY: 窓の破棄前と座席の無効化時に editor を先に外す。
        let binding = unsafe { seat.bind(input.surface, field, bounds, size, notify) }
            .map_err(ime_failure)?;
        if sink.focused.get() {
            binding.focus(true).map_err(ime_failure)?;
        }
        sink.editor.replace(Some(binding));
        sink.send(Input::Redraw);
        Ok(())
    }
}

impl crate::profile_gui::Window {
    /// 同じ欄の再配置では未確定文字を維持する。サービスの復帰時には再度接続する。
    pub fn set_text_field(
        &self,
        field: Option<&Field>,
        bounds: Rect,
        font_size: f64,
    ) -> Result<(), GuiError> {
        check_thread(&self.application)?;
        with_native(&self.application, |native| {
            native.bind_field(self.key(), field, bounds, font_size)
        })
    }

    fn editor<T>(&self, f: impl FnOnce(&Binding) -> Result<T, i32>) -> Result<T, GuiError> {
        check_thread(&self.application)?;
        with_native(&self.application, |native| {
            let binding = native.find(self.key())?.sink.editor.borrow();
            f(binding.as_ref().ok_or_else(|| ime_failure(1))?).map_err(ime_failure)
        })
    }
    pub fn commit_text(&self) -> Result<(), GuiError> {
        self.editor(Binding::commit)
    }
    pub fn cancel_text(&self) -> Result<(), GuiError> {
        self.editor(Binding::cancel)
    }
    pub fn undo_text(&self) -> Result<bool, GuiError> {
        self.editor(Binding::undo)
    }
}
