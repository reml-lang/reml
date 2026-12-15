//! Rust の静的ライブラリから GUI の実装を取り出し、Cargo 外の実行物にリンクする。
#![cfg(target_os = "linux")]

use reml_llvm_backend::runtime_link::{
    find_runtime_library, find_rust_runtime_library, generate_link_command, Platform,
};
use std::{env, process::Command};
mod gui_link;

#[test]
#[ignore = "Linux の GUI 用静的ライブラリ、Reskia、readelf が必要"]
fn static_gui_runtime_loads_without_angle() {
    let native = find_runtime_library().unwrap();
    let rust = find_rust_runtime_library().unwrap();
    let work = gui_link::Work::new();
    let source = work.source();
    let object = work.0.join("main.o");
    let program = work.0.join("gui");
    let link = generate_link_command(Platform::Linux, &object, &native, &rust, &program).unwrap();
    let cc = env::var_os("CC").unwrap_or_else(|| link.program().into());
    assert!(Command::new(&cc)
        .arg("-c")
        .arg(source)
        .arg("-o")
        .arg(&object)
        .status()
        .unwrap()
        .success());
    assert!(Command::new(&cc)
        .args(link.args())
        .status()
        .unwrap()
        .success());
    let elf = Command::new("readelf")
        .arg("-d")
        .arg(&program)
        .output()
        .unwrap();
    assert!(elf.status.success());
    let table = String::from_utf8(elf.stdout).unwrap();
    let needs = |lib: &str| {
        table
            .lines()
            .any(|line| line.contains("(NEEDED)") && line.contains(lib))
    };
    for library in [
        "libreskia.so",
        "libwayland-client.so",
        "libxkbcommon.so",
        "libpango-1.0.so",
    ] {
        assert!(needs(library), "{library}\n{table}");
    }
    assert_eq!(
        needs("libwayland-egl.so"),
        env::var_os("REML_GUI_ANGLE_INCLUDE_DIR").is_some()
    );
    assert_eq!(
        needs("libaccesskit.so"),
        env::var_os("REML_GUI_ACCESSKIT_DIR").is_some()
    );
    assert!(!needs("libEGL.so") && !needs("libGLESv2.so"));
    assert!(Command::new(program)
        .env_clear()
        .status()
        .unwrap()
        .success());
}
