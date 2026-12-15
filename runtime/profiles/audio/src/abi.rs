//! 公開 AOT の値を検査してから制御側の Session へ渡す。
use super::{Clip, Cue, Error, Session, Voice};
use crate::profile_graphics::{error_record, named_record};
use reml_contracts::stdlib::v3::{AUDIO_CONFORMANCE_MASK, AUDIO_SYSTEM_MASK};
use std::collections::BTreeMap;
use std::ffi::{c_void, CStr};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::null_mut;
use std::sync::{Arc, Mutex, MutexGuard};

mod blocks;
mod recording;
mod synthesis;

type Ptr = *mut c_void;
type Outcome = Result<Ptr, Error>;

enum Handle {
    Session(Arc<Mutex<Session>>),
    Clip(Clip),
    Voice(Voice),
    Track(super::track::TrackId),
    TakeId(super::input::TakeId),
    Take(Arc<Mutex<super::input::Take>>),
}

static OWNERS: Mutex<BTreeMap<usize, Handle>> = Mutex::new(BTreeMap::new());

fn owners() -> MutexGuard<'static, BTreeMap<usize, Handle>> {
    OWNERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

// コールバックは Reml の所有者が最後の参照を手放した時に一度だけ呼ぶ。
extern "C" fn drop_handle(payload: Ptr) {
    if !payload.is_null() {
        let key = unsafe { Box::from_raw(payload.cast::<usize>()) };
        let removed = owners().remove(&key);
        drop(removed);
    }
}

fn register(handle: Handle) -> Outcome {
    let key = Box::into_raw(Box::new(0usize));
    let ptr = unsafe { crate::reml_foreign_owner_new(key.cast(), drop_handle as Ptr) };
    if ptr.is_null() {
        drop(unsafe { Box::from_raw(key) });
        return Err(Error::Capacity);
    }
    unsafe { *key = ptr as usize };
    owners().insert(ptr as usize, handle);
    Ok(ptr)
}

fn consume(ptr: Ptr) -> Result<Handle, Error> {
    let value = owners().remove(&(ptr as usize)).ok_or(Error::StaleId)?;
    unsafe { crate::dec_ref(ptr) };
    Ok(value)
}

fn with_session<T>(
    ptr: Ptr,
    op: impl FnOnce(&mut Session) -> Result<T, Error>,
) -> Result<T, Error> {
    // 出力の待機中に別のセッションの制御や資源回収を止めない。
    let session = match owners().get(&(ptr as usize)) {
        Some(Handle::Session(session)) => Arc::clone(session),
        _ => return Err(Error::StaleId),
    };
    let mut session = session.lock().map_err(|_| Error::Engine)?;
    op(&mut session)
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_value_release_v1(ptr: Ptr) -> bool {
    if !owners().contains_key(&(ptr as usize)) {
        return false;
    }
    unsafe { crate::dec_ref(ptr) };
    true
}

fn boundary(op: impl FnOnce() -> Outcome) -> Ptr {
    match catch_unwind(AssertUnwindSafe(op)).unwrap_or(Err(Error::Engine)) {
        Ok(value) => unsafe { crate::reml_result_ok_payload(value) },
        Err(e) => {
            let (code, message) = e.diagnostic();
            unsafe {
                crate::reml_result_err_payload(error_record(
                    e as i32,
                    code,
                    message,
                    BTreeMap::new(),
                ))
            }
        }
    }
}

fn field(ptr: Ptr, name: &CStr) -> Result<Ptr, Error> {
    if ptr.is_null() {
        return Err(Error::Invalid);
    }
    let value = unsafe { crate::reml_field_access(ptr, name.as_ptr()) };
    if value.is_null() {
        return Err(Error::Invalid);
    }
    Ok(value)
}

fn number<T: TryFrom<i64>>(ptr: Ptr) -> Result<T, Error> {
    if ptr.is_null() || unsafe { crate::reml_get_type_tag(ptr) } != crate::REML_TAG_INT {
        return Err(Error::Invalid);
    }
    T::try_from(unsafe { crate::reml_unbox_i64(ptr) }).map_err(|_| Error::Invalid)
}

fn float(ptr: Ptr) -> Result<f32, Error> {
    if ptr.is_null() || unsafe { crate::reml_get_type_tag(ptr) } != crate::REML_TAG_FLOAT {
        return Err(Error::Invalid);
    }
    Ok(unsafe { crate::reml_unbox_float(ptr) } as f32)
}

fn cue(ptr: Ptr) -> Result<Cue, Error> {
    let repeat = field(ptr, c"repeat")?;
    if unsafe { crate::reml_get_type_tag(repeat) } != crate::REML_TAG_BOOL {
        return Err(Error::Invalid);
    }
    Ok(Cue {
        start: number(field(ptr, c"start")?)?,
        repeat: unsafe { crate::reml_unbox_bool(repeat) },
        gain: float(field(ptr, c"gain")?)?,
        pan: float(field(ptr, c"pan")?)?,
        fade: number(field(ptr, c"fade")?)?,
        bus: number(field(ptr, c"bus")?)?,
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_offline_v1(format: Ptr, launch: u64) -> Ptr {
    boundary(|| {
        // メモリの計算には機器・ファイルの許可を要求しない。提供元だけを照合する。
        let (mask, _) =
            crate::launch_capability_abi::native_graphics_launch(launch, "audio.output")
                .ok_or(Error::ProviderMissing)?;
        if !matches!(
            mask & (AUDIO_CONFORMANCE_MASK | AUDIO_SYSTEM_MASK),
            AUDIO_CONFORMANCE_MASK | AUDIO_SYSTEM_MASK
        ) {
            return Err(Error::ProviderMissing);
        }
        let session = Session::offline(
            number(field(format, c"rate")?)?,
            number(field(format, c"channels")?)?,
            number(field(format, c"voices")?)?,
            number(field(format, c"buses")?)?,
            number(field(format, c"clips")?)?,
        )?;
        register(Handle::Session(Arc::new(Mutex::new(session))))
    })
}

fn track_id(ptr: Ptr) -> Result<super::track::TrackId, Error> {
    match owners().get(&(ptr as usize)) {
        Some(Handle::Track(id)) => Ok(*id),
        _ => Err(Error::StaleId),
    }
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_open_track_v1(session: Ptr, path: Ptr, launch: u64) -> Ptr {
    boundary(|| {
        let (_, stage) = crate::launch_capability_abi::native_graphics_launch(launch, "io.fs.read")
            .ok_or(Error::ProviderMissing)?;
        let granted = stage == Some(reml_mir::CapabilityStage::Stable);
        let path = unsafe { crate::net_string_from_value(path) }.ok_or(Error::Invalid)?;
        let id = with_session(session, |s| s.open_track(&path, granted))?;
        register(Handle::Track(id))
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_pause_track_v1(session: Ptr, track: Ptr, paused: Ptr) -> Ptr {
    boundary(|| {
        if paused.is_null() || unsafe { crate::reml_get_type_tag(paused) } != crate::REML_TAG_BOOL {
            return Err(Error::Invalid);
        }
        let id = track_id(track)?;
        with_session(session, |s| {
            Ok(s.track(id)?
                .pause(unsafe { crate::reml_unbox_bool(paused) }))
        })?;
        Ok(null_mut())
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_seek_track_v1(session: Ptr, track: Ptr, frame: Ptr) -> Ptr {
    boundary(|| {
        let id = track_id(track)?;
        with_session(session, |s| s.track(id)?.seek(number(frame)?))?;
        Ok(null_mut())
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_remove_track_v1(session: Ptr, track: Ptr) -> Ptr {
    boundary(|| {
        let id = track_id(track)?;
        with_session(session, |s| s.remove_track(id))?;
        Ok(null_mut())
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_track_position_v1(session: Ptr, track: Ptr) -> Ptr {
    boundary(|| {
        let id = track_id(track)?;
        let p = with_session(session, |s| Ok(s.track(id)?.position()))?;
        let (start, count) = p.last_gap.unwrap_or_default();
        let missing = i64::try_from(p.missing).map_err(|_| Error::Capacity)?;
        Ok(unsafe {
            named_record(
                vec![
                    crate::reml_box_i64(p.frame as i64),
                    crate::reml_box_i64(p.length as i64),
                    crate::reml_box_bool(p.paused as u8),
                    crate::reml_box_i64(missing),
                    crate::reml_box_i64(start as i64),
                    crate::reml_box_i64(count as i64),
                ],
                b"frame\x1flength\x1fpaused\x1fmissing\x1fgap_start\x1fgap_length",
            )
        })
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_decode_v1(session: Ptr, input: Ptr) -> Ptr {
    boundary(|| {
        let bytes = unsafe { crate::net_bytes_from_value(input) }.map_err(|_| Error::Invalid)?;
        let clip = with_session(session, |s| s.decode_wav(&bytes))?;
        register(Handle::Clip(clip))
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_play_v1(session: Ptr, clip: Ptr, options: Ptr) -> Ptr {
    boundary(|| {
        let clip = match owners().get(&(clip as usize)) {
            Some(Handle::Clip(c)) => *c,
            _ => return Err(Error::StaleId),
        };
        let cue = cue(options)?;
        let voice = with_session(session, |s| s.play(clip, cue))?;
        register(Handle::Voice(voice))
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_stop_v1(session: Ptr, voice: Ptr, frame: Ptr) -> Ptr {
    boundary(|| {
        let voice = match owners().get(&(voice as usize)) {
            Some(Handle::Voice(v)) => *v,
            _ => return Err(Error::StaleId),
        };
        let at = number(frame)?;
        with_session(session, |s| s.stop(voice, at))?;
        Ok(null_mut())
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_apply_mix_v1(session: Ptr, layers: Ptr) -> Ptr {
    boundary(|| {
        // List の空の連結リストは null。全レイヤーを退出させる有効な要求。
        if !layers.is_null()
            && !matches!(
                unsafe { crate::reml_get_type_tag(layers) },
                crate::REML_TAG_ARRAY | crate::REML_TAG_LIST
            )
        {
            return Err(Error::Invalid);
        }
        let mut desired = Vec::new();
        for item in unsafe { crate::collections_list_abi::runtime_collect_ptr_list(layers) } {
            let key = number(field(item, c"key")?)?;
            let id = field(item, c"clip")? as usize;
            let clip = match owners().get(&id) {
                Some(Handle::Clip(c)) => *c,
                _ => return Err(Error::StaleId),
            };
            desired.push((
                key,
                super::mix::Layer {
                    clip,
                    bus: number(field(item, c"bus")?)?,
                    exit_fade: number(field(item, c"exit_fade")?)?,
                },
            ));
        }
        with_session(session, |s| s.apply_mix(desired))?;
        Ok(null_mut())
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_bus_gain_v1(session: Ptr, bus: Ptr, gain: Ptr) -> Ptr {
    boundary(|| {
        with_session(session, |s| s.bus_gain(number(bus)?, float(gain)?))?;
        Ok(null_mut())
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_duck_v1(session: Ptr, bus: Ptr, env: Ptr) -> Ptr {
    boundary(|| {
        with_session(session, |s| {
            s.duck(
                number(bus)?,
                float(field(env, c"db")?)?,
                number(field(env, c"attack")?)?,
                number(field(env, c"hold")?)?,
                number(field(env, c"release")?)?,
            )
        })?;
        Ok(null_mut())
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_connect_output_v1(session: Ptr, launch: u64) -> Ptr {
    boundary(|| {
        with_session(session, |s| s.connect_output(launch))?;
        Ok(null_mut())
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_disconnect_output_v1(session: Ptr) -> Ptr {
    boundary(|| {
        with_session(session, Session::disconnect_output)?;
        Ok(null_mut())
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_pump_v1(session: Ptr, frames: Ptr) -> Ptr {
    boundary(|| {
        let frames = number(frames)?;
        let written = with_session(session, |s| s.pump(frames))?;
        Ok(unsafe { crate::reml_box_i64(written.into()) })
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_wake_at_remaining_v1(
    session: Ptr,
    window: Ptr,
    frames: Ptr,
) -> Ptr {
    boundary(|| {
        let frames = number(frames)?;
        let window = crate::profile_gui::audio_window(window).map_err(|_| Error::StaleId)?;
        with_session(session, |s| {
            s.watch_window(&window)?;
            s.wake_at_remaining(frames)
        })?;
        Ok(null_mut())
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_wait_output_v1(session: Ptr, frames: Ptr) -> Ptr {
    boundary(|| {
        let frames = number(frames)?;
        with_session(session, |s| s.wait_output(frames))?;
        Ok(null_mut())
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_stop_all_v1(session: Ptr) -> Ptr {
    boundary(|| {
        with_session(session, |s| Ok(s.stop_all()))?;
        Ok(null_mut())
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_next_frame_v1(session: Ptr) -> Ptr {
    boundary(|| {
        let n = with_session(session, |s| Ok(s.next_frame()))?;
        Ok(unsafe { crate::reml_box_i64(i64::try_from(n).map_err(|_| Error::Capacity)?) })
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_poll_v1(session: Ptr) -> Ptr {
    boundary(|| {
        let Some(e) = with_session(session, |s| Ok(s.poll()))? else {
            return Ok(null_mut());
        };
        let voice = register(Handle::Voice(e.voice))?;
        Ok(unsafe {
            named_record(
                vec![
                    voice,
                    crate::reml_box_i64(e.frame as i64),
                    crate::reml_adt_new(e.kind as i32, null_mut()),
                ],
                b"voice\x1fframe\x1fkind",
            )
        })
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_render_wav_v1(session: Ptr, frames: Ptr) -> Ptr {
    boundary(|| {
        let frames = number(frames)?;
        let (data, clipped) = with_session(session, |s| s.render_wav(frames))?;
        Ok(unsafe {
            named_record(
                vec![
                    crate::net_box_bytes(&data),
                    crate::reml_box_i64(clipped as i64),
                ],
                b"wav\x1fclipped",
            )
        })
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_release_v1(session: Ptr, clip: Ptr) -> Ptr {
    boundary(|| {
        let id = match owners().get(&(clip as usize)) {
            Some(Handle::Clip(id)) => *id,
            _ => return Err(Error::StaleId),
        };
        // 所有して渡された参照だけを返す。共有された ID は最終解放まで
        // 同じ世代を指し、登録解除後の利用はセッション側で拒否する。
        unsafe { crate::dec_ref(clip) };
        with_session(session, |s| s.release(id))?;
        Ok(null_mut())
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_close_v1(session: Ptr) -> Ptr {
    boundary(|| {
        let Handle::Session(_) = consume(session)? else {
            return Err(Error::StaleId);
        };
        Ok(null_mut())
    })
}
