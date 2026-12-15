//! AppKit と Win32 の編集欄。窓は入力先、Binding は IME の接続、Field は確定本文を所有する。
use super::*;
use crate::profile_gui::ime_client::{self as client, Data};
use crate::profile_gui::{check_thread, edit::Field, frame::Rect, with_native};

extern "C" {
    fn ime_runtime_create(config: *const c_void, out: *mut Raw) -> i32;
    fn ime_runtime_destroy(runtime: Raw) -> i32;
    #[cfg(windows)]
    fn ime_win32_attach(runtime: Raw, root: Raw, out: *mut Raw) -> i32;
    #[cfg(target_os = "macos")]
    fn ime_macos_attach(runtime: Raw, root: Raw, out: *mut Raw) -> i32;
    fn ime_surface_destroy(surface: Raw) -> i32;
    fn ime_context_create(surface: Raw, client: *const client::Client, out: *mut Raw) -> i32;
    fn ime_context_destroy(context: Raw) -> i32;
    #[cfg(target_os = "macos")]
    fn ime_macos_bind(context: Raw, view: Raw, out: *mut Raw) -> i32;
    fn ime_context_focus(context: Raw) -> i32;
    fn ime_context_blur(context: Raw) -> i32;
    fn ime_context_reset(context: Raw) -> i32;
    fn ime_context_commit(context: Raw) -> i32;
    fn ime_context_notify_layout_changed(context: Raw) -> i32;
    fn ime_context_notify_text_changed(context: Raw) -> i32;
    #[cfg(target_os = "macos")]
    fn wh_macos_input_view(input: Raw) -> Raw;
    #[cfg(target_os = "macos")]
    fn wh_macos_content_view(window: Raw) -> Raw;
    #[cfg(target_os = "macos")]
    fn wh_macos_input_set_text_client(input: Raw, client: Raw);
    #[cfg(target_os = "macos")]
    fn libcocoa_string_from_utf8(text: *const c_char) -> Raw;
    #[cfg(target_os = "macos")]
    fn libcocoa_text_input_mark(
        client: Raw,
        text: Raw,
        attributed: bool,
        selection: client::Span,
        replacement: client::Span,
    );
}

#[cfg(windows)]
#[path = "win32/ime.rs"]
mod win32;
use super::ime_failure as failure;
fn ok(status: i32) -> Result<(), GuiError> {
    if status == 0 {
        Ok(())
    } else {
        Err(failure(status))
    }
}

pub(super) fn focus_changed(context: Raw, focused: bool) {
    if context.is_null() {
        return;
    }
    // SAFETY: ホストは入力ビューを破棄する前に通知先を外す。
    unsafe {
        if focused {
            ime_context_focus(context);
        } else {
            ime_context_blur(context);
        }
    }
}

pub(super) struct Binding {
    sink: Rc<Sink>,
    runtime: Raw,
    surface: Raw,
    context: Raw,
    #[cfg(target_os = "macos")]
    client: Raw,
    input: Raw,
    data: Rc<Data>,
}
impl Drop for Binding {
    fn drop(&mut self) {
        // SAFETY: 主スレッドで接続と逆順。通知先は最後のコールバック復帰まで保持する。
        unsafe {
            if self.sink.ime.get() == self.context && !self.context.is_null() {
                self.sink.ime.set(ptr::null_mut());
                #[cfg(target_os = "macos")]
                wh_macos_input_set_text_client(self.input, ptr::null_mut());
                #[cfg(windows)]
                if !win32::detach(self.input, self.surface) {
                    // サブクラスが残るときはコールバックの借用先も保持する。
                    let _ = Rc::into_raw(self.data.clone());
                    return;
                }
            }
            if !self.context.is_null() && ime_context_destroy(self.context) != 0 {
                // C が破棄を拒否した場合にもコールバックの参照を失効させない。
                let _ = Rc::into_raw(self.data.clone());
                return;
            }
            if !self.surface.is_null() {
                ime_surface_destroy(self.surface);
            }
            if !self.runtime.is_null() {
                ime_runtime_destroy(self.runtime);
            }
        }
        self.data.field.1.set(false);
    }
}

impl Window {
    fn bind(&mut self, field: Option<&Field>, bounds: Rect, size: f64) -> Result<(), GuiError> {
        if let Some(field) = field {
            Data::validate(bounds, size).map_err(|_| failure(1))?;
            if let Some(active) = &self.editor {
                if Rc::ptr_eq(&active.data.field.0, &field.0) {
                    active
                        .data
                        .layout(bounds, size)
                        .map_err(|err| failure(err as i32))?;
                    return ok(unsafe { ime_context_notify_layout_changed(active.context) });
                }
            }
            if field.1.get() {
                return Err(failure(4));
            }
        }
        if let Some(old) = &self.editor {
            ok(unsafe { ime_context_commit(old.context) })?;
        }
        self.editor.take();
        let Some(field) = field else { return Ok(()) };
        let sink = self.sink.clone();
        let data = Rc::new(
            Data::new(field, bounds, size, move |body_changed| {
                if let Some(app) = sink.app.upgrade() {
                    if body_changed {
                        let _ = app.inbox(|q| q.advance_revision(sink.key));
                    }
                    sink.send(Input::Redraw);
                }
            })
            .map_err(|err| failure(err as i32))?,
        );
        let mut binding = Binding {
            sink: self.sink.clone(),
            runtime: ptr::null_mut(),
            surface: ptr::null_mut(),
            context: ptr::null_mut(),
            #[cfg(target_os = "macos")]
            client: ptr::null_mut(),
            #[cfg(target_os = "macos")]
            input: self.input,
            #[cfg(windows)]
            input: unsafe { wh_win32_window(self.raw) },
            data,
        };
        let table = client::Client::new(&binding.data);
        // SAFETY: ホストのビューを借り、binding のヒープ上のデータを通知先とする。
        unsafe {
            #[cfg(windows)]
            {
                // ime_config { struct_size, IME_BACKEND_WIN32_IMM32 }
                let config = [8_u32, 3];
                ok(ime_runtime_create(
                    config.as_ptr().cast(),
                    &mut binding.runtime,
                ))?;
                ok(ime_win32_attach(
                    binding.runtime,
                    binding.input,
                    &mut binding.surface,
                ))?;
            }
            #[cfg(target_os = "macos")]
            ok(ime_runtime_create(ptr::null(), &mut binding.runtime))?;
            #[cfg(target_os = "macos")]
            ok(ime_macos_attach(
                binding.runtime,
                wh_macos_content_view(self.raw),
                &mut binding.surface,
            ))?;
            ok(ime_context_create(
                binding.surface,
                &table,
                &mut binding.context,
            ))?;
            #[cfg(windows)]
            if !win32::attach(binding.input, binding.surface) {
                return Err(failure(4));
            }
            #[cfg(target_os = "macos")]
            ok(ime_macos_bind(
                binding.context,
                wh_macos_input_view(self.input),
                &mut binding.client,
            ))?;
            #[cfg(target_os = "macos")]
            wh_macos_input_set_text_client(self.input, binding.client);
            self.sink.ime.set(binding.context);
            #[cfg(target_os = "macos")]
            check(wh_input_take_focus(self.input))?;
            #[cfg(windows)]
            let focus = self.sink.focused.get();
            #[cfg(target_os = "macos")]
            let focus = true;
            if focus {
                ok(ime_context_focus(binding.context))?;
            }
        }
        field.1.set(true);
        binding.data.changed(false);
        self.editor = Some(binding);
        Ok(())
    }
}

impl crate::profile_gui::Window {
    /// 同じ欄の再配置は未確定文字を残す。別の欄に移る前に確定し、拒否時は元の欄を保つ。
    pub fn set_text_field(
        &self,
        field: Option<&Field>,
        bounds: Rect,
        font_size: f64,
    ) -> Result<(), GuiError> {
        check_thread(&self.application)?;
        with_native(&self.application, |native| {
            native.find(self.key())?.bind(field, bounds, font_size)
        })
    }
    fn editor<T>(&self, f: impl FnOnce(&Binding) -> Result<T, GuiError>) -> Result<T, GuiError> {
        check_thread(&self.application)?;
        with_native(&self.application, |native| {
            f(native
                .find(self.key())?
                .editor
                .as_ref()
                .ok_or_else(|| failure(1))?)
        })
    }
    pub fn commit_text(&self) -> Result<(), GuiError> {
        self.editor(|b| ok(unsafe { ime_context_commit(b.context) }))
    }
    pub fn cancel_text(&self) -> Result<(), GuiError> {
        self.editor(|b| ok(unsafe { ime_context_reset(b.context) }))
    }
    pub fn undo_text(&self) -> Result<bool, GuiError> {
        self.editor(|b| {
            let changed = b
                .data
                .field
                .0
                .borrow_mut()
                .undo()
                .map_err(|e| failure(e as i32))?;
            if changed {
                b.data.changed(true);
                ok(unsafe { ime_context_notify_text_changed(b.context) })?;
            }
            Ok(changed)
        })
    }
    /// ホストから AppKit の未確定文字プロトコルを通す。選択は入力文字列の末尾。
    #[cfg(target_os = "macos")]
    pub fn mark_text(&self, text: &str) -> Result<(), GuiError> {
        let bytes = CString::new(text).map_err(|_| failure(6))?;
        self.editor(|b| {
            let end = client::Span {
                a: text.encode_utf16().count() as u64,
                b: 0,
            };
            let none = client::Span {
                a: isize::MAX as u64,
                b: 0,
            };
            unsafe {
                libcocoa_text_input_mark(
                    b.client,
                    libcocoa_string_from_utf8(bytes.as_ptr()),
                    false,
                    end,
                    none,
                )
            };
            if b.data
                .field
                .snapshot()
                .preedit
                .as_ref()
                .is_some_and(|p| p.text == text)
            {
                Ok(())
            } else {
                Err(failure(8))
            }
        })
    }
}
