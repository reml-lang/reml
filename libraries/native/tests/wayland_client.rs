//! Cargo の実窓試験と、Linux の CMake 単体試験で共有するクライアント。
#[path = "game_wayland.rs"]
mod replay;
pub(super) use replay::Replay;
use std::ffi::{c_char, c_void};
use std::ptr::null_mut;

pub(super) type Raw = *mut c_void;
#[repr(C)]
struct Options {
    title: *const c_char,
    width: f64,
    height: f64,
    owner: Raw,
    handler: Option<unsafe extern "C" fn(Raw, *const c_void, Raw)>,
    data: Raw,
}
#[repr(C)]
#[derive(Default)]
pub(super) struct Metrics {
    pub(super) width: f64,
    pub(super) height: f64,
    pub(super) pixels_x: u32,
    pub(super) pixels_y: u32,
    pub(super) scale: f64,
}
extern "C" {
    fn wh_wayland_initialize() -> i32;
    fn wh_wayland_shutdown() -> i32;
    fn wh_wayland_dispatch(ms: i32) -> i32;
    fn wh_wayland_configured(window: Raw) -> bool;
    pub(super) fn wh_wayland_display() -> Raw;
    pub(super) fn wl_display_roundtrip(display: Raw) -> i32;
    pub(super) fn wh_wayland_surface(window: Raw) -> Raw;
    fn wh_context_create(out: *mut Raw) -> i32;
    fn wh_context_destroy(context: Raw) -> i32;
    fn wh_window_create(context: Raw, options: *const Options, out: *mut Raw) -> i32;
    fn wh_window_set_shown(window: Raw, visible: bool) -> i32;
    pub(super) fn wh_window_get_metrics(window: Raw, out: *mut Metrics) -> i32;
    fn wh_window_destroy(window: Raw) -> i32;
}

pub(super) fn with_window(run: impl FnOnce(Raw)) {
    let options = Options {
        title: c"Reml".as_ptr(),
        width: 192.,
        height: 128.,
        owner: null_mut(),
        handler: None,
        data: null_mut(),
    };
    let (mut context, mut window) = (null_mut(), null_mut());
    // SAFETY: 全処理は初期化を行った同じスレッド。借用中は親の窓を保持する。
    unsafe {
        assert_eq!(wh_wayland_initialize(), 0);
        assert_eq!(wh_context_create(&mut context), 0);
        assert_eq!(wh_window_create(context, &options, &mut window), 0);
        assert_eq!(wh_window_set_shown(window, true), 0);
        for _ in 0..40 {
            if wh_wayland_configured(window) {
                break;
            }
            assert_eq!(wh_wayland_dispatch(100), 0);
        }
        assert!(wh_wayland_configured(window));
        run(window);
        assert_eq!(wh_window_destroy(window), 0);
        assert_eq!(wh_context_destroy(context), 0);
        assert_eq!(wh_wayland_shutdown(), 0);
    }
}

#[cfg(reml_gui_gpu)]
pub(super) fn run(path: &std::path::Path) {
    use crate::profile_gui::frame::{FrameError, GpuDevice};
    // SAFETY: 検証用の EGL を使い、窓と接続をデバイスの破棄まで保持する。
    with_window(|window| unsafe {
        let other = path.to_owned();
        assert_eq!(
            std::thread::spawn(move || GpuDevice::open(&other).err())
                .join()
                .unwrap(),
            Some(FrameError::WrongThread)
        );
        let mut gpu = GpuDevice::open(path).unwrap();
        assert_eq!(GpuDevice::open(path).err(), Some(FrameError::Busy));
        let mut m = Metrics::default();
        assert_eq!(wh_window_get_metrics(window, &mut m), 0);
        let mut key = gpu
            .attach(
                1,
                1,
                wh_wayland_surface(window),
                m.pixels_x,
                m.pixels_y,
                m.scale,
            )
            .unwrap();
        let mut replay = Replay::new(gpu.resources(key).unwrap());
        for i in 0..3 {
            let x = replay.advance(i);
            assert_eq!(wh_window_get_metrics(window, &mut m), 0);
            let previous = key;
            key = gpu.resize(key, m.pixels_x, m.pixels_y, m.scale).unwrap();
            if previous != key {
                assert_eq!(gpu.resources(previous).err(), Some(FrameError::Stale));
            }
            if i == 2 {
                gpu.context_lost();
                assert_eq!(gpu.resources(key).err(), Some(FrameError::ContextLost));
                gpu.recover().unwrap();
                assert_eq!(gpu.resources(key).err(), Some(FrameError::Stale));
                key = gpu.generation(1).unwrap();
            }
            gpu.with_frame(key, |c| replay.draw(c, &m))
                .unwrap()
                .unwrap();
            assert!(wl_display_roundtrip(wh_wayland_display()) >= 0);
            println!(
                "Wayland Ganesh {}x{} {}倍 x={x}",
                m.pixels_x, m.pixels_y, m.scale
            );
        }
        replay.pause();
        if let Ok(scale) = std::env::var("REML_TEST_SCALE") {
            assert_eq!(m.scale, scale.parse::<f64>().unwrap());
        }
        gpu.detach(key).unwrap();
        assert_eq!(gpu.resources(key).err(), Some(FrameError::Stale));
    });
}
