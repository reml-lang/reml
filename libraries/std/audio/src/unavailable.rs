//! miniaudio を組み込まないランタイムの `std.audio`。どの操作も `Unavailable` を返す。

use std::collections::BTreeMap;
use std::ffi::c_void;

type Ptr = *mut c_void;

/// `AudioErrorKind::Unavailable` のタグ。
const UNAVAILABLE: i32 = 12;

fn unavailable() -> Ptr {
    unsafe {
        crate::reml_result_err_payload(crate::native_record::error_record(
            UNAVAILABLE,
            "std.audio.unavailable",
            "この実行環境では音声を使えません",
            BTreeMap::new(),
        ))
    }
}

// セッションを作れないので、所有権を受け取る操作にも解放するものがない。
macro_rules! operations {
    ($($symbol:ident($($_name:ident: $ty:ty),+);)+) => {
        $(
            #[no_mangle]
            pub extern "C" fn $symbol($(_: $ty),+) -> Ptr {
                unavailable()
            }
        )+
    };
}

operations! {
    reml_std_audio_adjust_v1(session: Ptr, voice: Ptr, node: Ptr, value: Ptr);
    reml_std_audio_apply_mix_v1(session: Ptr, layers: Ptr);
    reml_std_audio_block_clip_v1(session: Ptr, block: Ptr);
    reml_std_audio_bus_gain_v1(session: Ptr, bus: Ptr, gain: Ptr);
    reml_std_audio_check_graph_v1(session: Ptr, nodes: Ptr, frames: Ptr);
    reml_std_audio_close_v1(session: Ptr);
    reml_std_audio_connect_output_v1(session: Ptr, launch: u64);
    reml_std_audio_control_v1(session: Ptr, voice: Ptr, change: Ptr);
    reml_std_audio_decode_v1(session: Ptr, input: Ptr);
    reml_std_audio_disconnect_output_v1(session: Ptr);
    reml_std_audio_duck_v1(session: Ptr, bus: Ptr, env: Ptr);
    reml_std_audio_finish_input_v1(session: Ptr, id: Ptr, mode: Ptr);
    reml_std_audio_input_level_v1(session: Ptr, id: Ptr);
    reml_std_audio_next_frame_v1(session: Ptr);
    reml_std_audio_offline_v1(format: Ptr);
    reml_std_audio_open_track_v1(session: Ptr, path: Ptr, launch: u64);
    reml_std_audio_pause_track_v1(session: Ptr, track: Ptr, paused: Ptr);
    reml_std_audio_play_v1(session: Ptr, clip: Ptr, options: Ptr);
    reml_std_audio_poll_v1(session: Ptr);
    reml_std_audio_pump_v1(session: Ptr, frames: Ptr);
    reml_std_audio_queue_output_v1(session: Ptr, frames: Ptr);
    reml_std_audio_read_block_v1(session: Ptr, clip: Ptr, start: Ptr, frames: Ptr);
    reml_std_audio_release_v1(session: Ptr, clip: Ptr);
    reml_std_audio_remove_track_v1(session: Ptr, track: Ptr);
    reml_std_audio_render_wav_v1(session: Ptr, frames: Ptr);
    reml_std_audio_save_take_v1(take: Ptr, path: Ptr, launch: u64);
    reml_std_audio_seek_track_v1(session: Ptr, track: Ptr, frame: Ptr);
    reml_std_audio_start_input_v1(session: Ptr, frames: Ptr, launch: u64);
    reml_std_audio_stop_v1(session: Ptr, voice: Ptr, frame: Ptr);
    reml_std_audio_stop_all_v1(session: Ptr);
    reml_std_audio_synth_v1(session: Ptr, nodes: Ptr, frames: Ptr, options: Ptr);
    reml_std_audio_track_position_v1(session: Ptr, track: Ptr);
    reml_std_audio_wait_output_v1(session: Ptr, frames: Ptr);
    reml_std_audio_wake_at_remaining_v1(session: Ptr, window: Ptr, frames: Ptr);
    reml_std_audio_waveform_v1(take: Ptr, columns: Ptr);
    reml_std_audio_write_chunk_v1(session: Ptr, path: Ptr, frames: Ptr, last: Ptr, launch: u64);
}

#[no_mangle]
pub extern "C" fn reml_std_audio_value_release_v1(_: Ptr) -> bool {
    false
}

#[cfg(test)]
pub(crate) fn owns(export: &crate::stdlib::GeneratedExpectedExport) -> bool {
    export.canonical_path.starts_with("std.audio.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use reml_contracts::stdlib::v3::{audio_catalog_contract, SurfaceDeclaration};

    #[test]
    fn the_error_tag_matches_the_declaration() {
        let contract = audio_catalog_contract();
        let tag = contract
            .surfaces
            .iter()
            .filter(|surface| surface.canonical_path == "AudioErrorKind::Unavailable")
            .find_map(|surface| match &surface.declaration {
                SurfaceDeclaration::Constructor(declaration) => declaration.explicit_tag,
                _ => None,
            });
        assert_eq!(tag, Some(UNAVAILABLE as u32));
    }
}
