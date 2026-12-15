//! 固定更新と表示を1回ずつ進める。OS コールバックの外で値を返す。
use super::*;

// 仮想キーを OS の入力番号へ写す。1〜7は空白、決定、取消、左、右、上、下。
fn physical_key(source: usize) -> Option<u16> {
    #[cfg(target_os = "macos")]
    let keys = [49, 36, 53, 123, 124, 126, 125];
    #[cfg(windows)]
    let keys = [32, 13, 27, 37, 39, 38, 40];
    #[cfg(not(any(target_os = "macos", windows)))]
    let keys = [57, 28, 1, 105, 106, 103, 108];
    keys.get(source.checked_sub(1)?).copied()
}

fn configured(hz: usize, bindings: &[(usize, usize)]) -> Result<game::Game<u32>, GuiError> {
    use std::num::NonZeroU32;
    if !(1..=1000).contains(&hz) || bindings.len() > 512 {
        return Err(invalid());
    }
    let mut clock = game::Game::new(
        NonZeroU32::new(hz as u32).unwrap(),
        NonZeroU32::new(5).unwrap(),
    );
    let mut used = std::collections::BTreeSet::new();
    for &(source, action) in bindings {
        if !used.insert(source) || !(1..=512).contains(&action) {
            return Err(invalid());
        }
        if (8..=13).contains(&source) {
            clock.bind_pad((source - 7) as u16, action as u32);
        } else {
            clock.bind(
                game::Button::Key(physical_key(source).ok_or_else(invalid)?),
                action as u32,
            );
        }
    }
    Ok(clock)
}

#[no_mangle]
pub extern "C" fn reml_profile_gui_configure_game_v4(
    handle: Value,
    rate: Value,
    bindings: Value,
) -> Value {
    invoke(
        || {
            let window = window_handle(handle)?;
            let hz = unsafe { int(rate) }.ok_or_else(invalid)?;
            // SAFETY: 登録中のリストを借り、設定には整数の組だけを保存する。
            let entries = unsafe {
                if bindings.is_null()
                    || !matches!(
                        crate::reml_get_type_tag(bindings),
                        crate::REML_TAG_ARRAY | crate::REML_TAG_LIST
                    )
                {
                    return Err(invalid());
                }
                let items = crate::collections_list_abi::runtime_collect_ptr_list(bindings);
                if items.len() > 512 {
                    return Err(invalid());
                }
                items
                    .into_iter()
                    .map(|item| {
                        if item.is_null() {
                            return Err(invalid());
                        }
                        let source = int(crate::reml_field_access(item, c"source".as_ptr()))
                            .ok_or_else(invalid)?;
                        let action = int(crate::reml_field_access(item, c"action".as_ptr()))
                            .ok_or_else(invalid)?;
                        Ok((source, action))
                    })
                    .collect::<Result<Vec<_>, GuiError>>()?
            };
            let clock = configured(hz, &entries)?;
            #[cfg(all(reml_gui_canvas, reml_gui_desktop))]
            if window.application.provider == GraphicsProfileProvider::System {
                let pump = with_native(&window.application, |host| host.game_pump(window.key()))?;
                let mut pump = pump.try_borrow_mut().map_err(|_| invalid())?;
                return pump.configure(clock);
            }
            let _ = (window, clock);
            Err(availability_error(AvailabilityFailure::ProviderMissing))
        },
        |_: ()| ptr::null_mut(),
    )
}

#[no_mangle]
pub extern "C" fn reml_profile_gui_game_frame_v4(
    handle: Value,
    owner: Value,
    paused: Value,
) -> Value {
    invoke(
        || {
            let window = window_handle(handle)?;
            // SAFETY: ABI の所有表で登録を確認し、OS を呼ぶ前にロックを解放する。
            let same = unsafe {
                with_value_ref(
                    owner,
                    |v| matches!(v,GuiAbiValue::EventStream(stream) if Arc::ptr_eq(&stream.application,&window.application)),
                )
            };
            if same != Some(true) {
                return Err(invalid());
            }
            let paused = unsafe { boolean(paused) }.ok_or_else(invalid)?;
            if window.application.provider != GraphicsProfileProvider::System {
                return Err(availability_error(AvailabilityFailure::ProviderMissing));
            }
            next(&window, paused)
        },
        std::convert::identity,
    )
}

#[cfg(not(all(reml_gui_canvas, reml_gui_desktop)))]
fn next(_: &Window, _: bool) -> Result<Value, GuiError> {
    Err(availability_error(AvailabilityFailure::ProviderMissing))
}

#[cfg(all(reml_gui_canvas, reml_gui_desktop))]
fn next(window: &Window, paused: bool) -> Result<Value, GuiError> {
    let app = &window.application;
    let pump = with_native(app, |host| host.game_pump(window.key()))?;
    let (received, frame) = pump
        .try_borrow_mut()
        .map_err(|_| invalid())?
        .next(window, paused)?;
    if let Received::Event(e) = &received {
        controls::route(app, e)?;
    }
    let (device, button, down, disconnected) = match frame.pad {
        Some(game::Event::Button(game::Button::Pad { device, button }, down)) => {
            (device, button, down, false)
        }
        Some(game::Event::Disconnect(device)) => (device, 0, false, true),
        _ => (0, 0, false, false),
    };
    let event = Message::from_received(received).boxed();
    let list = |values: Vec<i64>| unsafe {
        crate::runtime_owned_list(values.into_iter().map(|n| crate::reml_box_i64(n)).collect())
    };
    // SAFETY: 変化の配列と受信回の配列は同じ順で、各値の所有権を上位のレコードへ渡す。
    let ticks = unsafe {
        crate::runtime_owned_list(
            frame
                .ticks
                .into_iter()
                .map(|tick| {
                    crate::profile_graphics::named_record(
                        vec![
                            crate::reml_box_i64(tick.number.min(i64::MAX as u128) as i64),
                            list(tick.held.into_iter().map(i64::from).collect()),
                            list(tick.edges),
                            list(tick.polls.into_iter().map(|n| n as i64).collect()),
                        ],
                        b"number\x1fheld\x1fedges\x1fpolls",
                    )
                })
                .collect(),
        )
    };
    // SAFETY: レコードの順序は GameFrame の契約に従う。event をレコードに移譲する。
    Ok(unsafe {
        crate::profile_graphics::named_record(vec![
        event,
        crate::reml_box_i64(i64::from(frame.stats.updates)),
        crate::reml_box_i64(frame.stats.skipped.min(i64::MAX as u128) as i64),
        crate::reml_box_bool(frame.draw.into()),
        crate::reml_box_bool(frame.running.into()),
        crate::reml_box_bool(frame.reset.into()),
        crate::reml_box_i64(i64::from(device)),
        crate::reml_box_i64(i64::from(button)),
        crate::reml_box_bool(down.into()),
        crate::reml_box_bool(disconnected.into()),
        crate::reml_box_i64(frame.poll as i64),
        crate::reml_box_bool(frame.pending.into()),
        ticks
    ],b"event\x1fupdates\x1fskipped\x1fdraw\x1frunning\x1freset\x1fdevice\x1fbutton\x1fdown\x1fdisconnected\x1fpoll\x1fpending\x1fticks")
    })
}

#[test]
fn validates_game_bindings_and_tick_rate_before_opening_driver() {
    assert!(configured(0, &[]).is_err());
    assert!(configured(1001, &[]).is_err());
    assert!(configured(60, &[(1, 1), (1, 2)]).is_err());
    assert!(configured(60, &[(14, 1)]).is_err());
    assert!(configured(60, &[(1, 0)]).is_err());
    let mut clock = configured(120, &[(1, 1), (8, 1)]).unwrap();
    let keys = [
        game::Button::Key(physical_key(1).unwrap()),
        game::Button::Pad {
            device: 7,
            button: 1,
        },
    ];
    for b in keys {
        clock
            .schedule(Duration::ZERO, game::Event::Button(b, true))
            .unwrap();
    }
    let stats = clock
        .step(Duration::from_secs(1), |n, input| {
            assert_eq!(input.held.len(), 1);
            assert_eq!(input.edges.len(), usize::from(n == 1));
        })
        .unwrap();
    assert_eq!((stats.updates, stats.skipped), (5, 115));
}

#[no_mangle]
pub extern "C" fn reml_profile_gui_stop_game_v3(handle: Value) -> Value {
    invoke(
        || {
            let window = window_handle(handle)?;
            if window.application.provider != GraphicsProfileProvider::System {
                return Err(availability_error(AvailabilityFailure::ProviderMissing));
            }
            #[cfg(all(reml_gui_canvas, reml_gui_desktop))]
            return with_native(&window.application, |host| host.stop_game(window.key()));
            #[cfg(not(all(reml_gui_canvas, reml_gui_desktop)))]
            Err::<(), _>(availability_error(AvailabilityFailure::ProviderMissing))
        },
        |_| ptr::null_mut(),
    )
}
