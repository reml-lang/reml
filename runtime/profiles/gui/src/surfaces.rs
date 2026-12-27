//! AppKit、Win32、Wayland の窓、描画先、共有 GPU を UI スレッドで管理する。
use super::*;
use crate::profile_gui::{
    frame::*,
    renderer::{gpu_unavailable, select},
    Renderer, Selection, Usage,
};
use std::collections::BTreeMap;
#[cfg(reml_gui_gpu)]
use std::path::{Path, PathBuf};

fn error(cause: FrameError) -> GuiError {
    let (kind, code) = match cause {
        FrameError::WrongThread => return wrong_thread(),
        FrameError::Closed => return closed_window(),
        FrameError::Stale => (GuiErrorKind::Closed, "profile.gui.stale_frame"),
        FrameError::Busy => (GuiErrorKind::ProviderFailure, "profile.gui.busy"),
        FrameError::ContextLost => (GuiErrorKind::ProviderFailure, "profile.gui.context_lost"),
        FrameError::InvalidSize | FrameError::InvalidText => {
            (GuiErrorKind::InvalidOptions, "profile.gui.invalid_options")
        }
        FrameError::InvalidScene => return crate::profile_gui::space::Invalid.into(),
        FrameError::GpuRequired => {
            return GuiError::new(
                GuiErrorKind::Unavailable,
                "profile.gui.gpu_required",
                "立体の描画には GPU が必要です。",
            )
        }
        FrameError::Allocation => (GuiErrorKind::LimitExceeded, "profile.gui.allocation"),
        FrameError::Cancelled => (GuiErrorKind::ProviderFailure, "profile.gui.cancelled"),
        _ => (GuiErrorKind::ProviderFailure, "profile.gui.drawing"),
    };
    let mut error = GuiError::new(kind, code, "描画処理を完了できませんでした。");
    error.context.insert("cause".into(), format!("{cause:?}"));
    error
}
enum Backing {
    Cpu(Box<CpuSurface>),
    #[cfg(reml_gui_gpu)]
    Gpu,
}

#[derive(Default)]
pub(in crate::profile_gui) struct Surfaces {
    windows: BTreeMap<WindowKey, (Selection, Backing)>,
    #[cfg(reml_gui_gpu)]
    gpu: Option<GpuDevice>,
    #[cfg(reml_gui_gpu)]
    egl: Option<PathBuf>,
}

impl Surfaces {
    #[cfg(reml_gui_gpu)]
    pub(in crate::profile_gui) fn install(&mut self, path: &Path) -> Result<(), GuiError> {
        if self.gpu.is_some() || self.egl.is_some() {
            return Err(error(FrameError::Busy));
        }
        self.egl = Some(path.to_owned());
        Ok(())
    }
    #[cfg(reml_gui_gpu)]
    pub(in crate::profile_gui) fn recover(&mut self) -> Result<(), GuiError> {
        self.gpu
            .as_mut()
            .ok_or_else(gpu_unavailable)?
            .recover()
            .map_err(error)
    }
    pub(in crate::profile_gui) fn remove(&mut self, key: WindowKey) {
        if let Some((_, backing)) = self.windows.remove(&key) {
            match backing {
                Backing::Cpu(surface) => drop(surface),
                #[cfg(reml_gui_gpu)]
                Backing::Gpu => {
                    if let Some(gpu) = self.gpu.as_mut() {
                        if let Ok(generation) = gpu.generation(key.id) {
                            if gpu.detach(generation).is_err() {
                                // ドレイン失敗時も親ビューより先に借用を終える。
                                gpu.context_lost();
                                let _ = gpu.detach(generation);
                            }
                        }
                    }
                }
            }
        }
    }
    pub(in crate::profile_gui) fn presentation(
        &self,
        key: WindowKey,
    ) -> Result<Option<Presentation>, GuiError> {
        match &self.windows.get(&key).ok_or_else(closed_window)?.1 {
            #[cfg(target_os = "macos")]
            Backing::Cpu(surface) => Ok(surface.presentation()),
            #[cfg(any(windows, target_os = "linux"))]
            Backing::Cpu(_) => Ok(None),
            #[cfg(reml_gui_gpu)]
            Backing::Gpu => Ok(None),
        }
    }

    fn start(
        &mut self,
        key: WindowKey,
        renderer: Renderer,
        parent: Raw,
        _size: &Metrics,
    ) -> Result<Backing, GuiError> {
        match renderer {
            Renderer::Cpu => {
                let mut surface = CpuSurface::new(key.id, key.generation).map_err(error)?;
                // SAFETY: remove は親の閉鎖前に呼ばれる。画素への借用は外へ渡さない。
                #[cfg(any(windows, target_os = "macos"))]
                unsafe { surface.attach(parent) }.map_err(error)?;
                #[cfg(target_os = "linux")]
                unsafe { surface.attach_wayland(wh_wayland_shm(), parent) }.map_err(error)?;
                Ok(Backing::Cpu(Box::new(surface)))
            }
            #[cfg(reml_gui_gpu)]
            Renderer::Gpu => {
                if self.gpu.is_none() {
                    let path = self.egl.as_deref().ok_or_else(gpu_unavailable)?;
                    // SAFETY: ホストが install_egl で指定したライブラリを使用する。
                    self.gpu = Some(unsafe { GpuDevice::open(path) }.map_err(|e| match e {
                        FrameError::Unavailable => gpu_unavailable(),
                        other => error(other),
                    })?);
                }
                let gpu = self.gpu.as_mut().unwrap();
                // SAFETY: CPU と同じく、親より先に描画先を外す。
                unsafe {
                    gpu.attach(
                        key.id,
                        key.generation,
                        parent,
                        _size.pixel_width,
                        _size.pixel_height,
                        _size.scale,
                    )
                }
                .map_err(error)?;
                Ok(Backing::Gpu)
            }
            #[cfg(not(reml_gui_gpu))]
            Renderer::Gpu => Err(gpu_unavailable()),
            Renderer::Auto => unreachable!(),
        }
    }
}

extern "C" {
    fn wh_window_get_metrics(window: Raw, out: *mut Metrics) -> i32;
    #[cfg(target_os = "linux")]
    fn wh_wayland_shm() -> Raw;
    #[cfg(target_os = "linux")]
    fn wh_wayland_surface(window: Raw) -> Raw;
    #[cfg(target_os = "linux")]
    fn wh_wayland_configured(window: Raw) -> bool;
    #[cfg(target_os = "macos")]
    fn wh_macos_content_view(window: Raw) -> Raw;
}
impl Window {
    pub(super) fn metrics(&self) -> Result<Metrics, GuiError> {
        let mut metrics = std::mem::MaybeUninit::uninit();
        // SAFETY: ホストの成功時だけ出力全体が初期化される。
        unsafe {
            check(wh_window_get_metrics(self.raw, metrics.as_mut_ptr()))?;
            Ok(metrics.assume_init())
        }
    }
}

type ControlLayout = (
    Rc<RefCell<crate::profile_gui::ui::Ui<u64>>>,
    crate::profile_gui::ui::Size,
);

#[cfg(target_os = "linux")]
fn present_cpu(surface: &mut CpuSurface, sink: &Sink) -> Result<(), GuiError> {
    // 共有バッファが両方とも使用中なら、libuisurface が変更矩形を保持する。
    // 新しい描画が重なっても、借用を返した後の画素だけを次の解放時に送る。
    sink.pending_present.set(None);
    match surface.present_wayland() {
        Err(FrameError::Busy) => {
            sink.pending_present.set(Some(sink.epoch.get()));
            Ok(())
        }
        result => result.map_err(error),
    }
}

impl Application {
    #[cfg(target_os = "linux")]
    pub(in crate::profile_gui) fn flush_presentations(&mut self) -> Result<(), GuiError> {
        for window in self.windows.values() {
            let sink = &window.sink;
            let Some(epoch) = sink.pending_present.take() else {
                continue;
            };
            if epoch != sink.epoch.get() {
                continue;
            }
            if let Some((_, Backing::Cpu(surface))) = self.surfaces.windows.get_mut(&sink.key) {
                present_cpu(surface, sink)?;
            }
        }
        Ok(())
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::profile_gui) fn pending_presentation(&self, key: WindowKey) -> bool {
        self.windows[&key.id].sink.pending_present.get().is_some()
    }

    pub(in crate::profile_gui) fn controls(
        &mut self,
        key: WindowKey,
        create: bool,
    ) -> Result<Option<ControlLayout>, GuiError> {
        let window = self.find(key)?;
        if create && window.controls.is_none() {
            // Wayland と Win32 では Tab と Enter を編集コマンドへ変換する前に部品に渡す。
            #[cfg(any(windows, target_os = "linux"))]
            check(unsafe { wh_input_set_key_priority(window.input, true) })?;
            window.controls = Some(Rc::new(RefCell::new(
                crate::profile_gui::ui::Ui::new().map_err(|_| error(FrameError::Allocation))?,
            )));
        }
        let Some(ui) = window.controls.clone() else {
            return Ok(None);
        };
        let metrics = window.metrics()?;
        Ok(Some((
            ui,
            crate::profile_gui::ui::Size {
                width: metrics.width as f32,
                height: metrics.height as f32,
            },
        )))
    }
    #[cfg(any(windows, target_os = "linux"))]
    pub(in crate::profile_gui) fn control_priority(
        &mut self,
        key: WindowKey,
        first: bool,
    ) -> Result<(), GuiError> {
        let window = self.find(key)?;
        // SAFETY: この窓が所有する有効な入力ビューの配送順だけを変更する。
        check(unsafe { wh_input_set_key_priority(window.input, first) })
    }
    pub(in crate::profile_gui) fn cancel_controls(&mut self) {
        for window in self.windows.values() {
            if let Some(ui) = &window.controls {
                ui.borrow_mut()
                    .input(crate::profile_gui::ui::Action::Cancel);
            }
        }
    }
    pub(in crate::profile_gui) fn configure(
        &mut self,
        key: WindowKey,
        usage: Usage,
        preference: Option<Renderer>,
    ) -> Result<Selection, GuiError> {
        let window = self.find(key)?;
        let size = window.metrics()?;
        // SAFETY: 生存中の窓を確認済み。描画先を窓より先に解放する。
        #[cfg(target_os = "macos")]
        let parent = unsafe { wh_macos_content_view(window.raw) };
        #[cfg(windows)]
        let parent = unsafe { wh_win32_window(window.raw) };
        #[cfg(target_os = "linux")]
        let parent = unsafe {
            if !wh_wayland_configured(window.raw) {
                return Err(error(FrameError::Unavailable));
            }
            wh_wayland_surface(window.raw)
        };
        if parent.is_null() {
            return Err(closed_window());
        }
        if self.surfaces.windows.contains_key(&key) {
            return Err(error(FrameError::Busy));
        }
        let mut backing = None;
        let selected = select(usage, preference, |renderer| {
            backing = Some(self.surfaces.start(key, renderer, parent, &size)?);
            Ok(())
        })?;
        self.surfaces
            .windows
            .insert(key, (selected, backing.unwrap()));
        Ok(selected)
    }

    pub(super) fn ensure_surface(&mut self, key: WindowKey, usage: Usage) -> Result<(), GuiError> {
        if !self.surfaces.windows.contains_key(&key) {
            self.configure(key, usage, None)?;
        }
        Ok(())
    }

    pub(in crate::profile_gui) fn paint<T>(
        &mut self,
        key: WindowKey,
        damage: Option<Rect>,
        paint: impl FnOnce(&mut Canvas<'_>) -> Result<T, FrameError>,
    ) -> Result<Option<T>, GuiError> {
        self.ensure_surface(key, Usage::Gui)?;
        let window = self.find(key)?;
        let size = window.metrics()?;
        let sink = window.sink.clone();
        if sink.minimized.get() || size.pixel_width == 0 || size.pixel_height == 0 {
            return Ok(None);
        }
        #[cfg(target_os = "linux")]
        if let Some(clock) = &window.clock {
            // SAFETY: find で生存を確認し、通知を窓より先に破棄する。
            unsafe { clock.schedule(window.raw)? };
        }
        let epoch = sink.epoch.get();
        let checked = |canvas: &mut Canvas<'_>| {
            let value = paint(canvas)?;
            if sink.closed.load(Ordering::Acquire)
                || sink
                    .app
                    .upgrade()
                    .is_none_or(|app| app.closed.load(Ordering::Acquire))
            {
                return Err(FrameError::Closed);
            }
            if epoch != sink.epoch.get() {
                return Err(FrameError::Stale);
            }
            Ok(value)
        };
        let surfaces = &mut self.surfaces;
        match &mut surfaces.windows.get_mut(&key).unwrap().1 {
            Backing::Cpu(surface) => {
                // AppKit はビューの通知で寸法を同期する。Wayland の共有メモリは
                // 初回の configure と出力の倍率変更を描画の前に取り込む。
                #[cfg(target_os = "linux")]
                surface
                    .resize(size.width, size.height, size.scale)
                    .map_err(error)?;
                let area = damage.unwrap_or(Rect {
                    x: 0.,
                    y: 0.,
                    width: size.width,
                    height: size.height,
                });
                let result = surface
                    .with_frame(surface.generation(), area, checked)
                    .map_err(error)?;
                if result.is_some() {
                    #[cfg(target_os = "macos")]
                    self.windows[&key.id].native.displayIfNeeded();
                    #[cfg(target_os = "linux")]
                    present_cpu(surface, &sink)?;
                }
                Ok(result)
            }
            #[cfg(reml_gui_gpu)]
            Backing::Gpu => {
                let gpu = surfaces.gpu.as_mut().unwrap();
                let old = gpu.generation(key.id).map_err(error)?;
                let generation = gpu
                    .resize(old, size.pixel_width, size.pixel_height, size.scale)
                    .map_err(error)?;
                gpu.with_frame(generation, checked).map_err(error)
            }
        }
    }
    pub(in crate::profile_gui) fn prepare<T>(
        &mut self,
        key: WindowKey,
        prepare: impl FnOnce(&mut Resources) -> Result<T, FrameError>,
    ) -> Result<T, GuiError> {
        self.ensure_surface(key, Usage::Gui)?;
        self.find(key)?;
        let surfaces = &mut self.surfaces;
        let resources = match &mut surfaces.windows.get_mut(&key).unwrap().1 {
            Backing::Cpu(surface) => surface.resources(),
            #[cfg(reml_gui_gpu)]
            Backing::Gpu => {
                let gpu = surfaces.gpu.as_mut().unwrap();
                let generation = gpu.generation(key.id).map_err(error)?;
                gpu.resources(generation).map_err(error)?
            }
        };
        prepare(resources).map_err(error)
    }
}
