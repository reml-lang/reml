//! OS の UI スレッドで実行する。EGL の場所を明示したときだけ実窓を作る。
fn main() {
    if let Some(path) = std::env::var_os("REML_GUI_EGL") {
        #[cfg(reml_gui_gpu)]
        live::run(std::path::Path::new(&path));
        #[cfg(not(reml_gui_gpu))]
        panic!("GPU を有効にしてから {:?} を指定してください", path);
    } else {
        eprintln!("実窓試験を省略。REML_GUI_EGL が未指定です");
    }
}

#[cfg(all(reml_gui_gpu, target_os = "linux"))]
use reml_runtime::profile_gui;
#[cfg(all(reml_gui_gpu, target_os = "linux"))]
#[path = "../../libraries/native/tests/wayland_client.rs"]
mod live;

#[cfg(all(reml_gui_gpu, any(target_os = "macos", windows)))]
mod live {
    use reml_runtime::profile_gui::frame::*;
    use std::{
        cell::Cell,
        ffi::{c_char, c_void},
        path::Path,
        ptr,
    };
    type Raw = *mut c_void;
    #[repr(C)]
    struct Options {
        title: *const c_char,
        width: f64,
        height: f64,
        owner: Raw,
        callback: unsafe extern "C" fn(Raw, *const Event, Raw),
        userdata: Raw,
    }
    #[repr(C)]
    struct Event {
        kind: i32,
    } // 先頭フィールドのみ読む。
    #[derive(Default)]
    #[repr(C)]
    struct Metrics {
        width: f64,
        height: f64,
        pixel_width: u32,
        pixel_height: u32,
        scale: f64,
    }
    unsafe fn metrics(window: Raw) -> Metrics {
        let mut result = Metrics::default();
        assert_eq!(unsafe { wh_window_get_metrics(window, &mut result) }, 0);
        assert!(result.pixel_width > 0 && result.pixel_height > 0 && result.scale > 0.);
        result
    }
    #[cfg(target_os = "macos")]
    extern "C" {
        fn libcocoa_pool_create() -> Raw;
        fn libcocoa_release(value: Raw);
        fn libcocoa_application_initialize() -> bool;
    }
    extern "C" {
        #[cfg(windows)]
        fn wh_win32_initialize() -> i32;
        fn wh_window_get_metrics(window: Raw, metrics: *mut Metrics) -> i32;
        fn wh_context_create(out: *mut Raw) -> i32;
        fn wh_context_destroy(host: Raw) -> i32;
        fn wh_window_create(host: Raw, options: *const Options, out: *mut Raw) -> i32;
        fn wh_window_destroy(window: Raw) -> i32;
        fn wh_window_set_shown(window: Raw, shown: bool) -> i32;
        fn wh_window_set_content_size(window: Raw, w: f64, h: f64) -> i32;
        fn wh_window_request_close(window: Raw, request: *mut u64) -> i32;
        fn wh_window_resolve_close(window: Raw, request: u64, decision: i32) -> i32;
        #[cfg_attr(windows, link_name = "wh_win32_window")]
        #[cfg_attr(target_os = "macos", link_name = "wh_macos_content_view")]
        fn parent(window: Raw) -> Raw;
    }

    unsafe extern "C" fn record(_: Raw, event: *const Event, data: Raw) {
        let change = unsafe { &*data.cast::<Cell<Option<FrameError>>>() };
        match unsafe { (*event).kind } {
            0 | 1 => change.set(Some(FrameError::Closed)),
            2 => change.set(Some(FrameError::Stale)),
            _ => {}
        }
    }

    pub fn run(path: &Path) {
        static_assertions::assert_not_impl_any!(GpuDevice: Send, Sync);
        static_assertions::assert_not_impl_any!(CpuSurface: Send, Sync);
        let other = path.to_owned();
        assert_eq!(
            std::thread::spawn(move || unsafe { GpuDevice::open(&other).err() })
                .join()
                .unwrap(),
            Some(FrameError::WrongThread)
        );
        // SAFETY: 手元で指定した EGL を使い、ホストと通知先は GPU 解放後まで保持する。
        unsafe {
            #[cfg(target_os = "macos")]
            let pool = libcocoa_pool_create();
            #[cfg(target_os = "macos")]
            assert!(libcocoa_application_initialize());
            #[cfg(windows)]
            assert_eq!(wh_win32_initialize(), 0);
            let mut host = ptr::null_mut();
            assert_eq!(wh_context_create(&mut host), 0);
            let mut windows = [ptr::null_mut(); 2];
            let changes = [Cell::<Option<FrameError>>::new(None), Cell::new(None)];
            let mut gpu = GpuDevice::open(path).unwrap();
            assert!(matches!(GpuDevice::open(path), Err(FrameError::Busy)));
            for (i, window) in windows.iter_mut().enumerate() {
                let options = Options {
                    title: c"Reml G2".as_ptr(),
                    width: 160.,
                    height: 80.,
                    owner: ptr::null_mut(),
                    callback: record,
                    userdata: ptr::from_ref(&changes[i]).cast_mut().cast(),
                };
                assert_eq!(wh_window_create(host, &options, window), 0);
                assert_eq!(wh_window_set_shown(*window, true), 0);
                let m = metrics(*window);
                gpu.attach(
                    i as u64,
                    7,
                    parent(*window),
                    m.pixel_width,
                    m.pixel_height,
                    m.scale,
                )
                .unwrap();
            }
            let mut key = gpu.generation(0).unwrap();
            let second = gpu.generation(1).unwrap();
            let resources = gpu.resources(key).unwrap();
            let image = resources
                .image(1, 2, &[255, 0, 0, 128, 0, 255, 0, 255])
                .unwrap();
            let font = resources.font(None, 15.).unwrap();
            let text = resources.text(font, "得点 42").unwrap();
            assert_eq!(
                resources
                    .hit_test(text, resources.caret_x(text, 3).unwrap())
                    .unwrap(),
                3
            );
            let scene = |c: &mut Canvas<'_>| {
                c.fill(0., 0., 160., 80., 0xff0000ff);
                c.save();
                c.translate(8., 8.);
                c.clip(0., 0., 32., 32.);
                c.fill(0., 0., 64., 32., 0x80ff0000);
                c.image(image, 4., 4.)?;
                c.restore();
                c.stroke((8., 42.), (80., 42.), 1., 0xffffffff);
                c.text(text, 8., 64., 0xffffffff)
            };
            for i in 0..3 {
                assert_eq!(gpu.with_frame(key, scene), Ok(Some(())));
                let stats = gpu.stats(key).unwrap();
                println!("GPU {i} {stats:?}");
                assert_eq!((stats.commands, stats.submit_calls), (9, 1));
                if i > 0 {
                    assert_eq!(stats.command_growth_bytes, 0);
                }
                gpu.with_frame(second, |c| {
                    c.fill(0., 0., 160., 80., 0xffff0000);
                    Ok(())
                })
                .unwrap();
            }
            let stale = Generation {
                window_generation: 6,
                ..key
            };
            assert_eq!(gpu.with_frame(stale, scene), Err(FrameError::Stale));
            let m = metrics(windows[0]);
            let paused = gpu.resize(key, 0, 0, m.scale).unwrap();
            assert_eq!(
                gpu.with_frame(paused, |_| -> Result<(), FrameError> { unreachable!() }),
                Ok(None)
            );
            assert_eq!(gpu.with_frame(key, scene), Err(FrameError::Stale));
            key = gpu
                .resize(paused, m.pixel_width, m.pixel_height, m.scale)
                .unwrap();
            changes[0].set(None);
            assert_eq!(
                gpu.with_frame(key, |c| {
                    scene(c)?;
                    assert_eq!(wh_window_set_content_size(windows[0], 180., 90.), 0);
                    changes[0].take().map_or(Ok(()), Err)
                }),
                Err(FrameError::Stale)
            );
            let m = metrics(windows[0]);
            key = gpu
                .resize(key, m.pixel_width, m.pixel_height, m.scale)
                .unwrap();
            assert_eq!(gpu.with_frame(key, scene), Ok(Some(())));
            let aborted = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _ = gpu.with_frame(key, |_| -> Result<(), FrameError> {
                    panic!("試験用の中断")
                });
            }));
            assert!(aborted.is_err());
            assert_eq!(gpu.with_frame(key, scene), Ok(Some(())));
            gpu.context_lost();
            assert_eq!(gpu.with_frame(key, scene), Err(FrameError::ContextLost));
            gpu.recover().unwrap();
            assert_eq!(gpu.with_frame(key, scene), Err(FrameError::Stale));
            key = gpu.generation(0).unwrap();
            assert_eq!(gpu.with_frame(key, scene), Ok(Some(())));
            let resources = gpu.resources(key).unwrap();
            assert!(resources.remove_image(image) && !resources.remove_image(image));
            assert!(resources.remove_font(font));
            assert_eq!(resources.width(text), Err(FrameError::Stale));
            assert_eq!(gpu.with_frame(key, scene), Err(FrameError::Stale));
            let mut request = 0;
            changes[0].set(None);
            assert_eq!(
                gpu.with_frame(key, |_| {
                    assert_eq!(wh_window_request_close(windows[0], &mut request), 0);
                    changes[0].take().map_or(Ok(()), Err)
                }),
                Err(FrameError::Closed)
            );
            gpu.detach(key).unwrap();
            assert_eq!(gpu.detach(key), Err(FrameError::Stale));
            assert_eq!(wh_window_resolve_close(windows[0], request, 1), 0);
            assert_eq!(wh_window_destroy(windows[0]), 0);
            let second = gpu.generation(1).unwrap();
            assert_eq!(gpu.with_frame(second, |_| Ok(())), Ok(Some(())));
            drop(gpu);
            assert_eq!(wh_window_destroy(windows[1]), 0);
            assert_eq!(wh_context_destroy(host), 0);
            #[cfg(target_os = "macos")]
            libcocoa_release(pool);
            println!("2窓の提示・中止・世代・復旧・閉鎖を確認");
        }
    }
}
