//! Win32 の静的 GUI ランタイムと Reskia を Cargo 外から使う。公開先の判定は変更しない。
use reml_llvm_backend::runtime_link::{
    find_runtime_library, find_rust_runtime_library, generate_link_command, Platform,
};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

mod gui_link;

fn imports(path: &Path) -> Vec<String> {
    let result = Command::new("llvm-readobj")
        .arg("--coff-imports")
        .arg(path)
        .output()
        .unwrap();
    assert!(result.status.success());
    String::from_utf8(result.stdout)
        .unwrap()
        .lines()
        .filter_map(|line| line.trim().strip_prefix("Name: "))
        .map(|name| name.to_ascii_lowercase())
        .collect()
}

#[test]
#[ignore = "Windows x86_64 MSVC の GUI 用静的ライブラリ、Reskia、LLVM が必要"]
fn static_gui_runtime_loads_without_angle() {
    assert!(cfg!(all(
        windows,
        target_arch = "x86_64",
        target_env = "msvc"
    )));
    let native = find_runtime_library().unwrap();
    let rust = find_rust_runtime_library().unwrap();
    assert_eq!(
        native,
        PathBuf::from(env::var_os("REML_RUNTIME_PATH").unwrap())
    );
    assert_eq!(
        rust,
        PathBuf::from(env::var_os("REML_RUST_RUNTIME_PATH").unwrap())
    );
    let dir = PathBuf::from(env::var_os("REML_GUI_RESKIA_BUILD_DIR").unwrap());
    assert!(dir.is_absolute() && dir.join("libreskia.lib").is_file());
    let work = gui_link::Work::new();
    let source = work.source();
    let object = work.0.join("main.obj");
    let program = work.0.join("gui.exe");
    let link = generate_link_command(Platform::Windows, &object, &native, &rust, &program).unwrap();
    assert!(Command::new(link.program())
        .args(["/nologo", "/MD", "/c"])
        .arg(&source)
        .arg(format!("/Fo{}", object.display()))
        .status()
        .unwrap()
        .success());
    assert!(Command::new(link.program())
        .args(link.args())
        .status()
        .unwrap()
        .success());
    let dll = dir.join("libreskia.dll");
    assert!(imports(&program).iter().any(|name| name == "libreskia.dll"));
    for path in [&program, &dll] {
        let names = imports(path);
        assert!(!names.is_empty(), "インポート情報なし {path:?}");
        for name in names {
            assert!(
                !matches!(name.as_str(), "libegl.dll" | "libglesv2.dll"),
                "{name}"
            );
        }
    }
    let sdk = env::var_os("REML_GUI_ACCESSKIT_DIR");
    assert_eq!(
        imports(&program).iter().any(|name| name == "accesskit.dll"),
        sdk.is_some()
    );
    if let Some(sdk) = sdk {
        let shared = reml_contracts::runtime_link_contract::windows_gui::ACCESSKIT_DIR;
        fs::copy(
            PathBuf::from(sdk).join(shared).join("accesskit.dll"),
            work.0.join("accesskit.dll"),
        )
        .unwrap();
    }
    fs::copy(&dll, work.0.join("libreskia.dll")).unwrap();
    assert!(Command::new(&program)
        .current_dir(&work.0)
        .status()
        .unwrap()
        .success());
}
