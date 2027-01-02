//! IME に最初に通知する。未処理のメッセージは入力用のサブクラスへ渡す。
use super::Raw;
type Filter = unsafe extern "system" fn(Raw, u32, usize, isize, usize, usize) -> isize;
#[link(name = "comctl32")]
extern "system" {
    fn SetWindowSubclass(window: Raw, filter: Filter, id: usize, data: usize) -> i32;
    fn GetWindowSubclass(window: Raw, filter: Filter, id: usize, data: *mut usize) -> i32;
    fn RemoveWindowSubclass(window: Raw, filter: Filter, id: usize) -> i32;
    fn DefSubclassProc(window: Raw, message: u32, w: usize, l: isize) -> isize;
}
extern "C" {
    fn ime_win32_handle_message(
        surface: Raw,
        message: u32,
        w: usize,
        l: *mut isize,
        result: *mut isize,
    ) -> i32;
}
unsafe extern "system" fn filter(
    window: Raw,
    message: u32,
    w: usize,
    mut l: isize,
    id: usize,
    data: usize,
) -> isize {
    let mut result = 0;
    // SAFETY: 同じ UI スレッド上で surface を解放する前にフィルターを外す。
    unsafe {
        let handled = ime_win32_handle_message(data as Raw, message, w, &mut l, &mut result);
        if message == 0x0082 {
            // WM_NCDESTROY
            RemoveWindowSubclass(window, filter, id);
        }
        if handled != 0 {
            result
        } else {
            DefSubclassProc(window, message, w, l)
        }
    }
}
pub(super) unsafe fn attach(window: Raw, surface: Raw) -> bool {
    unsafe { SetWindowSubclass(window, filter, surface as usize, surface as usize) != 0 }
}
pub(super) unsafe fn detach(window: Raw, surface: Raw) -> bool {
    // WM_NCDESTROY で取り外し済みの場合も寿命を終えられる。
    let mut data = 0;
    unsafe {
        GetWindowSubclass(window, filter, surface as usize, &mut data) == 0
            || RemoveWindowSubclass(window, filter, surface as usize) != 0
    }
}
