//! Cargo の GUI ランタイムと LLVM の静的リンクで同じ依存順を使う。
//! build.rs からも読み込むため、他のモジュールには依存しない。

pub fn accesskit_dir(sdk: &std::path::Path, arch: &str) -> std::path::PathBuf {
    sdk.join("lib/linux").join(arch).join("shared")
}

/// Wayland の CPU 描画に必要な共有ライブラリと GPU 構成だけの追加分。
/// ANGLE の EGL・GLES 本体は描画方式の決定時に読み込む。
pub fn shared_libraries(gpu: bool) -> impl Iterator<Item = &'static str> {
    let common = [
        "reskia",
        "wayland-client",
        "xkbcommon",
        "pangoft2-1.0",
        "pango-1.0",
        "gobject-2.0",
        "glib-2.0",
        "fontconfig",
        "dl",
    ];
    let extra = if gpu { &["wayland-egl"][..] } else { &[] };
    common.into_iter().chain(extra.iter().copied())
}
