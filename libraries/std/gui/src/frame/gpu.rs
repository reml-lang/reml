//! 1 アプリで Ganesh と EGL を共有し、複数の描画先を順に使う。
mod native;
use super::*;
use std::{cell::Cell, collections::BTreeMap, ffi::CString, path::Path};

type Raw = *mut c_void;
extern "C" {
    fn gp_attach(device: Raw, layer: Raw, out: *mut Raw) -> i32;
    fn gp_detach(surface: Raw) -> i32;
    fn gp_close(device: Raw) -> i32;
    fn dr_gpu_create(device: Raw) -> Raw;
    fn dr_gpu_begin(gpu: Raw, surface: Raw, draw: Raw, width: u32, height: u32, scale: f32) -> i32;
    fn dr_gpu_finish(gpu: Raw, present: bool) -> i32;
    fn dr_gpu_read(gpu: Raw, width: u32, height: u32, rgba: *mut u8) -> bool;
    fn dr_gpu_forget(gpu: Raw, ids: *const u64, count: u32);
    fn dr_gpu_drain(gpu: Raw, surface: Raw) -> i32;
    fn dr_gpu_abandon(gpu: Raw);
    fn dr_gpu_destroy(gpu: Raw, surface: Raw);
}

fn check(status: i32) -> Result<(), FrameError> {
    match status {
        0 => Ok(()),
        1 | 5 => Err(FrameError::InvalidSize),
        2 => Err(FrameError::Unavailable),
        4 => Err(FrameError::ContextLost),
        6 => Err(FrameError::Stale),
        7 => Err(FrameError::Busy),
        _ => Err(FrameError::Drawing),
    }
}

thread_local! { static ACTIVE: Cell<bool> = const { Cell::new(false) }; }
struct Lease(PhantomData<Rc<()>>);
impl Lease {
    fn acquire() -> Result<Self, FrameError> {
        if !native::on_ui_thread() {
            return Err(FrameError::WrongThread);
        }
        if ACTIVE.replace(true) {
            return Err(FrameError::Busy);
        }
        Ok(Self(PhantomData))
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        ACTIVE.set(false);
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Size {
    width: u32,
    height: u32,
    scale: f64,
}
impl Size {
    fn new(width: u32, height: u32, scale: f64) -> Result<Self, FrameError> {
        if width > i32::MAX as u32
            || height > i32::MAX as u32
            || !(scale as f32).is_finite()
            || scale as f32 <= 0.
        {
            return Err(FrameError::InvalidSize);
        }
        Ok(Self {
            width,
            height,
            scale,
        })
    }
    fn suspended(self) -> bool {
        self.width == 0 || self.height == 0
    }
}

struct Target {
    view: native::View,
    draw: NonNull<c_void>,
    size: Size,
    generation: Generation,
    batch: Batch,
}
impl Target {
    fn layer(&self) -> Raw {
        self.view.layer(self.size)
    }
}
impl Drop for Target {
    fn drop(&mut self) {
        // SAFETY: Driver の描画先を先に切り離している。
        unsafe {
            dr_destroy(self.draw.as_ptr());
        }
    }
}

struct Driver {
    device: Raw,
    gpu: Raw,
    surfaces: BTreeMap<u64, Raw>,
    pending: bool,
    lost: bool,
}
impl Driver {
    fn open(path: &CString) -> Result<Self, FrameError> {
        let mut device = ptr::null_mut();
        // SAFETY: open で確認した絶対パス。成功したハンドルだけを保存する。
        unsafe {
            native::open(path, &mut device)?;
            let gpu = dr_gpu_create(device);
            if gpu.is_null() {
                gp_close(device);
                return Err(FrameError::Allocation);
            }
            Ok(Self {
                device,
                gpu,
                surfaces: BTreeMap::new(),
                pending: false,
                lost: false,
            })
        }
    }
    fn result(&mut self, status: i32) -> Result<(), FrameError> {
        if status == 4 {
            self.abandon();
        }
        check(status)
    }
    fn abandon(&mut self) {
        if !self.lost {
            self.lost = true;
            // SAFETY: 喪失後は GPU 呼び出しを行わず破棄だけを許す。
            unsafe {
                dr_gpu_abandon(self.gpu);
            }
        }
    }
    fn attach(&mut self, id: u64, target: &Target) -> Result<(), FrameError> {
        let mut surface = ptr::null_mut();
        // SAFETY: 対応する Target は surface の解放まで保持する。
        self.result(unsafe { gp_attach(self.device, target.layer(), &mut surface) })?;
        self.surfaces.insert(id, surface);
        Ok(())
    }
    fn drain(&mut self, id: u64) -> Result<(), FrameError> {
        if self.pending {
            // SAFETY: 有効な描画先を使って共有コンテキストの全提出を待つ。
            self.result(unsafe { dr_gpu_drain(self.gpu, self.surfaces[&id]) })?;
            self.pending = false;
        }
        Ok(())
    }
}
impl Drop for Driver {
    fn drop(&mut self) {
        let last = self
            .surfaces
            .values()
            .next()
            .copied()
            .unwrap_or(ptr::null_mut());
        // SAFETY: 喪失時は abandon 済み。通常は EGL の破棄前に提出の完了を待つ。
        unsafe {
            dr_gpu_destroy(self.gpu, last);
            for surface in self.surfaces.values() {
                gp_detach(*surface);
            }
            gp_close(self.device);
        }
    }
}

struct Frame<'a>(Option<&'a mut Driver>);
impl Frame<'_> {
    fn finish(&mut self, present: bool) -> Result<(), FrameError> {
        if let Some(driver) = self.0.take() {
            // SAFETY: 取得ごとに一度。中止時にもキューに残る処理を考慮する。
            driver.pending = true;
            driver.result(unsafe { dr_gpu_finish(driver.gpu, present) })?;
        }
        Ok(())
    }
}
impl Drop for Frame<'_> {
    fn drop(&mut self) {
        let _ = self.finish(false);
    }
}

/// フィールド順に GPU、各ビュー、UI スレッドの占有を解放する。
pub struct GpuDevice {
    driver: Option<Driver>,
    targets: BTreeMap<u64, Target>,
    path: CString,
    _lease: Lease,
}

impl GpuDevice {
    /// # Safety
    /// Linux では libwindowhost の Wayland 接続をデバイス破棄まで維持する。
    /// 信頼する EGL 実装の絶対パスを指定し、復旧時も同じ実装が読める状態を保つ。
    pub unsafe fn open(egl: &Path) -> Result<Self, FrameError> {
        let lease = Lease::acquire()?;
        if !egl.is_absolute() {
            return Err(FrameError::Unavailable);
        }
        let path = CString::new(egl.as_os_str().as_encoded_bytes())
            .map_err(|_| FrameError::Unavailable)?;
        let driver = Some(Driver::open(&path)?);
        Ok(Self {
            driver,
            targets: BTreeMap::new(),
            path,
            _lease: lease,
        })
    }

    fn driver(driver: &mut Option<Driver>) -> Result<&mut Driver, FrameError> {
        driver
            .as_mut()
            .filter(|d| !d.lost)
            .ok_or(FrameError::ContextLost)
    }

    /// 寸法は物理画素、描画命令は論理座標。
    /// # Safety
    /// parent はホストの NSView または初回 configure 済みの wl_surface。detach またはデバイス破棄まで有効に保つ。
    pub unsafe fn attach(
        &mut self,
        window_id: u64,
        window_generation: u64,
        parent: Raw,
        width: u32,
        height: u32,
        scale: f64,
    ) -> Result<Generation, FrameError> {
        if self.targets.contains_key(&window_id) {
            return Err(FrameError::Busy);
        }
        let size = Size::new(width, height, scale)?;
        let generation = Generation {
            window_id,
            window_generation,
            surface_generation: resources::next_id()?,
        };
        if self.targets.is_empty() && self.driver.is_none() {
            self.driver = Some(Driver::open(&self.path)?);
        }
        let driver = Self::driver(&mut self.driver)?;
        let view = unsafe { native::View::new(parent, size)? };
        let Some(draw) = NonNull::new(unsafe { dr_create(ptr::null()) }) else {
            return Err(FrameError::Allocation);
        };
        let target = Target {
            view,
            draw,
            generation,
            size,
            batch: Batch::with_depth(),
        };
        driver.attach(window_id, &target)?;
        self.targets.insert(window_id, target);
        Ok(generation)
    }

    fn target(&mut self, key: Generation) -> Result<&mut Target, FrameError> {
        self.targets
            .get_mut(&key.window_id)
            .filter(|t| t.generation == key)
            .ok_or(FrameError::Stale)
    }
    pub fn generation(&self, id: u64) -> Result<Generation, FrameError> {
        self.targets
            .get(&id)
            .map(|t| t.generation)
            .ok_or(FrameError::Closed)
    }
    pub fn resize(
        &mut self,
        key: Generation,
        width: u32,
        height: u32,
        scale: f64,
    ) -> Result<Generation, FrameError> {
        let size = Size::new(width, height, scale)?;
        let target = self.target(key)?;
        if target.size != size {
            target.generation.surface_generation = resources::next_id()?;
            target.size = size;
            if !size.suspended() {
                target.layer();
            }
        }
        Ok(target.generation)
    }

    pub fn resources(&mut self, key: Generation) -> Result<&mut Resources, FrameError> {
        self.target(key)?;
        Self::driver(&mut self.driver)?.drain(key.window_id)?;
        Ok(&mut self.target(key)?.batch.resources)
    }
    pub fn stats(&self, key: Generation) -> Result<FrameStats, FrameError> {
        self.targets
            .get(&key.window_id)
            .filter(|t| t.generation == key)
            .map(|t| t.batch.stats)
            .ok_or(FrameError::Stale)
    }
    pub fn with_frame<T>(
        &mut self,
        key: Generation,
        paint: impl FnOnce(&mut Canvas<'_>) -> Result<T, FrameError>,
    ) -> Result<Option<T>, FrameError> {
        self.frame(key, paint, None)
    }

    /// 窓に出さずに描き、左上から行順の RGBA を返す。画面の試験に使う。
    pub fn capture<T>(
        &mut self,
        key: Generation,
        paint: impl FnOnce(&mut Canvas<'_>) -> Result<T, FrameError>,
    ) -> Result<Vec<u8>, FrameError> {
        let mut pixels = Vec::new();
        self.frame(key, paint, Some(&mut pixels))?;
        Ok(pixels)
    }

    fn frame<T>(
        &mut self,
        key: Generation,
        paint: impl FnOnce(&mut Canvas<'_>) -> Result<T, FrameError>,
        capture: Option<&mut Vec<u8>>,
    ) -> Result<Option<T>, FrameError> {
        let driver = Self::driver(&mut self.driver)?;
        let t = self
            .targets
            .get_mut(&key.window_id)
            .filter(|t| t.generation == key)
            .ok_or(FrameError::Stale)?;
        if t.size.suspended() {
            return Ok(None);
        }
        let Size {
            width,
            height,
            scale,
        } = t.size;
        // SAFETY: 同じ世代の描画先と資源を排他借用。取得失敗時は C 側で後始末する。
        driver.result(unsafe {
            dr_gpu_begin(
                driver.gpu,
                driver.surfaces[&key.window_id],
                t.draw.as_ptr(),
                width,
                height,
                scale as f32,
            )
        })?;
        let mut frame = Frame(Some(driver));
        let present = capture.is_none();
        let mut result = t.batch.paint(t.draw, paint);
        if let (Some(pixels), Ok(_)) = (capture, &result) {
            pixels.resize(width as usize * height as usize * 4, 0);
            let gpu = frame.0.as_ref().unwrap().gpu;
            // SAFETY: 描画の取得中に、寸法と同じ長さの領域へ同期して読む。
            if !unsafe { dr_gpu_read(gpu, width, height, pixels.as_mut_ptr()) } {
                result = Err(FrameError::Drawing);
            }
        }
        frame.finish(present && result.is_ok())?;
        result.map(Some)
    }

    pub fn context_lost(&mut self) {
        if let Some(driver) = self.driver.as_mut() {
            driver.abandon();
        }
    }

    /// 復旧中は全窓を停止する。途中で失敗してもビューと画像の原本から再試行できる。
    pub fn recover(&mut self) -> Result<(), FrameError> {
        self.driver = None;
        let mut driver = Driver::open(&self.path)?;
        for (id, target) in &mut self.targets {
            driver.attach(*id, target)?;
            target.batch.resources.restore()?;
            target.generation.surface_generation = resources::next_id()?;
        }
        self.driver = Some(driver);
        Ok(())
    }

    pub fn detach(&mut self, key: Generation) -> Result<(), FrameError> {
        let meshes = self.target(key)?.batch.meshes.ids();
        let mut result = Ok(());
        if let Some(driver) = self.driver.as_mut() {
            if driver.surfaces.len() == 1 {
                self.driver = None;
            } else {
                if !driver.lost {
                    driver.pending |= !meshes.is_empty();
                    driver.drain(key.window_id)?;
                    if !meshes.is_empty() {
                        // SAFETY: drain がこの窓のコンテキストを有効にした。
                        unsafe { dr_gpu_forget(driver.gpu, meshes.as_ptr(), meshes.len() as u32) };
                    }
                }
                let surface = driver.surfaces.remove(&key.window_id).unwrap();
                // SAFETY: 提出完了または喪失後に一度だけ切り離す。
                result = driver.result(unsafe { gp_detach(surface) });
            }
        }
        self.targets.remove(&key.window_id);
        result
    }
}
