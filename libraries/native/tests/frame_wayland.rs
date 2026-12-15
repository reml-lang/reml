//! ランタイムと同じフレーム処理を、公開 AOT の対応判定とは独立に試す。
#[path = "../../../runtime/profiles/gui/src"]
mod profile_gui {
    #[path = "../../../libraries/native/tests/wayland_client.rs"]
    mod client;
    mod edit;
    pub mod frame;
    pub mod game;
    mod input;
    pub mod ui;
    pub use input::Input;
    mod ime_client;
    #[path = "../../../libraries/native/tests/ime_wayland.rs"]
    mod ime_tests;
    mod ime_wayland;
    use client::*;
    use frame::{CpuSurface, Rect};
    extern "C" {
        fn wh_wayland_shm() -> Raw;
    }

    #[test]
    fn rust_canvas_on_wayland() {
        // SAFETY: with_window が描画中の窓と接続を保持する。
        with_window(|window| unsafe {
            let mut surface = CpuSurface::new(1, 1).unwrap();
            surface
                .attach_wayland(wh_wayland_shm(), wh_wayland_surface(window))
                .unwrap();
            let mut replay = Replay::new(surface.resources());
            let mut m = Metrics::default();
            for i in 0..3 {
                let x = replay.advance(i);
                assert_eq!(wh_window_get_metrics(window, &mut m), 0);
                let id = surface.resize(m.width, m.height, m.scale).unwrap();
                let rect = Rect {
                    x: 0.,
                    y: 0.,
                    width: m.width,
                    height: m.height,
                };
                surface
                    .with_frame(id, rect, |c| replay.draw(c, &m))
                    .unwrap()
                    .unwrap();
                let (bytes, stride) = surface.pixels().unwrap();
                let red =
                    (10. * m.scale) as usize * stride + ((x as f64 + 2.) * m.scale) as usize * 4;
                assert_eq!(&bytes[red..red + 4], &[255, 0, 0, 255]);
                let score = stride * (32. * m.scale) as usize..stride * (68. * m.scale) as usize;
                assert!(bytes[score].chunks_exact(4).any(|p| p[1] > 0));
                let button = stride * (74. * m.scale) as usize + (10. * m.scale) as usize * 4;
                assert_eq!(&bytes[button..button + 4], &[0, 128, 64, 255]);
                surface.present_wayland().unwrap();
                assert!(wl_display_roundtrip(wh_wayland_display()) >= 0);
            }
            replay.pause();
            if let Ok(scale) = std::env::var("REML_TEST_SCALE") {
                assert_eq!(m.scale, scale.parse::<f64>().unwrap());
            }
        });
    }

    #[cfg(reml_gui_gpu)]
    #[test]
    fn rust_gpu_on_wayland() {
        let path = std::env::var_os("REML_TEST_EGL").unwrap();
        client::run(std::path::Path::new(&path));
    }
}
