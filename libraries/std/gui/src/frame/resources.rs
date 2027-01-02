//! 描画先が所有する画像と文字配置。ID は解放後に再利用しない。
use super::{dr_create, dr_destroy, FrameError};
use std::{
    collections::BTreeMap,
    ffi::{c_char, c_void, CString},
    ptr::{self, NonNull},
    sync::atomic::{AtomicU64, Ordering},
};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Interval {
    pub left: f64,
    pub right: f64,
}

extern "C" {
    fn tl_line_break(line: *const c_void, start: usize, width: f64) -> usize;
    fn tl_line_selection(
        line: *const c_void,
        start: usize,
        end: usize,
        out: *mut Interval,
        count: usize,
    ) -> usize;
    fn tl_line_next(line: *const c_void, offset: usize) -> usize;
    fn tl_line_previous(line: *const c_void, offset: usize) -> usize;
    fn tl_line_run_count(line: *const c_void) -> usize;
    fn dr_image_create(pixels: *const u8, length: usize, width: i32, height: i32) -> *mut c_void;
    fn dr_image_destroy(image: *mut c_void);
    fn tl_engine_create(family: *const c_char, size: f64) -> *mut c_void;
    fn tl_engine_destroy(engine: *mut c_void);
    fn tl_line_create(engine: *mut c_void, text: *const c_char, length: usize) -> *mut c_void;
    fn tl_line_destroy(line: *mut c_void);
    fn tl_line_width(line: *const c_void) -> f64;
    fn tl_line_offset(line: *const c_void, x: f64) -> usize;
    fn tl_line_x(line: *const c_void, offset: usize) -> f64;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ImageId(u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FontId(u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TextId(u64);

pub(super) fn next_id() -> Result<u64, FrameError> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    #[allow(deprecated, reason = "Linux の結合試験で使う Rust 1.87 では try_update が未安定")]
    NEXT.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
        .map_err(|_| FrameError::Allocation)
}

struct Raster(NonNull<c_void>);
impl Drop for Raster {
    fn drop(&mut self) {
        // SAFETY: dr_image_create の戻り値を単独所有する。
        unsafe { dr_image_destroy(self.0.as_ptr()) }
    }
}

struct Bitmap {
    #[cfg(any(reml_gui_gpu, test))]
    rgba: Vec<u8>,
    #[cfg(any(reml_gui_gpu, test))]
    width: i32,
    #[cfg(any(reml_gui_gpu, test))]
    height: i32,
    raster: Raster,
}

fn upload(rgba: &[u8], width: i32, height: i32) -> Result<Raster, FrameError> {
    // SAFETY: C 側は明示した長さを確認し、呼び出し中にコピーする。
    NonNull::new(unsafe { dr_image_create(rgba.as_ptr(), rgba.len(), width, height) })
        .map(Raster)
        .ok_or(FrameError::Allocation)
}

struct Font {
    engine: NonNull<c_void>,
    cache: NonNull<c_void>,
}
impl Drop for Font {
    fn drop(&mut self) {
        // SAFETY: 行は先に破棄する。キャッシュがエンジンを借りている。
        unsafe {
            dr_destroy(self.cache.as_ptr());
            tl_engine_destroy(self.engine.as_ptr());
        }
    }
}
struct Line {
    handle: NonNull<c_void>,
    font: FontId,
    text: String,
}
impl Drop for Line {
    fn drop(&mut self) {
        // SAFETY: tl_line_create の戻り値を単独所有する。
        unsafe { tl_line_destroy(self.handle.as_ptr()) }
    }
}

#[derive(Default)]
pub struct Resources {
    // 宣言順に解放。行が参照するエンジンを最後まで保持する。
    lines: BTreeMap<TextId, Line>,
    fonts: BTreeMap<FontId, Font>,
    images: BTreeMap<ImageId, Bitmap>,
}

impl Resources {
    pub fn remove_image(&mut self, id: ImageId) -> bool {
        self.images.remove(&id).is_some()
    }

    pub fn remove_text(&mut self, id: TextId) -> bool {
        self.lines.remove(&id).is_some()
    }

    /// フォントに依存する行の ID も同時に失効する。
    pub fn remove_font(&mut self, id: FontId) -> bool {
        self.lines.retain(|_, line| line.font != id);
        self.fonts.remove(&id).is_some()
    }

    /// 左上から右下に並ぶ通常の RGBA8 を登録する。復旧用の画素も乗算済みで保存。
    pub fn image(&mut self, width: u32, height: u32, rgba: &[u8]) -> Result<ImageId, FrameError> {
        if width == 0
            || height == 0
            || width > i32::MAX as u32
            || height > i32::MAX as u32
            || (width as usize)
                .checked_mul(height as usize)
                .and_then(|n| n.checked_mul(4))
                != Some(rgba.len())
        {
            return Err(FrameError::InvalidSize);
        }
        let mut rgba = rgba.to_vec();
        for pixel in rgba.chunks_exact_mut(4) {
            let a = pixel[3] as u16;
            for channel in &mut pixel[..3] {
                *channel = ((*channel as u16 * a + 127) / 255) as u8;
            }
        }
        let id = ImageId(next_id()?);
        let (width, height) = (width as i32, height as i32);
        let raster = upload(&rgba, width, height)?;
        self.images.insert(
            id,
            Bitmap {
                #[cfg(any(reml_gui_gpu, test))]
                rgba,
                #[cfg(any(reml_gui_gpu, test))]
                width,
                #[cfg(any(reml_gui_gpu, test))]
                height,
                raster,
            },
        );
        Ok(id)
    }

    pub fn font(&mut self, family: Option<&str>, size: f64) -> Result<FontId, FrameError> {
        if !size.is_finite() || size <= 0. {
            return Err(FrameError::InvalidSize);
        }
        let name = family
            .map(CString::new)
            .transpose()
            .map_err(|_| FrameError::InvalidText)?;
        let id = FontId(next_id()?);
        // SAFETY: 名前は生成中有効。戻り値は Font が所有する。
        unsafe {
            let engine = NonNull::new(tl_engine_create(
                name.as_ref().map_or(ptr::null(), |n| n.as_ptr()),
                size,
            ))
            .ok_or(FrameError::Allocation)?;
            let Some(cache) = NonNull::new(dr_create(engine.as_ptr())) else {
                tl_engine_destroy(engine.as_ptr());
                return Err(FrameError::Allocation);
            };
            self.fonts.insert(id, Font { engine, cache });
        }
        Ok(id)
    }

    pub fn text(&mut self, font: FontId, text: &str) -> Result<TextId, FrameError> {
        if text.len() > u32::MAX as usize || text.contains(['\r', '\n']) {
            return Err(FrameError::InvalidText);
        }
        let f = self.fonts.get(&font).ok_or(FrameError::Stale)?;
        let id = TextId(next_id()?);
        // SAFETY: UTF-8 の1行を長さ付きで渡す。エンジンは行より長く生存する。
        let text = text.to_owned();
        let handle = NonNull::new(unsafe {
            tl_line_create(f.engine.as_ptr(), text.as_ptr().cast(), text.len())
        })
        .ok_or(FrameError::Allocation)?;
        self.lines.insert(id, Line { handle, font, text });
        Ok(id)
    }

    pub fn width(&self, id: TextId) -> Result<f64, FrameError> {
        let line = self.lines.get(&id).ok_or(FrameError::Stale)?;
        // SAFETY: 参照中は行が解放されない。
        Ok(unsafe { tl_line_width(line.handle.as_ptr()) })
    }

    pub fn caret_x(&self, id: TextId, offset: usize) -> Result<f64, FrameError> {
        let line = self.lines.get(&id).ok_or(FrameError::Stale)?;
        if !line.text.is_char_boundary(offset) {
            return Err(FrameError::InvalidText);
        }
        // SAFETY: 有効な文字境界を指定する。
        Ok(unsafe { tl_line_x(line.handle.as_ptr(), offset) })
    }

    /// 描画対象の同じ行で、書記素の前後の UTF-8 バイト位置を求める。
    pub fn step(&self, id: TextId, offset: usize, forward: bool) -> Result<usize, FrameError> {
        let line = self.lines.get(&id).ok_or(FrameError::Stale)?;
        if !line.text.is_char_boundary(offset) {
            return Err(FrameError::InvalidText);
        }
        // SAFETY: 検査済みの行と文字境界。端では同じ位置を返す。
        Ok(unsafe {
            if forward {
                tl_line_next(line.handle.as_ptr(), offset)
            } else {
                tl_line_previous(line.handle.as_ptr(), offset)
            }
        })
    }

    pub fn line_break(&self, id: TextId, start: usize, width: f64) -> Result<usize, FrameError> {
        let line = self.lines.get(&id).ok_or(FrameError::Stale)?;
        if !width.is_finite() || width < 0. {
            return Err(FrameError::InvalidSize);
        }
        // SAFETY: C 側で文字境界を検証し、行の外を指す指定は拒否する。
        let end = unsafe { tl_line_break(line.handle.as_ptr(), start, width) };
        if end == usize::MAX {
            return Err(FrameError::InvalidText);
        }
        Ok(end)
    }

    /// 論理順の半開区間が複数の表示区間になる場合も、各区間を別々に返す。
    pub fn selection(
        &self,
        id: TextId,
        range: std::ops::Range<usize>,
    ) -> Result<Vec<Interval>, FrameError> {
        let line = self.lines.get(&id).ok_or(FrameError::Stale)?;
        let raw = line.handle.as_ptr();
        // SAFETY: 領域はラン数と同じ長さを確保し、C は容量を超えて書かない。
        let mut out = vec![Interval::default(); unsafe { tl_line_run_count(raw) }];
        let count =
            unsafe { tl_line_selection(raw, range.start, range.end, out.as_mut_ptr(), out.len()) };
        if count > out.len() {
            return Err(FrameError::InvalidText);
        }
        out.truncate(count);
        Ok(out)
    }

    pub fn hit_test(&self, id: TextId, x: f64) -> Result<usize, FrameError> {
        if !x.is_finite() {
            return Err(FrameError::InvalidSize);
        }
        let line = self.lines.get(&id).ok_or(FrameError::Stale)?;
        // SAFETY: 描画に使う行をそのまま借りる。
        Ok(unsafe { tl_line_offset(line.handle.as_ptr(), x) })
    }

    pub(super) fn raster(&self, id: ImageId) -> Result<*const c_void, FrameError> {
        Ok(self
            .images
            .get(&id)
            .ok_or(FrameError::Stale)?
            .raster
            .0
            .as_ptr())
    }

    pub(super) fn line(&self, id: TextId) -> Result<(*const c_void, *mut c_void), FrameError> {
        let l = self.lines.get(&id).ok_or(FrameError::Stale)?;
        Ok((l.handle.as_ptr(), self.fonts[&l.font].cache.as_ptr()))
    }

    #[cfg(any(reml_gui_gpu, test))]
    pub(super) fn restore(&mut self) -> Result<(), FrameError> {
        self.restore_with(upload)
    }

    #[cfg(any(reml_gui_gpu, test))]
    fn restore_with(
        &mut self,
        mut recreate: impl FnMut(&[u8], i32, i32) -> Result<Raster, FrameError>,
    ) -> Result<(), FrameError> {
        // 全件が成功した後だけ入れ替え、失敗時も元の ID と画素を保持する。
        let mut pending = Vec::new();
        for img in self.images.values() {
            pending.push(recreate(&img.rgba, img.width, img.height)?);
        }
        for (img, raster) in self.images.values_mut().zip(pending) {
            img.raster = raster;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restoration_is_atomic_and_alpha_is_applied_once() {
        let mut r = Resources::default();
        let a = r.image(1, 1, &[255, 128, 0, 128]).unwrap();
        let b = r.image(1, 1, &[0, 0, 255, 255]).unwrap();
        let before = (r.raster(a).unwrap(), r.raster(b).unwrap());
        let result = r.restore_with(|data, w, h| {
            if data[2] == 255 {
                return Err(FrameError::Allocation);
            }
            upload(data, w, h)
        });
        assert_eq!(result, Err(FrameError::Allocation));
        assert_eq!(before, (r.raster(a).unwrap(), r.raster(b).unwrap()));
        r.restore().unwrap();
        assert_eq!(r.images[&a].rgba, [128, 64, 0, 128]);
        assert_ne!(before.0, r.raster(a).unwrap());
        assert!(r.image(3, 1, &[0; 4]).is_err());
    }
}

#[cfg(test)]
mod editing_tests {
    use super::*;

    #[test]
    fn line_breaks_graphemes_and_bidirectional_selection() {
        let mut r = Resources::default();
        let font = r.font(None, 18.).unwrap();
        let text = "か\u{3099}👩‍💻日";
        let line = r.text(font, text).unwrap();
        let kana = "か\u{3099}".len();
        let emoji = text.len() - "日".len();
        for (a, b) in [(0, kana), (kana, emoji), (emoji, text.len())] {
            assert_eq!(r.step(line, a, true).unwrap(), b);
            assert_eq!(r.step(line, b, false).unwrap(), a);
            assert_eq!(r.line_break(line, a, 0.1).unwrap(), b);
        }
        assert!(r.selection(line, 1..kana).is_err());
        assert!(r.line_break(line, 1, 24.).is_err());
        assert_eq!(r.step(line, text.len(), true).unwrap(), text.len());
        let punctuation = r.text(font, "日本語。次").unwrap();
        let width = r.caret_x(punctuation, "日本語".len()).unwrap() + 0.2;
        let end = r.line_break(punctuation, 0, width).unwrap();
        assert!(end > 0 && end != "日本語".len(), "禁則位置 {end}");
        let mixed = "ab אבג cd 日本";
        let bidi = r.text(font, mixed).unwrap();
        let spans = r.selection(bidi, 0.."ab א".len()).unwrap();
        assert!(spans.len() >= 2);
        assert!(spans.iter().all(|span| span.right > span.left));
        assert!(spans.windows(2).any(|pair| pair[0].right < pair[1].left));
        let full = r.selection(bidi, 0..mixed.len()).unwrap();
        let total: f64 = full.iter().map(|s| s.right - s.left).sum();
        assert!((total - r.width(bidi).unwrap()).abs() < 0.1);
        assert!(r.selection(bidi, 2..2).unwrap().is_empty());
    }
}
