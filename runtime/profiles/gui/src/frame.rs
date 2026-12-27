//! UI スレッドで所有する描画先。描画が成功したときだけ変更矩形を公開する。

mod commands;
#[cfg(reml_gui_gpu)]
mod gpu;
#[cfg(reml_gui_gpu)]
pub use gpu::GpuDevice;
mod resources;
pub mod scene;
use commands::Batch;
pub use commands::{Canvas, FrameStats};
pub use resources::{FontId, ImageId, Interval, Resources, TextId};

use std::{
    ffi::c_void,
    marker::PhantomData,
    ptr::{self, NonNull},
    rc::Rc,
};

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Pixels {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[repr(C)]
struct Metrics {
    width: f64,
    height: f64,
    scale: f64,
    pixel_width: u32,
    pixel_height: u32,
    generation: u64,
}

#[repr(C)]
struct Image {
    rgba: *const u8,
    stride: usize,
    size: usize,
}

// libuisurface と libdraw の公開 C ABI。借用ポインターはこのモジュール内でのみ使用する。
extern "C" {
    fn uisurface_create() -> *mut c_void;
    fn uisurface_destroy(surface: *mut c_void);
    #[cfg(target_os = "linux")]
    fn uisurface_wayland_attach(surface: *mut c_void, shm: *mut c_void, window: *mut c_void)
        -> i32;
    #[cfg(target_os = "linux")]
    fn uisurface_wayland_present(surface: *mut c_void) -> i32;
    #[cfg(windows)]
    fn uisurface_win32_attach(
        surface: *mut c_void,
        parent: *mut c_void,
        options: *const c_void,
    ) -> i32;
    #[cfg(target_os = "macos")]
    fn uisurface_macos_attach(
        surface: *mut c_void,
        parent: *mut c_void,
        options: *const c_void,
    ) -> i32;
    #[cfg(target_os = "macos")]
    fn uisurface_macos_get_stats(surface: *const c_void, stats: *mut Presentation) -> bool;
    fn uisurface_resize(surface: *mut c_void, width: f64, height: f64, scale: f64) -> i32;
    fn uisurface_get_metrics(surface: *const c_void) -> Metrics;
    fn uisurface_project(surface: *const c_void, rect: Rect, out: *mut Pixels) -> i32;
    fn uisurface_update(
        surface: *mut c_void,
        generation: u64,
        rect: *const Rect,
        rgba: *const u8,
        stride: usize,
        length: usize,
    ) -> i32;
    fn uisurface_get_image(surface: *const c_void, out: *mut Image) -> bool;
    fn uisurface_take_damage(surface: *mut c_void, out: *mut Pixels) -> bool;
    fn dr_create(fonts: *const c_void) -> *mut c_void;
    fn dr_destroy(draw: *mut c_void);
    fn dr_begin(
        draw: *mut c_void,
        pixels: *mut u8,
        width: i32,
        height: i32,
        stride: usize,
        left: f32,
        top: f32,
        scale: f32,
    ) -> bool;
    fn dr_end(draw: *mut c_void);

}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameError {
    WrongThread,
    Unavailable,
    ContextLost,
    Closed,
    InvalidSize,
    InvalidText,
    InvalidScene,
    GpuRequired,
    Allocation,
    Stale,
    Busy,
    Drawing,
    Cancelled,
}

fn status(code: i32) -> Result<(), FrameError> {
    match code {
        0 => Ok(()),
        1 | 2 => Err(FrameError::InvalidSize),
        3 => Err(FrameError::Allocation),
        4 => Err(FrameError::Stale),
        5 => Err(FrameError::Busy),
        _ => Err(FrameError::Drawing),
    }
}

/// 窓の再利用と、同じ窓で起こる描画先の作り直しを別々に検査する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Generation {
    pub window_id: u64,
    pub window_generation: u64,
    pub surface_generation: u64,
}

pub struct CpuSurface {
    surface: NonNull<c_void>,
    draw: NonNull<c_void>,
    window_id: u64,
    window_generation: u64,
    scratch: Vec<u8>,
    batch: Batch,
    // C の描画資源を作成スレッドの外に渡さない。
    _ui: PhantomData<Rc<()>>,
}

#[repr(C)]
#[derive(Default, Clone, Copy, Debug)]
pub struct Presentation {
    pub count: u64,
    pub pixels: Pixels,
}

impl Drop for CpuSurface {
    fn drop(&mut self) {
        // SAFETY: いずれも new で取得した単独所有の資源。貸出中には drop できない。
        unsafe {
            dr_destroy(self.draw.as_ptr());
            uisurface_destroy(self.surface.as_ptr());
        }
    }
}

struct Drawing {
    handle: NonNull<c_void>,
}

impl Drop for Drawing {
    fn drop(&mut self) {
        // SAFETY: dr_begin 成功時に一度だけ生成し、転送前に画素の借用を終える。
        unsafe { dr_end(self.handle.as_ptr()) }
    }
}

impl CpuSurface {
    /// # Safety
    /// 呼び出し側は同じ UI スレッドで、描画先の破棄まで wl_shm と wl_surface を維持する。
    #[cfg(target_os = "linux")]
    pub(super) unsafe fn attach_wayland(
        &mut self,
        shm: *mut c_void,
        window: *mut c_void,
    ) -> Result<(), FrameError> {
        status(unsafe { uisurface_wayland_attach(self.surface.as_ptr(), shm, window) })
    }

    /// Busy の場合はホスト側でイベントを処理してから再試行する。
    #[cfg(target_os = "linux")]
    pub(super) fn present_wayland(&mut self) -> Result<(), FrameError> {
        // SAFETY: 描画先は UI スレッドに固定され、ホストに借用期間を要求している。
        status(unsafe { uisurface_wayland_present(self.surface.as_ptr()) })
    }

    /// # Safety
    /// libwindowhost が所有する HWND を、この描画先が破棄されるまで維持する。
    #[cfg(windows)]
    pub(super) unsafe fn attach(&mut self, parent: *mut c_void) -> Result<(), FrameError> {
        status(unsafe { uisurface_win32_attach(self.surface.as_ptr(), parent, ptr::null()) })
    }

    /// # Safety
    /// libwindowhost が所有する親の NSView を、この描画先が破棄されるまで維持する。
    #[cfg(target_os = "macos")]
    pub(super) unsafe fn attach(&mut self, parent: *mut c_void) -> Result<(), FrameError> {
        status(unsafe { uisurface_macos_attach(self.surface.as_ptr(), parent, ptr::null()) })
    }

    #[cfg(target_os = "macos")]
    pub(super) fn presentation(&self) -> Option<Presentation> {
        let mut stats = Presentation::default();
        // SAFETY: 描画先の生存中に同じスレッドで照会する。
        unsafe { uisurface_macos_get_stats(self.surface.as_ptr(), &mut stats) }.then_some(stats)
    }

    pub fn resources(&mut self) -> &mut Resources {
        &mut self.batch.resources
    }
    pub fn stats(&self) -> FrameStats {
        self.batch.stats
    }

    pub fn new(window_id: u64, window_generation: u64) -> Result<Self, FrameError> {
        // SAFETY: 文字配置を使わない描画先ではフォントは不要。
        unsafe {
            let surface = NonNull::new(uisurface_create()).ok_or(FrameError::Allocation)?;
            let Some(draw) = NonNull::new(dr_create(ptr::null())) else {
                uisurface_destroy(surface.as_ptr());
                return Err(FrameError::Allocation);
            };
            Ok(Self {
                surface,
                draw,
                window_id,
                window_generation,
                scratch: Vec::new(),
                batch: Batch::default(),
                _ui: PhantomData,
            })
        }
    }

    pub fn generation(&self) -> Generation {
        // SAFETY: self が生存中の描画先を所有する。
        let metrics = unsafe { uisurface_get_metrics(self.surface.as_ptr()) };
        Generation {
            window_id: self.window_id,
            window_generation: self.window_generation,
            surface_generation: metrics.generation,
        }
    }

    pub fn resize(
        &mut self,
        width: f64,
        height: f64,
        scale: f64,
    ) -> Result<Generation, FrameError> {
        if !(scale as f32).is_finite()
            || (scale as f32) <= 0.0
            || width * scale > i32::MAX as f64
            || height * scale > i32::MAX as f64
        {
            return Err(FrameError::InvalidSize);
        }
        // SAFETY: 排他借用により古い画素への参照は残らない。
        status(unsafe { uisurface_resize(self.surface.as_ptr(), width, height, scale) })?;
        Ok(self.generation())
    }

    /// 無効化範囲が空の場合は本体を呼ばずに None を返す。
    /// 本体は指定範囲全体を描き直す。途中のエラーやパニックでは提示しない。
    pub fn with_frame<T>(
        &mut self,
        expected: Generation,
        damage: Rect,
        paint: impl FnOnce(&mut Canvas<'_>) -> Result<T, FrameError>,
    ) -> Result<Option<T>, FrameError> {
        if self.generation() != expected {
            return Err(FrameError::Stale);
        }
        let surface = self.surface.as_ptr();
        let mut area = Pixels::default();
        // SAFETY: 有効な描画先から論理矩形を切り取り、出力先は初期化済み。
        status(unsafe { uisurface_project(surface, damage, &mut area) })?;
        if area.width == 0 || area.height == 0 {
            return Ok(None);
        }
        let stride = (area.width as usize)
            .checked_mul(4)
            .ok_or(FrameError::InvalidSize)?;
        let size = stride
            .checked_mul(area.height as usize)
            .ok_or(FrameError::InvalidSize)?;
        let before = self.scratch.capacity();
        // 既に初期化した領域は保持し、今回使う部分だけ透明に戻す。
        // 部分更新の直後に領域が広がっても以前の画素は持ち越さない。
        let reused = size.min(self.scratch.len());
        if reused < size {
            self.scratch
                .try_reserve(size - reused)
                .map_err(|_| FrameError::Allocation)?;
            self.scratch.resize(size, 0);
        }
        self.scratch[..reused].fill(0);
        // SAFETY: バッファは dr_end まで排他借用され、行幅と行数を満たす。
        unsafe {
            let scale = uisurface_get_metrics(surface).scale;
            if !dr_begin(
                self.draw.as_ptr(),
                self.scratch.as_mut_ptr(),
                area.width as i32,
                area.height as i32,
                stride,
                area.x as f32,
                area.y as f32,
                scale as f32,
            ) {
                return Err(FrameError::Drawing);
            }
        }
        let value = {
            let _guard = Drawing { handle: self.draw };
            self.batch.paint(self.draw, paint)?
        };
        self.batch.stats.pixel_growth_bytes = self.scratch.capacity() - before;
        // SAFETY: guard が借用を終了した。C 側は世代を再検査して矩形をコピーする。
        status(unsafe {
            uisurface_update(
                surface,
                expected.surface_generation,
                &damage,
                self.scratch.as_ptr(),
                stride,
                size,
            )
        })?;
        Ok(Some(value))
    }

    pub fn take_damage(&mut self) -> Option<Pixels> {
        let mut out = Pixels::default();
        // SAFETY: 無効化の記録を排他的に取得する。
        unsafe { uisurface_take_damage(self.surface.as_ptr(), &mut out) }.then_some(out)
    }

    pub fn pixels(&self) -> Option<(&[u8], usize)> {
        let mut image = Image {
            rgba: ptr::null(),
            stride: 0,
            size: 0,
        };
        // SAFETY: 次の更新、寸法変更、破棄には &mut self が必要。
        unsafe {
            if !uisurface_get_image(self.surface.as_ptr(), &mut image)
                || image.rgba.is_null()
                || image.size > isize::MAX as usize
            {
                return None;
            }
            Some((
                std::slice::from_raw_parts(image.rgba, image.size),
                image.stride,
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const FULL: Rect = Rect {
        x: 0.,
        y: 0.,
        width: 8.,
        height: 8.,
    };

    #[test]
    fn cached_assets_and_batched_commands() {
        let mut t = CpuSurface::new(1, 1).unwrap();
        let area = Rect {
            x: 0.,
            y: 0.,
            width: 160.,
            height: 80.,
        };
        let generation = t.resize(area.width, area.height, 2.).unwrap();
        let r = t.resources();
        let icon = r.image(1, 2, &[255, 0, 0, 128, 0, 255, 0, 255]).unwrap();
        let font = r.font(None, 15.).unwrap();
        let label = r.text(font, "得点 42").unwrap();
        let caret = r.caret_x(label, 3).unwrap();
        assert_eq!(r.hit_test(label, caret).unwrap(), 3);
        assert!(r.width(label).unwrap() > caret);
        assert_eq!(r.caret_x(label, 1), Err(FrameError::InvalidText));
        for frame in 0..3 {
            t.with_frame(generation, area, |c| {
                c.fill(0., 0., 160., 80., 0xff0000ff);
                c.save();
                c.translate(8., 8.);
                c.scale(2., 2.);
                c.clip(0., 0., 1., 2.);
                c.image(icon, 0., 0.)?;
                c.restore();
                c.stroke((2., 20.), (30., 20.), 2., 0xff00ff00);
                c.text(label, 8., 56., 0xffffffff)
            })
            .unwrap();
            let stats = t.stats();
            println!("CPU {frame} {stats:?}");
            assert_eq!(stats.commands, 9);
            assert_eq!(stats.submit_calls, 1);
            if frame > 0 {
                assert_eq!(stats.command_growth_bytes + stats.pixel_growth_bytes, 0);
            }
            let (rgba, stride) = t.pixels().unwrap();
            let at = |x: usize, y: usize| &rgba[stride * y + 4 * x..stride * y + 4 * x + 4];
            assert_eq!(at(17, 17), [128, 0, 127, 255]);
            assert_eq!(at(17, 21), [0, 255, 0, 255]);
            assert_eq!(at(21, 17), [0, 0, 255, 255]);
            assert_eq!(at(20, 40), [0, 255, 0, 255]);
        }
        let invalid = t.with_frame(generation, area, |c| {
            c.restore();
            Ok(())
        });
        assert_eq!(invalid, Err(FrameError::Drawing));
    }

    #[test]
    fn reused_pixels_are_transparent_after_smaller_damage() {
        let mut target = CpuSurface::new(1, 1).unwrap();
        let id = target.resize(8., 8., 1.).unwrap();
        target
            .with_frame(id, FULL, |canvas| {
                canvas.fill(0., 0., 8., 8., 0xffff0000);
                Ok(())
            })
            .unwrap();
        let part = Rect {
            x: 1.,
            y: 1.,
            width: 2.,
            height: 2.,
        };
        target.with_frame(id, part, |_| Ok(())).unwrap();
        let (pixels, stride) = target.pixels().unwrap();
        assert_eq!(&pixels[..4], &[255, 0, 0, 255]);
        assert_eq!(&pixels[stride + 4..stride + 12], &[0; 8]);
        target.with_frame(id, FULL, |_| Ok(())).unwrap();
        assert_eq!(target.stats().pixel_growth_bytes, 0);
        let (pixels, stride) = target.pixels().unwrap();
        for row in pixels.chunks_exact(stride) {
            assert_eq!(&row[..32], &[0; 32]);
        }
    }

    #[test]
    fn partial_frame_and_stale_generation() {
        let mut target = CpuSurface::new(7, 2).unwrap();
        let id = target.resize(8., 8., 2.).unwrap();
        target
            .with_frame(id, FULL, |canvas| {
                canvas.fill(0., 0., 8., 8., 0xff0000ff);
                Ok(())
            })
            .unwrap();
        target.take_damage();
        let part = Rect {
            x: 1.,
            y: 2.,
            width: 3.,
            height: 2.,
        };
        target
            .with_frame(id, part, |canvas| {
                canvas.fill(1., 2., 3., 2., 0xffff0000);
                Ok(())
            })
            .unwrap();
        assert_eq!(
            target.take_damage(),
            Some(Pixels {
                x: 2,
                y: 4,
                width: 6,
                height: 4
            })
        );
        assert_eq!(target.take_damage(), None);
        let (rgba, stride) = target.pixels().unwrap();
        assert_eq!(&rgba[..4], &[0, 0, 255, 255]);
        let first = stride * 4 + 8;
        assert_eq!(&rgba[first..first + 4], &[255, 0, 0, 255]);
        for stale in [
            Generation { window_id: 8, ..id },
            Generation {
                window_generation: 1,
                ..id
            },
        ] {
            assert_eq!(
                target.with_frame::<()>(stale, FULL, |_| unreachable!()),
                Err(FrameError::Stale)
            );
        }
        let zero = target.resize(0., 0., 1.).unwrap();
        assert_eq!(
            target.with_frame::<()>(zero, FULL, |_| unreachable!()),
            Ok(None)
        );
        target.resize(8., 8., 2.).unwrap();
        assert_eq!(
            target.with_frame::<()>(id, FULL, |_| unreachable!()),
            Err(FrameError::Stale)
        );
    }

    #[test]
    fn abort_and_unwind_do_not_publish() {
        let mut target = CpuSurface::new(1, 1).unwrap();
        let id = target.resize(8., 8., 1.).unwrap();
        let _ = target.take_damage();
        let result = target.with_frame::<()>(id, FULL, |canvas| {
            canvas.fill(0., 0., 8., 8., 0xffffffff);
            Err(FrameError::Cancelled)
        });
        assert_eq!(result, Err(FrameError::Cancelled));
        let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = target.with_frame::<()>(id, FULL, |_| panic!("描画中止の試験"));
        }));
        assert!(panic.is_err());
        assert!(target.pixels().is_none());
        assert_eq!(target.take_damage(), None);
        assert_eq!(
            target.with_frame(id, FULL, |c| {
                c.fill(0., 0., 8., 8., 0x80ff0000);
                Ok(42)
            }),
            Ok(Some(42))
        );
        assert_eq!(&target.pixels().unwrap().0[..4], &[128, 0, 0, 128]);
    }
}
