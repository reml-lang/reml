//! ime/ime_types.h の同期クライアント。文字列と編集要求はコールバック内で所有値にする。
use super::edit::{Document, Edit, Error, Field, Preedit, Selection};
use super::frame::{FontId, FrameError, Rect, Resources, TextId};
use std::cell::{Cell, RefCell};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;

type Raw = *mut std::ffi::c_void;

pub(super) struct Data {
    pub field: Field,
    bounds: Cell<Rect>,
    resources: RefCell<Resources>,
    font: Cell<FontId>,
    size: Cell<f64>,
    notify: Box<dyn Fn(bool)>,
}
impl Data {
    pub fn new(
        field: &Field,
        bounds: Rect,
        size: f64,
        notify: impl Fn(bool) + 'static,
    ) -> Result<Self, Error> {
        Self::validate(bounds, size)?;
        if field.1.get() {
            return Err(Error::Busy);
        }
        let mut resources = Resources::default();
        let font = resources.font(None, size).map_err(|_| Error::NoLayout)?;
        Ok(Self {
            field: field.clone(),
            bounds: Cell::new(bounds),
            resources: RefCell::new(resources),
            font: Cell::new(font),
            size: Cell::new(size),
            notify: Box::new(notify),
        })
    }

    pub fn validate(bounds: Rect, size: f64) -> Result<(), Error> {
        if ![bounds.x, bounds.y, bounds.width, bounds.height, size]
            .iter()
            .all(|v| v.is_finite())
            || bounds.width < 0.
            || bounds.height <= 0.
            || size <= 0.
        {
            return Err(Error::NoLayout);
        }
        Ok(())
    }

    pub fn layout(&self, bounds: Rect, size: f64) -> Result<(), Error> {
        Self::validate(bounds, size)?;
        if self.size.get() != size {
            let mut resources = self.resources.try_borrow_mut().map_err(|_| Error::Busy)?;
            let font = resources.font(None, size).map_err(|_| Error::NoLayout)?;
            resources.remove_font(self.font.replace(font));
            self.size.set(size);
        }
        self.bounds.set(bounds);
        Ok(())
    }

    pub fn changed(&self, body_changed: bool) {
        (self.notify)(body_changed)
    }

    fn line<T>(
        &self,
        text: &str,
        f: impl FnOnce(&Resources, TextId) -> Result<T, FrameError>,
    ) -> Result<T, Error> {
        let mut resources = self.resources.try_borrow_mut().map_err(|_| Error::Busy)?;
        let id = resources
            .text(self.font.get(), text)
            .map_err(|_| Error::NoLayout)?;
        let result = f(&resources, id);
        resources.remove_text(id);
        result.map_err(|_| Error::NoLayout)
    }
}

#[derive(Clone, Copy)]
#[repr(C)]
pub(super) struct Span {
    pub a: u64,
    pub b: u64,
}
impl Span {
    fn range(self) -> std::ops::Range<usize> {
        self.a as usize..self.b as usize
    }
    fn selection(self) -> Selection {
        Selection {
            anchor: self.a as usize,
            cursor: self.b as usize,
        }
    }
}
#[repr(C)]
pub(super) struct Info {
    revision: u64,
    len: u64,
    selection: Span,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Text {
    bytes: *const u8,
    len: usize,
}
impl Text {
    unsafe fn copy(self) -> Result<String, Error> {
        if self.len == 0 {
            return Ok(String::new());
        }
        if self.bytes.is_null() || self.len > isize::MAX as usize {
            return Err(Error::InvalidText);
        }
        // SAFETY: imebridge がコールバック中だけ貸す読み取り可能な領域。
        std::str::from_utf8(unsafe { std::slice::from_raw_parts(self.bytes, self.len) })
            .map(str::to_owned)
            .map_err(|_| Error::InvalidText)
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Mark {
    text: Text,
    range: Span,
    selection: Span,
    visible: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Replace {
    range: Span,
    text: Text,
}
#[repr(C)]
union Payload {
    replace: Replace,
    select: Span,
    mark: Mark,
}
#[repr(C)]
struct Op {
    kind: u32,
    data: Payload,
}
#[repr(C)]
pub(super) struct Transaction {
    base: u64,
    ops: *const Op,
    count: usize,
}
#[repr(C)]
pub(super) struct Point {
    x: f64,
    y: f64,
}
#[repr(C)]
pub(super) struct Client {
    size: u32,
    data: Raw,
    info: unsafe extern "C" fn(Raw, *mut Info) -> i32,
    text: unsafe extern "C" fn(Raw, u64, Span, *mut u8) -> i32,
    apply: unsafe extern "C" fn(Raw, *const Transaction, *mut u64) -> i32,
    rect: unsafe extern "C" fn(Raw, Span, *mut Span, *mut Rect) -> i32,
    hit: unsafe extern "C" fn(Raw, Point, *mut u64) -> i32,
    purpose: u32,
}
impl Client {
    pub(super) fn new(data: &Data) -> Self {
        Self {
            size: std::mem::size_of::<Self>() as u32,
            data: ptr::from_ref(data).cast_mut().cast(),
            info,
            text,
            apply,
            rect,
            hit,
            purpose: 0,
        }
    }
}

// SAFETY: 呼び出し中は Binding が Data を所有する。再入時に別の可変参照を作らない。
fn call(data: Raw, f: impl FnOnce(&Data, &mut Document) -> Result<(), Error>) -> i32 {
    match catch_unwind(AssertUnwindSafe(|| {
        let d = unsafe { &*data.cast::<Data>() };
        let mut doc = d.field.0.try_borrow_mut().map_err(|_| Error::Busy)?;
        f(d, &mut doc)
    })) {
        Ok(Ok(())) => 0,
        Ok(Err(e)) => e as i32,
        Err(_) => Error::Rejected as i32,
    }
}
unsafe extern "C" fn info(data: Raw, out: *mut Info) -> i32 {
    call(data, |_, doc| {
        let state = doc.state();
        unsafe {
            *out = Info {
                revision: state.revision,
                len: state.text.len() as u64,
                selection: Span {
                    a: state.selection.anchor as u64,
                    b: state.selection.cursor as u64,
                },
            }
        };
        Ok(())
    })
}
unsafe extern "C" fn text(data: Raw, rev: u64, range: Span, out: *mut u8) -> i32 {
    call(data, |_, doc| {
        let state = doc.state();
        if rev != state.revision {
            return Err(Error::Stale);
        }
        // 読み出しだけは UTF-8 の文字をまたいでよい。
        let bytes = state
            .text
            .as_bytes()
            .get(range.range())
            .ok_or(Error::InvalidText)?;
        if !bytes.is_empty() {
            unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), out, bytes.len()) }
        }
        Ok(())
    })
}
unsafe extern "C" fn apply(data: Raw, t: *const Transaction, out: *mut u64) -> i32 {
    call(data, |d, doc| {
        let t = unsafe { &*t };
        if t.base != doc.state().revision {
            return Err(Error::Stale);
        }
        let mut edits = Vec::new();
        edits.try_reserve(t.count).map_err(|_| Error::Overflow)?;
        for i in 0..t.count {
            // SAFETY: 借用中の編集要求から種類に合う共用体メンバーだけを読む。
            let edit = unsafe {
                let op = &*t.ops.add(i);
                match op.kind {
                    0 => Edit::Replace(op.data.replace.range.range(), op.data.replace.text.copy()?),
                    1 => Edit::Select(op.data.select.selection()),
                    2 => {
                        let m = op.data.mark;
                        Edit::Mark(Preedit {
                            replacement: m.range.range(),
                            text: m.text.copy()?,
                            selection: m.selection.selection(),
                            selection_visible: m.visible != 0,
                        })
                    }
                    3 => Edit::Clear,
                    _ => return Err(Error::InvalidText),
                }
            };
            edits.push(edit);
        }
        let before = doc.state().body_revision;
        let revision = doc.apply(t.base, edits)?;
        unsafe { *out = revision };
        d.changed(doc.state().body_revision != before);
        Ok(())
    })
}
unsafe extern "C" fn rect(data: Raw, range: Span, actual: *mut Span, out: *mut Rect) -> i32 {
    call(data, |d, doc| {
        let pos = range.range();
        let origin = d.bounds.get();
        let visible = doc.state().visible();
        visible.get(pos.clone()).ok_or(Error::InvalidText)?;
        let (x, right) = d.line(&visible, |r, id| {
            if let Some(span) = r.selection(id, pos.clone())?.first() {
                return Ok((span.left, span.right));
            }
            let x = r.caret_x(id, pos.start)?;
            Ok((x, x))
        })?;
        unsafe {
            *actual = range;
            *out = Rect {
                x: origin.x + x,
                y: origin.y,
                width: (right - x).max(1.),
                height: origin.height,
            }
        };
        Ok(())
    })
}
unsafe extern "C" fn hit(data: Raw, point: Point, out: *mut u64) -> i32 {
    call(data, |d, doc| {
        let offset = d.line(&doc.state().visible(), |r, id| {
            r.hit_test(id, point.x - d.bounds.get().x)
        })?;
        unsafe { *out = offset as u64 };
        Ok(())
    })
}
