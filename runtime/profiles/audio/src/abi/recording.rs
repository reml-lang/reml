//! 録音の開始と保存は別々に権限を検査する。録音結果はセッションを閉じた後も参照できる。
use super::*;
use crate::profile_audio::input::{Stop, Take, TakeId};

fn take_id(ptr: Ptr) -> Result<TakeId, Error> {
    match owners().get(&(ptr as usize)) {
        Some(Handle::TakeId(id)) => Ok(*id),
        _ => Err(Error::StaleId),
    }
}

fn take_handle(ptr: Ptr) -> Result<Arc<Mutex<Take>>, Error> {
    match owners().get(&(ptr as usize)) {
        Some(Handle::Take(take)) => Ok(take.clone()),
        _ => Err(Error::StaleId),
    }
}

pub(super) fn list(items: Vec<Ptr>) -> Ptr {
    unsafe {
        let result = crate::collections_list_abi::runtime_build_ptr_list_payload(&items);
        for item in items {
            crate::dec_ref(item);
        }
        result
    }
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_start_input_v1(session: Ptr, frames: Ptr, launch: u64) -> Ptr {
    boundary(|| {
        let id = with_session(session, |s| s.start_input(launch, number(frames)?))?;
        register(Handle::TakeId(id))
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_input_level_v1(session: Ptr, id: Ptr) -> Ptr {
    boundary(|| {
        let id = take_id(id)?;
        let (frames, peak) = with_session(session, |s| s.input_level(id))?;
        Ok(unsafe {
            named_record(
                vec![
                    crate::reml_box_i64(frames as i64),
                    crate::reml_box_float(peak as f64),
                ],
                b"frames\x1fpeak",
            )
        })
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_finish_input_v1(session: Ptr, id: Ptr, mode: Ptr) -> Ptr {
    boundary(|| {
        let id = take_id(id)?;
        let stop = Stop::from_mode(number::<u8>(mode)?)?;
        let Some(done) = with_session(session, |s| s.finish_input(id, stop))? else {
            return Ok(null_mut());
        };
        let gaps = list(
            done.gaps
                .iter()
                .map(|g| unsafe {
                    named_record(
                        vec![
                            crate::reml_box_i64(g.start as i64),
                            crate::reml_box_i64(g.frames as i64),
                        ],
                        b"start\x1fframes",
                    )
                })
                .collect(),
        );
        let frames = done.frames();
        let reason = done.reason;
        let recoverable = done.recoverable();
        let key = register(Handle::TakeId(id))?;
        let value = register(Handle::Take(Arc::new(Mutex::new(done))))?;
        Ok(unsafe {
            named_record(
                vec![
                    key,
                    value,
                    crate::reml_box_i64(frames as i64),
                    crate::reml_adt_new(reason as i32, null_mut()),
                    gaps,
                    crate::reml_box_bool(recoverable as u8),
                ],
                b"id\x1ftake\x1fframes\x1freason\x1fgaps\x1frecoverable",
            )
        })
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_save_take_v1(take: Ptr, path: Ptr, launch: u64) -> Ptr {
    boundary(|| {
        let (_, stage) =
            crate::launch_capability_abi::native_graphics_launch(launch, "io.fs.write")
                .ok_or(Error::ProviderMissing)?;
        let granted = stage == Some(reml_mir::CapabilityStage::Stable);
        let path = unsafe { crate::net_string_from_value(path) }.ok_or(Error::Invalid)?;
        let take = take_handle(take)?;
        let saved = take
            .lock()
            .map_err(|_| Error::Engine)?
            .save(path.as_ref(), granted)?;
        let key = register(Handle::TakeId(saved.id))?;
        Ok(unsafe {
            named_record(
                vec![
                    key,
                    crate::reml_box_i64(saved.frames as i64),
                    crate::reml_box_i64(saved.clipped as i64),
                ],
                b"id\x1fframes\x1fclipped",
            )
        })
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_waveform_v1(take: Ptr, columns: Ptr) -> Ptr {
    boundary(|| {
        let handle = take_handle(take)?;
        let ranges = handle
            .lock()
            .map_err(|_| Error::Engine)?
            .waveform(number(columns)?);
        Ok(list(
            ranges
                .into_iter()
                .map(|(low, high)| unsafe {
                    named_record(
                        vec![
                            crate::reml_box_float(low as f64),
                            crate::reml_box_float(high as f64),
                        ],
                        b"low\x1fhigh",
                    )
                })
                .collect(),
        ))
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_write_chunk_v1(
    session: Ptr,
    path: Ptr,
    frames: Ptr,
    last: Ptr,
    launch: u64,
) -> Ptr {
    boundary(|| {
        let (_, stage) =
            crate::launch_capability_abi::native_graphics_launch(launch, "io.fs.write")
                .ok_or(Error::ProviderMissing)?;
        let granted = stage == Some(reml_mir::CapabilityStage::Stable);
        if last.is_null() || unsafe { crate::reml_get_type_tag(last) } != crate::REML_TAG_BOOL {
            return Err(Error::Invalid);
        }
        let path = unsafe { crate::net_string_from_value(path) }.ok_or(Error::Invalid)?;
        let last = unsafe { crate::reml_unbox_bool(last) };
        let clipped = with_session(session, |s| {
            s.write_chunk(path.as_ref(), number(frames)?, last, granted)
        })?;
        Ok(unsafe { crate::reml_box_i64(clipped as i64) })
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_queue_output_v1(session: Ptr, frames: Ptr) -> Ptr {
    boundary(|| {
        with_session(session, |s| s.queue_output(number(frames)?))?;
        Ok(null_mut())
    })
}
