//! text-input-v3 の1座席と各窓の入力欄。イベントはホストのループで処理する。
use super::{
    edit::Field,
    frame::Rect,
    ime_client::{Client, Data},
};
use std::{ffi::c_void, ptr::null_mut, rc::Rc};

type Raw = *mut c_void;
#[repr(C)]
struct Config {
    size: u32,
    backend: u32,
}
extern "C" {
    fn ime_runtime_create(config: *const Config, out: *mut Raw) -> i32;
    fn ime_runtime_destroy(runtime: Raw) -> i32;
    fn ime_wayland_attach(
        runtime: Raw,
        registry: Raw,
        name: u32,
        version: u32,
        seat: Raw,
        surface: Raw,
        out: *mut Raw,
    ) -> i32;
    fn ime_surface_destroy(surface: Raw) -> i32;
    fn ime_context_create(surface: Raw, client: *const Client, out: *mut Raw) -> i32;
    fn ime_context_destroy(context: Raw) -> i32;
    fn ime_context_focus(context: Raw) -> i32;
    fn ime_context_blur(context: Raw) -> i32;
    fn ime_context_commit(context: Raw) -> i32;
    fn ime_context_reset(context: Raw) -> i32;
    fn ime_context_notify_layout_changed(context: Raw) -> i32;
    fn ime_context_notify_text_changed(context: Raw) -> i32;
}

fn check(code: i32) -> Result<(), i32> {
    if code == 0 {
        Ok(())
    } else {
        Err(code)
    }
}

pub(super) struct Seat {
    runtime: Raw,
    registry: Raw,
    name: u32,
    version: u32,
    seat: Raw,
}

impl Seat {
    /// # Safety
    /// ホストは同一 UI スレッドで registry と seat を借用終了まで保持し、
    /// この座席につき1つだけ作成する。name と version は同じ registry での通知値。
    pub unsafe fn new(registry: Raw, name: u32, version: u32, seat: Raw) -> Result<Rc<Self>, i32> {
        if version == 0 {
            return Err(3);
        } // IME_UNSUPPORTED
        if seat.is_null() || registry.is_null() {
            return Err(1);
        }
        let mut runtime = null_mut();
        let config = Config {
            size: std::mem::size_of::<Config>() as u32,
            backend: 4,
        };
        check(unsafe { ime_runtime_create(&config, &mut runtime) })?;
        Ok(Rc::new(Self {
            runtime,
            registry,
            name,
            version,
            seat,
        }))
    }

    /// # Safety
    /// 同一座席への重複接続を避け、窓と座席を解放する前に Binding を破棄する。
    /// 通知中に接続を変更したり窓を破棄したりしてはならない。
    pub unsafe fn bind(
        self: &Rc<Self>,
        window: Raw,
        field: &Field,
        bounds: Rect,
        size: f64,
        notify: impl Fn(bool) + 'static,
    ) -> Result<Binding, i32> {
        let data = Data::new(field, bounds, size, notify).map_err(|e| e as i32)?;
        let mut binding = Binding {
            _seat: self.clone(),
            surface: null_mut(),
            context: null_mut(),
            data: Rc::new(data),
        };
        let client = Client::new(&binding.data);
        // SAFETY: エラー時も Binding が生成済みの資源を逆順に解放する。
        unsafe {
            check(ime_wayland_attach(
                self.runtime,
                self.registry,
                self.name,
                self.version,
                self.seat,
                window,
                &mut binding.surface,
            ))?;
            check(ime_context_create(
                binding.surface,
                &client,
                &mut binding.context,
            ))?;
            field.1.set(true);
        }
        Ok(binding)
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        // SAFETY: 接続が残っている間は Rc が座席の寿命を保持する。
        unsafe {
            ime_runtime_destroy(self.runtime);
        }
    }
}

pub(super) struct Binding {
    _seat: Rc<Seat>,
    surface: Raw,
    context: Raw,
    data: Rc<Data>,
}

impl Binding {
    pub fn field(&self) -> &Field {
        &self.data.field
    }
    pub fn focus(&self, active: bool) -> Result<(), i32> {
        // SAFETY: 同じ UI スレッドで生存中の入力欄に対してのみ呼ぶ。
        check(unsafe {
            if active {
                ime_context_focus(self.context)
            } else {
                ime_context_blur(self.context)
            }
        })
    }
    pub fn commit(&self) -> Result<(), i32> {
        check(unsafe { ime_context_commit(self.context) })
    }
    pub fn cancel(&self) -> Result<(), i32> {
        check(unsafe { ime_context_reset(self.context) })
    }
    pub fn undo(&self) -> Result<bool, i32> {
        let changed = self.field().0.borrow_mut().undo().map_err(|e| e as i32)?;
        if changed {
            self.data.changed(true);
            self.text_changed()?;
        }
        Ok(changed)
    }
    pub fn layout(&self, bounds: Rect, size: f64) -> Result<(), i32> {
        self.data.layout(bounds, size).map_err(|e| e as i32)?;
        check(unsafe { ime_context_notify_layout_changed(self.context) })
    }
    pub fn text_changed(&self) -> Result<(), i32> {
        check(unsafe { ime_context_notify_text_changed(self.context) })
    }
}

impl Drop for Binding {
    fn drop(&mut self) {
        // SAFETY: 破棄中のコールバックからも data にアクセスできる。
        unsafe {
            if !self.context.is_null() {
                if ime_context_destroy(self.context) != 0 {
                    let _ = Rc::into_raw(self.data.clone());
                    return;
                }
                self.data.field.1.set(false);
            }
            if !self.surface.is_null() {
                ime_surface_destroy(self.surface);
            }
        }
    }
}
