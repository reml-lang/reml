//! libaudiomix の ABI。ポインターの貸出期間と領域長は Session が保証する。
use std::ffi::{c_int, c_void};

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub(super) struct Format {
    pub rate: u32,
    pub channels: u32,
    pub frames: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub(super) struct Voice {
    pub slot: u32,
    pub generation: u32,
}

#[repr(C)]
pub(super) struct Exit {
    pub voice: Voice,
    pub fade: u64,
}

#[repr(C)]
pub(super) struct Cue {
    pub pcm: *const f32,
    pub frames: u64,
    pub start: u64,
    pub fade: u64,
    pub bus: u32,
    pub repeat: u32,
    pub gain: f32,
    pub pan: f32,
}

#[repr(C)]
#[derive(Default)]
pub(super) struct Event {
    pub voice: Voice,
    pub frame: u64,
    pub kind: c_int,
}

extern "C" {
    pub(super) fn am_create(
        rate: u32,
        channels: u32,
        voices: u32,
        buses: u32,
        out: *mut *mut c_void,
    ) -> c_int;
    pub(super) fn am_destroy(m: *mut c_void);
    pub(super) fn am_play_generated(m: *mut c_void, cue: Cue, voice: *mut Voice) -> c_int;
    pub(super) fn am_play(m: *mut c_void, cue: Cue, voice: *mut Voice) -> c_int;
    pub(super) fn am_stop(m: *mut c_void, voice: Voice, frame: u64) -> c_int;
    pub(super) fn am_stop_all(m: *mut c_void);
    pub(super) fn am_change_loops(
        m: *mut c_void,
        exits: *const Exit,
        leaving: u32,
        cues: *const Cue,
        voices: *mut Voice,
        entering: u32,
    ) -> c_int;
    pub(super) fn am_duck(
        m: *mut c_void,
        bus: u32,
        scale: f32,
        attack: u32,
        hold: u32,
        release: u32,
    ) -> c_int;
    pub(super) fn am_bus_gain(m: *mut c_void, bus: u32, gain: f32) -> c_int;
    pub(super) fn am_position(m: *const c_void) -> u64;
    pub(super) fn am_poll(m: *mut c_void, event: *mut Event) -> c_int;
    pub(super) fn am_render(m: *mut c_void, output: *mut f32, frames: u32) -> c_int;
    pub(super) fn am_wav_info(src: *const u8, bytes: usize, format: *mut Format) -> c_int;
    pub(super) fn am_wav_read(
        src: *const u8,
        bytes: usize,
        output: *mut f32,
        samples: usize,
    ) -> c_int;
    pub(super) fn am_convert_size(source: Format, rate: u32, frames: *mut u64) -> c_int;
    pub(super) fn am_convert(
        source: Format,
        input: *const f32,
        rate: u32,
        channels: u32,
        output: *mut f32,
        capacity: usize,
    ) -> c_int;
    pub(super) fn am_wav_size(format: Format, bytes: *mut usize) -> c_int;
    pub(super) fn am_wav_write(
        format: Format,
        input: *const f32,
        dst: *mut u8,
        bytes: usize,
        clipped: *mut u64,
    ) -> c_int;
}
