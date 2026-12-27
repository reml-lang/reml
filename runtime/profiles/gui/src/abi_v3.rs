//! イベント境界では所有値を渡す。描画中はポインターを貸さず、一時的な命令列を使う。
mod composition;
mod game_frame;
mod paint;
mod scene;
use super::*;
use std::{
    ptr,
    time::{Duration, Instant},
};
type Value = *mut c_void;
extern "C" {
    fn reml_native_task_poll_cancellation_v1() -> bool;
}

#[derive(Default)]
struct Message {
    kind: i32,
    sequence: u64,
    window_id: u64,
    generation: u64,
    serial: u64,
    revision: u64,
    width: u64,
    height: u64,
    scale: f64,
    focused: bool,
    code: u64,
    modifiers: u64,
    characters: String,
    repeat: bool,
    extend: bool,
    pointer_id: u64,
    button: u64,
    clicks: u64,
    x: f64,
    y: f64,
    dx: f64,
    dy: f64,
    precise: bool,
    lost: u64,
}

impl Message {
    fn from_received(received: Received) -> Self {
        let mut m = Self::default();
        let event = match received {
            Received::Empty => return m,
            Received::End => {
                m.kind = 1;
                return m;
            }
            Received::Event(e) => e,
        };
        m.sequence = event.sequence;
        if let Some(key) = event.window {
            m.window_id = key.id;
            m.generation = key.generation;
        }
        // profile_gpu_gui_catalog の MESSAGE_KINDS 順。
        m.kind = match event.input {
            Input::Wake => 2,
            Input::Redraw => 3,
            Input::Resize {
                width,
                height,
                scale,
            } => {
                m.width = width.into();
                m.height = height.into();
                m.scale = scale;
                4
            }
            Input::Focus(value) => {
                m.focused = value;
                5
            }
            Input::Key {
                code,
                modifiers,
                characters,
                repeat,
                down,
            } => {
                m.code = code.into();
                m.modifiers = modifiers.into();
                m.characters = characters;
                m.repeat = repeat;
                if down {
                    6
                } else {
                    7
                }
            }
            Input::Command { code, extend } => {
                m.code = code as u64;
                m.extend = extend;
                8
            }
            Input::Pointer {
                id,
                phase,
                x,
                y,
                button,
                modifiers,
                clicks,
            } => {
                m.pointer_id = id;
                m.x = x;
                m.y = y;
                m.button = button.into();
                m.modifiers = modifiers.into();
                m.clicks = clicks as u64;
                match phase {
                    PointerPhase::Down => 9,
                    PointerPhase::Move => 10,
                    PointerPhase::Up => 11,
                }
            }
            Input::Scroll {
                x,
                y,
                dx,
                dy,
                precise,
                modifiers,
            } => {
                m.x = x;
                m.y = y;
                m.dx = dx;
                m.dy = dy;
                m.precise = precise;
                m.modifiers = modifiers.into();
                12
            }
            Input::Close(r) => {
                m.serial = r.serial;
                m.revision = r.revision;
                13
            }
            Input::Closed => 14,
            Input::InputLost { count } => {
                m.lost = count;
                15
            }
            Input::CloseNotice => 16,
            Input::Activated(key) => {
                m.code = key;
                17
            }
            Input::Edited { key, text } => {
                m.code = key;
                m.characters = text;
                18
            }
        };
        m
    }

    fn boxed(self) -> Value {
        const SCHEMA: &[u8] = b"kind\x1fsequence\x1fwindow_id\x1fgeneration\x1fserial\x1frevision\x1fwidth\x1fheight\x1fscale\x1ffocused\x1fcode\x1fmodifiers\x1fcharacters\x1frepeat\x1fextend\x1fpointer_id\x1fbutton\x1fclicks\x1fx\x1fy\x1fdx\x1fdy\x1fprecise\x1flost";
        // SAFETY: 公開レコードの宣言順に所有値を作成する。
        unsafe {
            crate::profile_graphics::named_record(
                vec![
                    crate::reml_adt_new(self.kind, ptr::null_mut()),
                    crate::reml_box_i64(self.sequence as i64),
                    crate::reml_box_i64(self.window_id as i64),
                    crate::reml_box_i64(self.generation as i64),
                    crate::reml_box_i64(self.serial as i64),
                    crate::reml_box_i64(self.revision as i64),
                    crate::reml_box_i64(self.width as i64),
                    crate::reml_box_i64(self.height as i64),
                    crate::reml_box_float(self.scale),
                    crate::reml_box_bool(self.focused as u8),
                    crate::reml_box_i64(self.code as i64),
                    crate::reml_box_i64(self.modifiers as i64),
                    crate::runtime_box_string(&self.characters),
                    crate::reml_box_bool(self.repeat as u8),
                    crate::reml_box_bool(self.extend as u8),
                    crate::reml_box_i64(self.pointer_id as i64),
                    crate::reml_box_i64(self.button as i64),
                    crate::reml_box_i64(self.clicks as i64),
                    crate::reml_box_float(self.x),
                    crate::reml_box_float(self.y),
                    crate::reml_box_float(self.dx),
                    crate::reml_box_float(self.dy),
                    crate::reml_box_bool(self.precise as u8),
                    crate::reml_box_i64(self.lost as i64),
                ],
                SCHEMA,
            )
        }
    }
}

pub(super) fn invalid() -> GuiError {
    GuiError::new(
        GuiErrorKind::InvalidOptions,
        "profile.gui.invalid_options",
        "GUI の引数が無効です。",
    )
}

fn expired() -> GuiError {
    GuiError::new(
        GuiErrorKind::Closed,
        "profile.gui.closed",
        "GUI のハンドルが失効しています。",
    )
}

pub(super) fn window_handle(owner: Value) -> Result<Window, GuiError> {
    // SAFETY: 登録された所有値だけを参照し、ロックを解放してから OS や Reml を呼ぶ。
    let window = unsafe {
        with_value_ref(owner, |v| match v {
            GuiAbiValue::Window(w) => Some(w.clone()),
            _ => None,
        })
    }
    .flatten()
    .ok_or_else(expired)?;
    check_thread(&window.application)?;
    Ok(window)
}

fn invoke<T>(f: impl FnOnce() -> Result<T, GuiError>, ok: impl FnOnce(T) -> Value) -> Value {
    catch_unwind(AssertUnwindSafe(|| unsafe { result(f(), ok) }))
        .unwrap_or_else(|_| boundary_error())
}

#[no_mangle]
pub extern "C" fn reml_profile_gui_receive_v3(owner: Value, timeout: Value) -> Value {
    invoke(
        || unsafe {
            let app = with_value_ref(owner, |v| match v {
                GuiAbiValue::EventStream(stream) => Some(stream.application.clone()),
                _ => None,
            })
            .flatten()
            .ok_or_else(expired)?;
            if timeout.is_null() || crate::reml_get_type_tag(timeout) != crate::REML_TAG_INT {
                return Err(invalid());
            }
            let wait = match crate::reml_unbox_i64(timeout) {
                -1 => Wait::Forever,
                0 => Wait::Poll,
                ms if ms > 0 => Wait::Until(
                    Instant::now()
                        .checked_add(Duration::from_millis(ms as u64))
                        .ok_or_else(invalid)?,
                ),
                _ => return Err(invalid()),
            };
            let received = inbox::receive_on(&app, wait)?;
            #[cfg(all(reml_gui_canvas, reml_gui_desktop))]
            if let Received::Event(event) = &received {
                controls::route(&app, event)?;
            }
            Ok(Message::from_received(received))
        },
        Message::boxed,
    )
}

#[no_mangle]
pub extern "C" fn reml_profile_gui_window_key_v3(owner: Value) -> Value {
    invoke(
        || {
            let window = window_handle(owner)?;
            window.application.inbox(|q| q.validate(window.key()))?;
            Ok(window.key())
        },
        |key| unsafe {
            crate::profile_graphics::named_record(
                vec![
                    crate::reml_box_i64(key.id as i64),
                    crate::reml_box_i64(key.generation as i64),
                ],
                b"window_id\x1fgeneration",
            )
        },
    )
}
#[no_mangle]
pub extern "C" fn reml_profile_gui_redraw_v3(owner: Value) -> Value {
    invoke(|| window_handle(owner)?.redraw(), |_| ptr::null_mut())
}
#[no_mangle]
pub extern "C" fn reml_profile_gui_request_close_v3(owner: Value) -> Value {
    invoke(
        || window_handle(owner)?.request_close(),
        |_| ptr::null_mut(),
    )
}
#[no_mangle]
pub extern "C" fn reml_profile_gui_set_revision_v3(owner: Value, value: Value) -> Value {
    invoke(
        || window_handle(owner)?.set_revision(unsafe { int(value) }.ok_or_else(invalid)? as u64),
        |_| ptr::null_mut(),
    )
}

#[no_mangle]
pub extern "C" fn reml_profile_gui_resolve_close_v3(
    owner: Value,
    value: Value,
    accept: Value,
) -> Value {
    invoke(
        || unsafe {
            if !crate::reml_is_ctor_tag(crate::reml_field_access(value, c"kind".as_ptr()), 13) {
                return Err(invalid());
            }
            let field = |key: &std::ffi::CStr| {
                int(crate::reml_field_access(value, key.as_ptr()))
                    .map(|n| n as u64)
                    .ok_or_else(invalid)
            };
            let request = CloseRequest {
                window: WindowKey {
                    id: field(c"window_id")?,
                    generation: field(c"generation")?,
                },
                serial: field(c"serial")?,
                revision: field(c"revision")?,
            };
            let accept = boolean(accept).ok_or_else(invalid)?;
            Ok(window_handle(owner)?.reply(request, accept)?
                == if accept {
                    CloseAction::Accept
                } else {
                    CloseAction::Cancel
                })
        },
        |accepted| unsafe { crate::reml_box_bool(accepted as u8) },
    )
}

#[no_mangle]
pub extern "C" fn reml_profile_gui_select_renderer_v3(owner: Value, choice: Value) -> Value {
    invoke(
        || unsafe {
            let window = window_handle(owner)?;
            let requested = if crate::reml_is_ctor_tag(choice, 0) {
                Renderer::Cpu
            } else if crate::reml_is_ctor_tag(choice, 1) {
                Renderer::Gpu
            } else if crate::reml_is_ctor_tag(choice, 2) {
                Renderer::Auto
            } else {
                return Err(invalid());
            };
            choose(&window, requested)
        },
        |selection| unsafe {
            let tag = if selection.renderer == Renderer::Gpu {
                1
            } else {
                0
            };
            let reason = match selection.reason {
                Reason::Default => "default",
                Reason::Requested => "requested",
                Reason::AutoGpu => "auto_gpu",
                Reason::GpuUnavailable => "gpu_unavailable",
            };
            crate::profile_graphics::named_record(
                vec![
                    crate::reml_adt_new(tag, ptr::null_mut()),
                    crate::runtime_box_string(reason),
                ],
                b"renderer\x1freason",
            )
        },
    )
}

fn choose(window: &Window, requested: Renderer) -> Result<Selection, GuiError> {
    #[cfg(all(reml_gui_canvas, reml_gui_desktop))]
    return window.configure_renderer(Usage::Gui, Some(requested));
    #[cfg(not(all(reml_gui_canvas, reml_gui_desktop)))]
    {
        let _ = (window, requested);
        Err(availability_error(AvailabilityFailure::ProviderMissing))
    }
}
#[cfg_attr(
    not(reml_gui_canvas),
    allow(dead_code, reason = "描画先を組み込まない構成では命令の記録だけを行う")
)]
#[derive(Debug)]
struct Fill {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    argb: u32,
}
#[derive(Debug)]
pub(super) struct Recording {
    window: Window,
    epoch: u64,
    commands: Vec<paint::Command>,
    #[cfg(all(reml_gui_canvas, reml_gui_desktop))]
    composition: Option<composition::Composition>,
}
impl Recording {
    fn start(window: Window) -> Result<Self, GuiError> {
        if window.application.provider == GraphicsProfileProvider::System
            && !cfg!(all(reml_gui_canvas, reml_gui_desktop))
        {
            return Err(availability_error(AvailabilityFailure::ProviderMissing));
        }
        let epoch = window.application.inbox(|q| q.epoch(window.key()))?;
        Ok(Self {
            window,
            epoch,
            commands: Vec::new(),
            #[cfg(all(reml_gui_canvas, reml_gui_desktop))]
            composition: None,
        })
    }

    fn present(self) -> Result<(), GuiError> {
        let app = &self.window.application;
        check_thread(app)?;
        if app.inbox(|q| q.epoch(self.window.key()))? != self.epoch {
            return Err(GuiError::new(
                GuiErrorKind::Closed,
                "profile.gui.stale_frame",
                "描画中に窓の状態が変わりました。",
            ));
        }
        if app.provider == GraphicsProfileProvider::Conformance {
            // 仮想提供元は命令と寿命を検査し、実窓は一切操作しない。
            return Ok(());
        }
        #[cfg(all(reml_gui_canvas, reml_gui_desktop))]
        {
            if let Some(composition) = self.composition {
                return composition.present(&self.window);
            }
            let painted = paint::execute(&self.window, &self.commands)?;
            painted.ok_or_else(|| {
                GuiError::new(
                    GuiErrorKind::Unavailable,
                    "profile.gui.suspended",
                    "描画先は休止中です。",
                )
            })
        }
        #[cfg(not(all(reml_gui_canvas, reml_gui_desktop)))]
        Err(availability_error(AvailabilityFailure::ProviderMissing))
    }
}

/// リストの要素を借りる。
unsafe fn elements(list: Value) -> Result<Vec<Value>, GuiError> {
    unsafe {
        // 空のリストは NULL で渡される。
        if list.is_null() {
            return Ok(Vec::new());
        }
        if !matches!(
            crate::reml_get_type_tag(list),
            crate::REML_TAG_ARRAY | crate::REML_TAG_LIST
        ) {
            return Err(invalid());
        }
        Ok(crate::collections_list_abi::runtime_collect_ptr_list(list))
    }
}
#[no_mangle]
pub extern "C" fn reml_profile_gui_fill_v3(owner: Value, rect: Value) -> Value {
    invoke(
        || unsafe {
            let field = |name: &std::ffi::CStr| {
                let value = crate::reml_field_access(rect, name.as_ptr());
                if value.is_null() || crate::reml_get_type_tag(value) != crate::REML_TAG_INT {
                    return Err(invalid());
                }
                Ok(crate::reml_unbox_i64(value))
            };
            let fill = Fill {
                x: field(c"x")? as f32,
                y: field(c"y")? as f32,
                width: u32::try_from(field(c"width")?).map_err(|_| invalid())? as f32,
                height: u32::try_from(field(c"height")?).map_err(|_| invalid())? as f32,
                argb: u32::try_from(field(c"argb")?).map_err(|_| invalid())?,
            };
            paint::append(owner, paint::Command::Fill(fill))
        },
        |_| ptr::null_mut(),
    )
}

unsafe extern "C" fn cancel_recording(owner: Value) {
    // SAFETY: 継続の破棄時もスコープを失効させる。登録済みの所有値だけを取り出す。
    drop(unsafe { take_value(owner) });
}

#[no_mangle]
pub extern "C" fn reml_profile_gui_with_frame_v3(handle: Value, body: Value) -> Value {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        if reml_native_task_poll_cancellation_v1() {
            return ptr::null_mut();
        }
        if body.is_null() || crate::reml_get_type_tag(body) != crate::REML_TAG_CLOSURE {
            return boundary_error();
        }
        let recording = match window_handle(handle).and_then(Recording::start) {
            Ok(r) => r,
            Err(error) => return crate::reml_result_err_payload(gui_error_value(error)),
        };
        let owner = abi_value(GuiAbiValue::Canvas(recording));
        if owner.is_null() {
            return boundary_error();
        }
        let mut cleanup = std::mem::MaybeUninit::uninit();
        crate::reml_effect_defer_push(cleanup.as_mut_ptr(), cancel_recording, owner);
        let before = crate::reml_panic_generation();
        // アプリ、描画先、ABI 所有表の借用を保持せずに本体を実行する。
        let outcome = crate::reml_call_propagating(body, 1, [owner].as_mut_ptr());
        crate::reml_effect_defer_pop(cleanup.as_mut_ptr());
        let recording = take_value(owner);
        if before != crate::reml_panic_generation() || reml_native_task_poll_cancellation_v1() {
            crate::dec_ref(outcome);
            return ptr::null_mut();
        }
        if crate::reml_is_ctor_tag(outcome, crate::RESULT_TAG_ERR) {
            return outcome;
        }
        if let Some(GuiAbiValue::Canvas(recording)) = recording {
            if crate::reml_is_ctor_tag(outcome, crate::RESULT_TAG_OK) {
                return match recording.present() {
                    Ok(()) => outcome,
                    Err(error) => {
                        crate::dec_ref(outcome);
                        crate::reml_result_err_payload(gui_error_value(error))
                    }
                };
            }
        }
        crate::dec_ref(outcome);
        boundary_error()
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launch_capability_abi::{
        native_launch_grant, reml_capture_graphics_launch_v4, reml_release_launch_capabilities_v1,
        with_native_launch_capabilities,
    };

    #[test]
    fn presentation_grant_does_not_authorize_gpu_time_or_files() {
        for extra in [None, Some("gpu"), Some("time"), Some("io.fs.read")] {
            let grants = extra.map_or_else(
                || "gui@experimental".to_owned(),
                |cap| format!("gui@experimental,{cap}@experimental"),
            );
            let launch = with_native_launch_capabilities(grants, || {
                reml_capture_graphics_launch_v4(GUI_SYSTEM_MASK)
            });
            assert!(native_launch_grant(launch, "gui").unwrap().is_some());
            let provider = launch_provider(launch);
            if cfg!(all(
                target_arch = "aarch64",
                any(
                    target_os = "macos",
                    all(target_os = "linux", target_env = "gnu", reml_gui_desktop)
                )
            )) {
                assert_eq!(provider.unwrap(), GraphicsProfileProvider::System);
            } else {
                assert_eq!(provider.unwrap_err().kind, GuiErrorKind::Unsupported);
            }
            for cap in ["gpu", "time", "io.fs.read"] {
                assert_eq!(
                    native_launch_grant(launch, cap).unwrap().is_some(),
                    extra == Some(cap)
                );
            }
            reml_release_launch_capabilities_v1(launch);
            assert!(native_launch_grant(launch, "gui").is_none());
        }
    }

    #[test]
    fn recording_is_invalidated_on_resize_or_exit() {
        let mut app = application(ApplicationOptions {
            identifier: "dev.reml.recording".into(),
            display_name: "描画".into(),
            background: true,
        })
        .unwrap();
        let child = window(
            &mut app,
            &WindowOptions {
                title: "世代".into(),
                width: 64,
                height: 48,
                visible: false,
            },
        )
        .unwrap();
        let before = Recording::start(child.clone()).unwrap();
        app.0
            .post(
                Some(child.key()),
                Input::Resize {
                    width: 96,
                    height: 48,
                    scale: 1.0,
                },
            )
            .unwrap();
        assert_eq!(
            before.present().unwrap_err().code,
            "profile.gui.stale_frame"
        );
        let after = Recording::start(child).unwrap();
        close(app).unwrap();
        assert_eq!(after.present().unwrap_err().kind, GuiErrorKind::Closed);
    }
}

#[cfg(all(reml_gui_canvas, reml_gui_desktop))]
mod controls;

#[cfg(all(reml_gui_canvas, reml_gui_desktop))]
mod tree;

#[no_mangle]
pub extern "C" fn reml_profile_gui_tree_v4(owner: Value, nodes: Value) -> Value {
    invoke(
        || {
            let window = window_handle(owner)?;
            #[cfg(all(reml_gui_canvas, reml_gui_desktop))]
            return controls::present(&window, tree::read(nodes)?);
            #[cfg(not(all(reml_gui_canvas, reml_gui_desktop)))]
            {
                let _ = (window, nodes);
                Err(availability_error(AvailabilityFailure::ProviderMissing))
            }
        },
        |_: ()| ptr::null_mut(),
    )
}

#[no_mangle]
pub extern "C" fn reml_profile_gui_controls_v3(owner: Value, items: Value) -> Value {
    invoke(
        || {
            let window = window_handle(owner)?;
            #[cfg(all(reml_gui_canvas, reml_gui_desktop))]
            return controls::draw(&window, items);
            #[cfg(not(all(reml_gui_canvas, reml_gui_desktop)))]
            {
                let _ = (window, items);
                Err(availability_error(AvailabilityFailure::ProviderMissing))
            }
        },
        |_: ()| ptr::null_mut(),
    )
}

#[no_mangle]
pub extern "C" fn reml_profile_gui_activate_v3(owner: Value, key: Value) -> Value {
    invoke(
        || {
            let window = window_handle(owner)?;
            let key = unsafe { int(key) }.ok_or_else(invalid)? as u64;
            #[cfg(all(reml_gui_canvas, reml_gui_desktop))]
            return controls::activate(&window, key);
            #[cfg(not(all(reml_gui_canvas, reml_gui_desktop)))]
            {
                let _ = (window, key);
                Err(availability_error(AvailabilityFailure::ProviderMissing))
            }
        },
        |ok: bool| unsafe { crate::reml_box_bool(ok as u8) },
    )
}
