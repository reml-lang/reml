//! Reml にはキーと名前の列を渡してもらい、メッセージの意味をアプリ側に残す。
use super::*;
use crate::profile_gui::ui::{Action, Content, Direction, Key, Pointer, Size, Ui, View};

fn read_items(items: Value) -> Result<Vec<View<u64>>, GuiError> {
    // SAFETY: 呼び出し中に限りリスト要素を借用し、名前とキーを複製する。
    unsafe {
        if !items.is_null()
            && !matches!(
                crate::reml_get_type_tag(items),
                crate::REML_TAG_ARRAY | crate::REML_TAG_LIST
            )
        {
            return Err(invalid());
        }
        crate::collections_list_abi::runtime_collect_ptr_list(items)
            .into_iter()
            .map(|item| {
                let field = |name: &std::ffi::CStr| crate::reml_field_access(item, name.as_ptr());
                let key = int(field(c"key")).ok_or_else(invalid)? as u64;
                let label = string(field(c"label")).ok_or_else(invalid)?;
                if label.contains(['\r', '\n', '\0']) {
                    return Err(invalid());
                }
                let button = boolean(field(c"button")).ok_or_else(invalid)?;
                let enabled = boolean(field(c"enabled")).ok_or_else(invalid)?;
                let mut item = View::item(
                    key,
                    label,
                    button.then_some(key),
                    Size {
                        width: 0.,
                        height: 38.,
                    },
                );
                if let Content::Item { enabled: flag, .. } = &mut item.content {
                    *flag = enabled
                }
                Ok(item)
            })
            .collect()
    }
}

pub(super) fn draw(window: &Window, items: Value) -> Result<(), GuiError> {
    let mut root = View::group(Direction::Column, read_items(items)?);
    root.padding = 12.;
    root.gap = 6.;
    present(window, root)
}

pub(super) fn present(window: &Window, root: View<u64>) -> Result<(), GuiError> {
    with_layers(window, root, &std::collections::BTreeMap::new())
}

pub(super) fn with_layers(
    window: &Window,
    root: View<u64>,
    layers: &std::collections::BTreeMap<u64, paint::Prepared<'_>>,
) -> Result<(), GuiError> {
    let (controls, size) = with_native(&window.application, |native| {
        native.controls(window.key(), true)
    })?
    .ok_or_else(expired)?;
    let mut ui = controls.try_borrow_mut().map_err(|_| invalid())?;
    let request = ui.interaction.caret_request.take();
    let had_editor = ui.components().any(|item| item.text_input);
    ui.rebuild(size, root).map_err(|err| match err {
        crate::profile_gui::ui::Error::DuplicateKey(key) => {
            let mut error = GuiError::new(
                GuiErrorKind::InvalidOptions,
                "profile.gui.duplicate_key",
                "同じ窓の部品キーが重複しています。",
            );
            error.context.insert("key".into(), (key as i64).to_string());
            error
        }
        _ => invalid(),
    })?;
    let active = focused_editor(&ui);
    #[cfg(any(windows, target_os = "linux"))]
    with_native(&window.application, |native| {
        native.control_priority(window.key(), active.is_none())
    })?;
    if let Some(key) = active {
        let item = ui
            .components()
            .find(|item| item.key == key)
            .ok_or_else(invalid)?;
        let bounds = frame::Rect {
            x: (item.bounds.x + 10.) as f64,
            y: (item.bounds.y + item.bounds.height * 0.5 - 10.) as f64,
            width: (item.bounds.width - 20.).max(0.) as f64,
            height: 20.,
        };
        window.set_text_field(ui.interaction.field(key), bounds, 16.)?;
    } else if had_editor || ui.components().any(|item| item.text_input) {
        window.set_text_field(
            None,
            frame::Rect {
                x: 0.,
                y: 0.,
                width: 0.,
                height: 1.,
            },
            16.,
        )?;
    }
    post_changes(&window.application, window.key(), &mut ui)?;
    #[cfg(reml_gui_ax)]
    window.publish(&window.application.options.display_name, &ui)?;
    let (font, labels) = window.with_resources(|r| {
        let font = r.font(None, 16.)?;
        let result = ui
            .components()
            .map(|item| {
                let text = r.text(font, item.label)?;
                let mut selection = Vec::new();
                let mut caret = None;
                let mut marked = false;
                if let Some(field) = ui.interaction.field(item.key).filter(|_| item.focused) {
                    let mut snapshot = field.snapshot();
                    if let Some((_, x, extend)) =
                        request.filter(|(k, _, _)| *k == item.key && snapshot.preedit.is_none())
                    {
                        let cursor = r.hit_test(text, x)?;
                        let anchor = if extend {
                            snapshot.selection.anchor
                        } else {
                            cursor
                        };
                        let select = edit::Edit::Select(edit::Selection { anchor, cursor });
                        field
                            .0
                            .borrow_mut()
                            .apply(snapshot.revision, [select])
                            .map_err(|_| frame::FrameError::InvalidText)?;
                        snapshot = field.snapshot();
                    }
                    let (range, cursor) = if let Some(p) = snapshot.preedit {
                        marked = true;
                        let start = p.replacement.start;
                        (start..start + p.text.len(), start + p.selection.cursor)
                    } else {
                        let edit::Selection { anchor, cursor } = snapshot.selection;
                        (anchor.min(cursor)..anchor.max(cursor), cursor)
                    };
                    selection = r.selection(text, range)?;
                    caret = Some(r.caret_x(text, cursor)? as f32);
                }
                Ok((text, selection, caret, marked))
            })
            .collect::<Result<Vec<_>, _>>();
        match result {
            Ok(labels) => Ok((font, labels)),
            Err(e) => {
                r.remove_font(font);
                Err(e)
            }
        }
    })?;
    let result = window.with_frame(None, |canvas| {
        canvas.fill(0., 0., size.width, size.height, 0xfffffaf0);
        let mut labels = labels.iter();
        ui.paint(canvas, |canvas, item| {
            let r = item.bounds;
            let (text, spans, caret, marked) = labels.next().ok_or(frame::FrameError::Stale)?;
            if let Some(layer) = layers.get(&item.key) {
                // Ui::paint が窓座標でクリップした後、部品の左上に原点を移す。
                canvas.translate(r.x, r.y);
                return layer.draw(canvas);
            }
            if item.text_input {
                let edge = if item.focused { 0xff574293 } else { 0xff999999 };
                canvas.fill(r.x, r.y, r.width, r.height, edge);
                if r.width > 2. && r.height > 2. {
                    canvas.fill(r.x + 1., r.y + 1., r.width - 2., r.height - 2., 0xffffffff);
                }
                let y = r.y + r.height * 0.5;
                for span in spans {
                    let (dy, h, color) = if *marked {
                        (9., 1., edge)
                    } else {
                        (-10., 20., 0xffc2dcff)
                    };
                    canvas.fill(
                        r.x + 10. + span.left as f32,
                        y + dy,
                        (span.right - span.left) as f32,
                        h,
                        color,
                    );
                }
                if let Some(x) = caret {
                    canvas.fill(r.x + 10. + *x, y - 10., 1., 20., edge);
                }
            } else if item.actionable {
                let color = if !item.enabled {
                    0xffdddcd6
                } else if item.pressed {
                    0xff172354
                } else if item.hovered || item.focused {
                    0xff574293
                } else {
                    0xff283978
                };
                canvas.fill(r.x, r.y, r.width, r.height, color);
            }
            let ink = if item.actionable && item.enabled {
                0xffffffff
            } else {
                0xff182144
            };
            canvas.text(*text, r.x + 10., r.y + r.height * 0.5 + 6., ink)
        })
    });
    window.with_resources(|r| Ok(r.remove_font(font)))?;
    result?;
    window
        .application
        .inbox(|q| q.controls_presented(window.key()))
}

fn focused_editor(ui: &Ui<u64>) -> Option<u64> {
    ui.components()
        .find(|item| item.focused && item.enabled && item.text_input)
        .map(|item| item.key)
}

fn post_changes(app: &ApplicationState, key: WindowKey, ui: &mut Ui<u64>) -> Result<(), GuiError> {
    for (id, text) in ui.interaction.changes() {
        app.post(Some(key), Input::Edited { key: id, text })?;
    }
    Ok(())
}

fn send(
    app: &ApplicationState,
    key: WindowKey,
    ui: &mut Ui<u64>,
    action: Action,
) -> Result<bool, GuiError> {
    let result = ui.input(action);
    let handled = result.handled;
    if let Some(id) = result.message() {
        app.post(Some(key), Input::Activated(id))?
    }
    Ok(handled)
}

pub(super) fn activate(window: &Window, key: u64) -> Result<bool, GuiError> {
    let app = &window.application;
    let Some((ui, _)) = with_native(app, |native| native.controls(window.key(), false))? else {
        return Ok(false);
    };
    let mut ui = ui.try_borrow_mut().map_err(|_| invalid())?;
    let Some(id) = ui
        .components()
        .find(|item| item.key == key && item.enabled && item.actionable)
        .map(|item| item.id)
    else {
        return Ok(false);
    };
    send(app, window.key(), &mut ui, Action::Activate(id))
}

pub(super) fn route(app: &ApplicationState, event: &Event) -> Result<(), GuiError> {
    if app.provider != GraphicsProfileProvider::System {
        return Ok(());
    }
    if matches!(event.input, Input::InputLost { .. }) {
        return with_native(app, |native| {
            native.cancel_controls();
            Ok(())
        });
    }
    let Some(key) = event.window else {
        return Ok(());
    };
    if !matches!(
        event.input,
        Input::Pointer { .. }
            | Input::Key { .. }
            | Input::Focus(false)
            | Input::Redraw
            | Input::Scroll { .. }
            | Input::Command { .. }
    ) {
        return Ok(());
    }
    let Some((ui, _)) = with_native(app, |native| native.controls(key, false))? else {
        return Ok(());
    };
    let mut ui = ui.try_borrow_mut().map_err(|_| invalid())?;
    match &event.input {
        Input::Scroll {
            x, y, dy, precise, ..
        } => {
            let delta = if *precise { *dy } else { *dy * 38. };
            if !ui.interaction.scroll(*x as f32, *y as f32, delta as f32) {
                return Ok(());
            }
        }
        Input::Command { code, extend } => {
            if matches!(*code, 16 | 17) {
                let key = if *code == 16 { Key::Tab } else { Key::BackTab };
                for down in [true, false] {
                    ui.input(Action::Key {
                        key,
                        down,
                        repeat: false,
                    });
                }
            } else if let Some(id) = focused_editor(&ui) {
                if ui.interaction.command(id, *code, *extend) {
                    app.inbox(|q| q.advance_revision(key))?;
                    post_changes(app, key, &mut ui)?;
                }
            } else {
                return Ok(());
            }
        }
        Input::Pointer {
            phase,
            x,
            y,
            modifiers,
            ..
        } => {
            let phase = match phase {
                PointerPhase::Down => Pointer::Down,
                PointerPhase::Up => Pointer::Up,
                PointerPhase::Move => Pointer::Move,
            };
            send(
                app,
                key,
                &mut ui,
                Action::Pointer(phase, *x as f32, *y as f32),
            )?;
            if matches!(phase, Pointer::Down | Pointer::Move) {
                let request = ui
                    .components()
                    .find(|c| c.focused && c.text_input && c.pressed)
                    .map(|c| {
                        (
                            c.key,
                            *x - c.bounds.x as f64 - 10.,
                            matches!(phase, Pointer::Move) || modifiers & 1 != 0,
                        )
                    });
                if request.is_some() {
                    ui.interaction.caret_request = request;
                }
            }
        }
        Input::Key {
            code,
            down,
            repeat,
            modifiers,
            ..
        } => {
            let Some(button) = control_key(*code, *modifiers) else {
                return Ok(());
            };
            send(
                app,
                key,
                &mut ui,
                Action::Key {
                    key: button,
                    down: *down,
                    repeat: *repeat,
                },
            )?;
        }
        Input::Focus(false) => {
            ui.input(Action::Cancel);
        }
        Input::Redraw => {
            post_changes(app, key, &mut ui)?;
            #[cfg(reml_gui_ax)]
            while let Some(action) = with_native(app, |native| Ok(native.control_action(key, &ui)))?
            {
                send(app, key, &mut ui, action)?;
            }
            return Ok(());
        }
        _ => return Ok(()),
    }
    app.post(Some(key), Input::Redraw)
}

// libwindowhost の native_code は AppKit・Win32 の仮想キーまたは Linux の evdev 番号。
fn control_key(code: u16, modifiers: u32) -> Option<Key> {
    #[cfg(target_os = "macos")]
    let (enter, keypad, tab, space) = (36, 76, 48, 49);
    #[cfg(target_os = "linux")]
    let (enter, keypad, tab, space) = (28, 96, 15, 57);
    #[cfg(windows)]
    let (enter, keypad, tab, space) = (13, 13, 9, 32);
    let shift = modifiers & 1 != 0;
    match code {
        k if k == enter || k == keypad => Some(Key::Enter),
        k if k == tab => Some(if shift { Key::BackTab } else { Key::Tab }),
        k if k == space => Some(Key::Space),
        _ => None,
    }
}

#[test]
fn platform_control_keys() {
    #[cfg(target_os = "macos")]
    let (tab, enter, other) = (48, 76, 15);
    #[cfg(target_os = "linux")]
    let (tab, enter, other) = (15, 96, 48);
    #[cfg(windows)]
    let (tab, enter, other) = (9, 13, 48);
    assert!(matches!(control_key(tab, 0), Some(Key::Tab)));
    assert!(matches!(control_key(tab, 1), Some(Key::BackTab)));
    assert!(matches!(control_key(enter, 0), Some(Key::Enter)));
    assert!(control_key(other, 0).is_none());
}
