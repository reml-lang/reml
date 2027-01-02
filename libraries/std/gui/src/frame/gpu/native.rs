//! 描画先だけを所有し、親の窓とディスプレイはホストから借用する。
use super::{check, FrameError, NonNull, Raw, Size};
use std::ffi::CStr;

pub(super) struct View(NonNull<std::ffi::c_void>);

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    extern "C" {
        fn pthread_main_np() -> i32;
        fn gp_open(path: *const std::ffi::c_char, out: *mut Raw) -> i32;
        fn gp_metal_attach(parent: Raw) -> Raw;
        fn gp_metal_layer(view: Raw, scale: f64, width: u32, height: u32) -> Raw;
        fn gp_metal_release(view: Raw);
    }
    pub fn on_ui_thread() -> bool {
        unsafe { pthread_main_np() != 0 }
    }
    pub unsafe fn open(path: &CStr, out: &mut Raw) -> Result<(), FrameError> {
        check(unsafe { gp_open(path.as_ptr(), out) })
    }
    impl View {
        pub unsafe fn new(parent: Raw, _: Size) -> Result<Self, FrameError> {
            NonNull::new(unsafe { gp_metal_attach(parent) })
                .map(Self)
                .ok_or(FrameError::Unavailable)
        }
        pub fn layer(&self, size: Size) -> Raw {
            // SAFETY: attach から detach まで同じ UI スレッドで親の借用を維持する。
            unsafe {
                gp_metal_layer(
                    self.0.as_ptr(),
                    size.scale,
                    size.width.max(1),
                    size.height.max(1),
                )
            }
        }
    }
    impl Drop for View {
        fn drop(&mut self) {
            unsafe { gp_metal_release(self.0.as_ptr()) }
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    extern "C" {
        fn wh_wayland_display() -> Raw;
        fn gp_open_wayland(path: *const std::ffi::c_char, display: Raw, out: *mut Raw) -> i32;
        fn wl_egl_window_create(surface: Raw, width: i32, height: i32) -> Raw;
        fn wl_egl_window_resize(window: Raw, width: i32, height: i32, dx: i32, dy: i32);
        fn wl_egl_window_destroy(window: Raw);
    }
    pub fn on_ui_thread() -> bool {
        // libwindowhost は初期化を担当したスレッドだけに接続を貸し出す。
        !unsafe { wh_wayland_display() }.is_null()
    }
    pub unsafe fn open(path: &CStr, out: &mut Raw) -> Result<(), FrameError> {
        check(unsafe { gp_open_wayland(path.as_ptr(), wh_wayland_display(), out) })
    }
    impl View {
        pub unsafe fn new(parent: Raw, size: Size) -> Result<Self, FrameError> {
            if parent.is_null() {
                return Err(FrameError::Unavailable);
            }
            // SAFETY: parent は同じ接続上の wl_surface。寸法は Size で検査済み。
            NonNull::new(unsafe {
                wl_egl_window_create(parent, size.width.max(1) as i32, size.height.max(1) as i32)
            })
            .map(Self)
            .ok_or(FrameError::Unavailable)
        }
        pub fn layer(&self, size: Size) -> Raw {
            let window = self.0.as_ptr();
            // SAFETY: wl_surface の倍率は窓側で更新済み。ここではバッファの物理寸法を渡す。
            unsafe {
                wl_egl_window_resize(
                    window,
                    size.width.max(1) as i32,
                    size.height.max(1) as i32,
                    0,
                    0,
                )
            };
            window
        }
    }
    impl Drop for View {
        fn drop(&mut self) {
            // SAFETY: EGLSurface を先に解放し、wl_surface が有効な間に破棄する。
            unsafe { wl_egl_window_destroy(self.0.as_ptr()) }
        }
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    extern "C" {
        fn wh_win32_ui_thread() -> bool;
        fn gp_open(path: *const std::ffi::c_char, out: *mut Raw) -> i32;
    }
    pub fn on_ui_thread() -> bool {
        unsafe { wh_win32_ui_thread() }
    }
    pub unsafe fn open(path: &CStr, out: &mut Raw) -> Result<(), FrameError> {
        check(unsafe { gp_open(path.as_ptr(), out) })
    }
    impl View {
        pub unsafe fn new(parent: Raw, _: Size) -> Result<Self, FrameError> {
            NonNull::new(parent)
                .map(Self)
                .ok_or(FrameError::Unavailable)
        }
        pub fn layer(&self, _: Size) -> Raw {
            // HWND は EGLSurface より長く生存する。所有者は libwindowhost。
            self.0.as_ptr()
        }
    }
}

pub(super) use platform::{on_ui_thread, open};
