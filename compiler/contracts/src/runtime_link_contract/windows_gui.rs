//! Windows x86_64 MSVC。Cargo と LLVM から同じインポートライブラリを使う。
//! ANGLE は EGL を開始するときだけ読み込む。Reskia はビルド先を明示して渡す。
pub const RESKIA: &str = "libreskia";
pub const ACCESSKIT_DIR: &str = "lib/windows/x86_64/msvc/shared";
pub const SYSTEM: &[&str] = &[
    "user32", "gdi32", "comctl32", "imm32", "dwrite", "winmm", "xinput",
];
