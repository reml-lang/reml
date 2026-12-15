//! オフライン処理専用のコピー境界。
use super::*;
use crate::collections_list_abi::{reml_runtime_list_length, runtime_collect_ptr_list};

#[no_mangle]
pub extern "C" fn reml_profile_audio_read_block_v1(
    session: Ptr,
    clip: Ptr,
    start: Ptr,
    frames: Ptr,
) -> Ptr {
    boundary(|| {
        let clip = match owners().get(&(clip as usize)) {
            Some(Handle::Clip(c)) => *c,
            _ => return Err(Error::StaleId),
        };
        let start = number::<usize>(start)?;
        let (rate, channels, pcm) =
            with_session(session, |s| s.read_block(clip, start, number(frames)?))?;
        Ok(unsafe {
            let samples = recording::list(
                pcm.into_iter()
                    .map(|x| crate::reml_box_float(x.into()))
                    .collect(),
            );
            named_record(
                vec![
                    crate::reml_box_i64(start as i64),
                    crate::reml_box_i64(rate.into()),
                    crate::reml_box_i64(channels.into()),
                    samples,
                ],
                b"start\x1frate\x1fchannels\x1fsamples",
            )
        })
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_audio_block_clip_v1(session: Ptr, block: Ptr) -> Ptr {
    boundary(|| {
        let _start = number::<usize>(field(block, c"start")?)?;
        let rate = number(field(block, c"rate")?)?;
        let channels = number(field(block, c"channels")?)?;
        let data = field(block, c"samples")?;
        if !matches!(
            unsafe { crate::reml_get_type_tag(data) },
            crate::REML_TAG_ARRAY | crate::REML_TAG_LIST
        ) {
            return Err(Error::Invalid);
        }
        if reml_runtime_list_length(data) > (2 * super::super::processor::BLOCK_LIMIT) as i64 {
            return Err(Error::Capacity);
        }
        let pcm = unsafe { runtime_collect_ptr_list(data) }
            .into_iter()
            .map(float)
            .collect::<Result<Vec<_>, _>>()?;
        let clip = with_session(session, |s| s.block_clip(rate, channels, pcm))?;
        register(Handle::Clip(clip))
    })
}
