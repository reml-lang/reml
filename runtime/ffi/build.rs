use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_LINK_RUNTIME");
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_RUNTIME_SUPPORT");
    // The reml_runtime dependency provides the native archive with runtime_support.
    // Force-loading the same archive again would produce duplicate symbols, so this
    // build script links the archive only when link_runtime is used by itself.
    if std::env::var_os("CARGO_FEATURE_LINK_RUNTIME").is_none()
        || std::env::var_os("CARGO_FEATURE_RUNTIME_SUPPORT").is_some()
    {
        return;
    }
    // Windows の C 専用アーカイブは、同じ最終バイナリに Rust runtime があると
    // シンボルが二重定義になる。Windows では reml_runtime クレートを提供元にする。
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        return;
    }
    // Link libreml_runtime.a from runtime/native/build.
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let runtime_native = manifest
        .parent()
        .expect("ランタイムのルートが見つかりません")
        .join("native");
    let runtime_build = runtime_native.join("build");

    println!(
        "cargo:rerun-if-changed={}",
        runtime_native.join("Makefile").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        runtime_native.join("src").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        runtime_native.join("include").display()
    );

    println!("cargo:rustc-link-search=native={}", runtime_build.display());

    let archive = runtime_build.join("libreml_runtime.a");
    println!("cargo:rerun-if-changed={}", archive.display());
    if cfg!(target_os = "macos") {
        // Force-load the native archive because ld64.lld can fail to resolve helper
        // exports when archive members are loaded lazily.
        println!("cargo:rustc-link-arg=-Wl,-force_load,{}", archive.display());
    } else {
        println!("cargo:rustc-link-lib=static=reml_runtime");
    }
}
