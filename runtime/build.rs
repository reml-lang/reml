use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};

#[path = "../compiler/contracts/src/runtime_link_contract/linux_gui.rs"]
mod linux_gui;
#[path = "../compiler/contracts/src/runtime_link_contract/windows_gui.rs"]
mod windows_gui;

fn command_status(command: &mut Command, description: &str) -> ExitStatus {
    command
        .status()
        .unwrap_or_else(|error| panic!("{description} の起動に失敗しました: {error}"))
}

fn cmake_profile() -> &'static str {
    match env::var("PROFILE").as_deref() {
        Ok("debug") => "Debug",
        _ => "Release",
    }
}

fn detected_pcre2_prefix() -> Option<PathBuf> {
    if let Some(prefix) = env::var_os("PCRE2_PREFIX") {
        return Some(PathBuf::from(prefix));
    }
    [
        PathBuf::from("/opt/homebrew/opt/pcre2"),
        PathBuf::from("/usr/local/opt/pcre2"),
    ]
    .into_iter()
    .find(|path| path.join("include").join("pcre2.h").exists())
}

fn windows_vcpkg_root() -> Option<PathBuf> {
    env::var_os("VCPKG_ROOT")
        .map(PathBuf::from)
        .filter(|root| root.join("scripts/buildsystems/vcpkg.cmake").exists())
}

fn add_windows_vcpkg_config(configure: &mut Command) {
    if env::var_os("CMAKE_TOOLCHAIN_FILE").is_some() {
        return;
    }
    if let Some(root) = windows_vcpkg_root() {
        configure.arg(format!(
            "-DCMAKE_TOOLCHAIN_FILE={}",
            root.join("scripts/buildsystems/vcpkg.cmake").display()
        ));
        configure.arg("-DVCPKG_TARGET_TRIPLET=x64-windows");
    }
}

fn emit_windows_pcre2_link_search() {
    let prefix = env::var_os("CMAKE_PREFIX_PATH")
        .map(PathBuf::from)
        .or_else(|| windows_vcpkg_root().map(|root| root.join("installed").join("x64-windows")));
    if let Some(prefix) = prefix {
        let library_dir = prefix.join("lib");
        if library_dir.is_dir() {
            println!("cargo:rustc-link-search=native={}", library_dir.display());
        }
    }
    println!("cargo:rustc-link-lib=dylib=pcre2-8");
}

// GUI を組み込む構成だけで Reskia を要求する。CPU 描画に ANGLE は不要。
fn build_gui(manifest: &Path, output: &Path, generator: &str, profile: &str, target: &str) {
    println!("cargo:rustc-check-cfg=cfg(reml_gui_desktop)");
    if target == "aarch64-apple-darwin" {
        println!("cargo:rustc-cfg=reml_gui_desktop");
    }
    println!("cargo:rustc-check-cfg=cfg(reml_gui_canvas)");
    println!("cargo:rustc-check-cfg=cfg(reml_gui_gpu)");
    println!("cargo:rustc-check-cfg=cfg(reml_gui_ax)");
    println!("cargo:rerun-if-env-changed=REML_GUI_ACCESSKIT_DIR");
    println!("cargo:rerun-if-env-changed=REML_GUI_ANGLE_INCLUDE_DIR");
    println!("cargo:rerun-if-env-changed=REML_GUI_RESKIA_BUILD_DIR");
    println!("cargo:rerun-if-env-changed=REML_GUI_RESKIA_SOURCE_DIR");
    let Some(build) = env::var_os("REML_GUI_RESKIA_BUILD_DIR") else {
        return;
    };
    // Alpine はベンダー名に alpine を使う。描画の構築条件と公開 AOT の対象は別に判定する。
    let linux = (target.starts_with("aarch64-") || target.starts_with("x86_64-"))
        && (target.ends_with("-linux-gnu") || target.ends_with("-linux-musl"));
    let windows = target == "x86_64-pc-windows-msvc";
    assert!(
        target.ends_with("apple-darwin") || linux || windows,
        "GUI 描画の未対応ターゲット: {target}"
    );
    let build = PathBuf::from(build)
        .canonicalize()
        .expect("Reskia のビルド先");
    let source = PathBuf::from(
        env::var_os("REML_GUI_RESKIA_SOURCE_DIR")
            .expect("REML_GUI_RESKIA_SOURCE_DIR にヘッダーの親を指定してください"),
    )
    .canonicalize()
    .expect("Reskia のソース位置");
    let native = manifest.join("../libraries/native");
    let out = output.join("gui-build");
    for path in [
        "CMakeLists.txt",
        "libraries/libdraw",
        "libraries/libgamehost",
        "libraries/libtextlayout",
        "libraries/libuisurface",
        "libraries/libwindowhost",
        "libraries/libuicomponents",
        "libraries/libimebridge",
    ] {
        println!("cargo:rerun-if-changed={}", native.join(path).display());
    }
    if !linux && !windows {
        println!(
            "cargo:rerun-if-changed={}",
            native.join("libraries/libcocoa").display()
        );
    }
    for path in [
        source.join("capi"),
        source.join("handles"),
        build.join(if linux {
            "libreskia.so"
        } else if windows {
            "libreskia.dll"
        } else {
            "libreskia.dylib"
        }),
    ] {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    let arch = if target.starts_with("aarch64-") {
        "arm64"
    } else {
        "x86_64"
    };
    let mut configure = Command::new("cmake");
    let gpu = env::var_os("REML_GUI_ANGLE_INCLUDE_DIR");
    if !linux && !windows {
        configure.arg(format!("-DCMAKE_OSX_ARCHITECTURES={arch}"));
    }
    if let Some(path) = env::var_os("REML_GUI_ACCESSKIT_DIR") {
        assert!(
            !linux || target.ends_with("-linux-gnu"),
            "Linux の AccessKit は GNU 用です"
        );
        let sdk = PathBuf::from(path)
            .canonicalize()
            .expect("AccessKit C の展開先");
        let (lib, adapter) = if linux {
            println!(
                "cargo:rerun-if-changed={}",
                native.join("accesskit-linux.cmake").display()
            );
            let arch = target.split('-').next().unwrap();
            (
                linux_gui::accesskit_dir(&sdk, arch),
                "accessibilitybridge_linux",
            )
        } else if windows {
            println!(
                "cargo:rerun-if-changed={}",
                native.join("accesskit-windows.cmake").display()
            );
            (
                sdk.join(windows_gui::ACCESSKIT_DIR),
                "accessibilitybridge_win32",
            )
        } else {
            (
                sdk.join("lib/macos").join(arch).join("shared"),
                "accessibilitybridge_macos",
            )
        };
        println!(
            "cargo:rerun-if-changed={}",
            native.join("libraries/libaccessibilitybridge").display()
        );
        for item in [lib.clone(), sdk.join("include")] {
            println!("cargo:rerun-if-changed={}", item.display());
        }
        if linux && target.starts_with("aarch64-") {
            println!(
                "cargo:rerun-if-changed={}",
                sdk.join("Cargo.lock").display()
            );
        } else {
            println!("cargo:rerun-if-changed={}", sdk.display());
        }
        configure
            .arg("-DREML_GUI_AX=ON")
            .arg("-U_accesskit_static_lib")
            .arg(format!("-Daccesskit_DIR={}", sdk.display()));
        println!("cargo:rustc-cfg=reml_gui_ax");
        println!("cargo:rustc-link-search=native={}", lib.display());
        for name in [adapter, "accessibilitybridge"] {
            println!("cargo:rustc-link-lib=static={name}");
        }
        println!("cargo:rustc-link-lib=dylib=accesskit");
        if !windows {
            println!("cargo:rustc-link-arg=-Wl,-rpath,{}", lib.display());
            if !linux {
                println!("cargo:rustc-link-lib=dylib=c++");
            }
        }
    } else {
        configure.arg("-DREML_GUI_AX=OFF");
    }
    if let Some(path) = &gpu {
        let includes = Path::new(path)
            .canonicalize()
            .expect("ANGLE のヘッダー位置");
        // ヘッダーの親には他のビルド出力や標準ライブラリも置かれる。
        for dir in ["EGL", "GLES3", "KHR"] {
            println!("cargo:rerun-if-changed={}", includes.join(dir).display());
        }
        println!(
            "cargo:rerun-if-changed={}",
            native.join("libraries/libgpusurface").display()
        );
        configure.arg(format!("-DANGLE_INCLUDE_DIR={}", includes.display()));
        configure.arg("-DREML_GUI_GPU=ON");
    } else {
        configure.arg("-DREML_GUI_GPU=OFF");
    }
    configure
        .arg("-S")
        .arg(native)
        .arg("-B")
        .arg(&out)
        .arg("-G")
        .arg(generator)
        .arg(format!("-DCMAKE_BUILD_TYPE={profile}"))
        .arg(format!("-DRESKIA_SOURCE_DIR={}", source.display()))
        .arg(format!("-DRESKIA_BUILD_DIR={}", build.display()));
    assert!(command_status(&mut configure, "GUI 描画の構成").success());
    let mut compile = Command::new("cmake");
    compile.arg("--build").arg(&out).args([
        "--config",
        profile,
        "--target",
        if gpu.is_some() {
            "reml_gui_gpu"
        } else {
            "reml_gui_cpu"
        },
    ]);
    assert!(command_status(&mut compile, "GUI 描画の構築").success());
    println!("cargo:rustc-cfg=reml_gui_canvas");
    println!(
        "cargo:rustc-link-search=native={}",
        out.join("lib").display()
    );
    println!("cargo:rustc-link-search=native={}", build.display());
    if gpu.is_some() {
        println!("cargo:rustc-cfg=reml_gui_gpu");
        println!("cargo:rustc-link-lib=static=draw_ganesh");
        println!("cargo:rustc-link-lib=static=gpusurface");
    }
    for lib in [
        "draw",
        "textlayout",
        "uisurface",
        "windowhost_input",
        "gamehost",
        "uicomponents_core",
        "imebridge",
        "windowhost",
    ] {
        println!("cargo:rustc-link-lib=static={lib}");
    }
    if windows {
        println!("cargo:rustc-cfg=reml_gui_desktop");
        println!(
            "cargo:rerun-if-changed={}",
            build.join("libreskia.lib").display()
        );
        println!(
            "cargo:rerun-if-changed=../compiler/contracts/src/runtime_link_contract/windows_gui.rs"
        );
        println!("cargo:rustc-link-lib=dylib={}", windows_gui::RESKIA);
        for library in windows_gui::SYSTEM {
            println!("cargo:rustc-link-lib=dylib={library}");
        }
        return;
    }
    // Cargo の外から起動する実窓試験でも、指定した開発用 Reskia を参照する。
    println!("cargo:rustc-link-arg=-Wl,-rpath,{}", build.display());
    if linux {
        println!("cargo:rustc-cfg=reml_gui_desktop");
        println!(
            "cargo:rerun-if-changed=../compiler/contracts/src/runtime_link_contract/linux_gui.rs"
        );
        for lib in linux_gui::shared_libraries(gpu.is_some()) {
            println!("cargo:rustc-link-lib=dylib={lib}");
        }
        println!("cargo:rustc-link-lib=dylib=m");
        return;
    }
    println!("cargo:rustc-link-lib=dylib=reskia");
    println!("cargo:rustc-link-lib=static=cocoa");
    for framework in [
        "AppKit",
        "QuartzCore",
        "GameController",
        "Foundation",
        "UniformTypeIdentifiers",
    ] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
    println!("cargo:rustc-link-lib=framework=CoreText");
    println!("cargo:rustc-link-lib=framework=CoreFoundation");
}

// 音声と描画の構成を独立させる。SDK を指定した場合は版の不一致を黙認しない。
fn build_audio(manifest: &Path, output: &Path, generator: &str, profile: &str, target: &str) {
    println!("cargo:rustc-check-cfg=cfg(reml_audio)");
    println!("cargo:rerun-if-env-changed=REML_AUDIO_MINIAUDIO_DIR");
    let Some(sdk) = env::var_os("REML_AUDIO_MINIAUDIO_DIR") else {
        return;
    };
    let sdk = PathBuf::from(sdk).canonicalize().expect("miniaudio の場所");
    let native = manifest.join("../libraries/native");
    for path in [
        sdk.join("miniaudio.h"),
        sdk.join("LICENSE"),
        native.join("audio"),
        native.join("libraries/libaudiomix"),
        native.join("libraries/libaudiohost"),
    ] {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    let out = output.join("audio-build");
    let mut config = Command::new("cmake");
    config
        .arg("-S")
        .arg(native.join("audio"))
        .arg("-B")
        .arg(&out)
        .arg("-G")
        .arg(generator)
        .arg("-DBUILD_TESTING=OFF")
        .arg("-DCMAKE_POSITION_INDEPENDENT_CODE=ON")
        .arg(format!("-DCMAKE_BUILD_TYPE={profile}"))
        .arg(format!("-DMINIAUDIO_DIR={}", sdk.display()))
        .arg(format!("-DCMAKE_ARCHIVE_OUTPUT_DIRECTORY={}", out.display()));
    if target.ends_with("apple-darwin") {
        let arch = if target.starts_with("aarch64") { "arm64" } else { "x86_64" };
        config.arg(format!("-DCMAKE_OSX_ARCHITECTURES={arch}"));
    }
    assert!(command_status(&mut config, "音声の構成").success());
    let mut build = Command::new("cmake");
    build.arg("--build").arg(&out).args(["--config", profile]);
    assert!(command_status(&mut build, "音声のビルド").success());
    println!("cargo:rustc-link-search=native={}", out.display());
    if out.join(profile).is_dir() {
        println!("cargo:rustc-link-search=native={}", out.join(profile).display());
    }
    for name in ["audiomix", "audiohost", "audio_miniaudio"] {
        println!("cargo:rustc-link-lib=static={name}");
    }
    println!("cargo:rustc-cfg=reml_audio");
}

fn main() {
    let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let native_dir = manifest_dir.join("native");
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let target = env::var("TARGET").unwrap_or_default();
    println!("cargo:rustc-check-cfg=cfg(reml_native_plugin_host)");
    // compiler/contracts/src/native_plugin.rs のホストトリプルと揃える。
    if matches!(
        target.as_str(),
        "aarch64-apple-darwin"
            | "aarch64-unknown-linux-gnu"
            | "x86_64-unknown-linux-gnu"
            | "x86_64-pc-windows-msvc"
    ) {
        println!("cargo:rustc-cfg=reml_native_plugin_host");
    }
    let native_build = out_dir.join("native-build");
    let profile = cmake_profile();
    let generator = env::var("REML_CMAKE_GENERATOR").unwrap_or_else(|_| "Ninja".to_string());
    build_gui(&manifest_dir, &out_dir, &generator, profile, &target);
    build_audio(&manifest_dir, &out_dir, &generator, profile, &target);

    for path in [
        "CMakeLists.txt",
        "src",
        "src/std_io_exports.c",
        "src/std_path_exports.c",
        "include",
    ] {
        println!("cargo:rerun-if-changed={}", native_dir.join(path).display());
    }
    for variable in [
        "CMAKE_GENERATOR",
        "CMAKE_PREFIX_PATH",
        "CMAKE_TOOLCHAIN_FILE",
        "PCRE2_PREFIX",
        "REML_CMAKE_GENERATOR",
        "VCPKG_ROOT",
        "VCPKG_TARGET_TRIPLET",
    ] {
        println!("cargo:rerun-if-env-changed={variable}");
    }

    let mut configure = Command::new("cmake");
    configure
        .arg("-S")
        .arg(&native_dir)
        .arg("-B")
        .arg(&native_build)
        .arg("-G")
        .arg(&generator)
        .arg(format!("-DCMAKE_BUILD_TYPE={profile}"))
        .arg("-DBUILD_TESTING=OFF")
        .arg("-DREML_RUNTIME_ENABLE_DEV_STUBS=OFF")
        .arg("-DREML_RUNTIME_RUST_EMBEDDED=ON");

    if let Some(toolchain) = env::var_os("CMAKE_TOOLCHAIN_FILE") {
        configure.arg(format!(
            "-DCMAKE_TOOLCHAIN_FILE={}",
            Path::new(&toolchain).display()
        ));
    }
    if let Some(prefix) = env::var_os("CMAKE_PREFIX_PATH") {
        configure.arg(format!(
            "-DCMAKE_PREFIX_PATH={}",
            Path::new(&prefix).display()
        ));
    } else if let Some(prefix) = detected_pcre2_prefix() {
        configure.arg(format!("-DCMAKE_PREFIX_PATH={}", prefix.display()));
    }
    if target.contains("windows-msvc") {
        // Use the MSVC ABI and Clang for C11 atomics and compiler builtins.
        configure.arg("-DCMAKE_C_COMPILER=clang.exe");
        add_windows_vcpkg_config(&mut configure);
    }
    if target.contains("apple-darwin") {
        if target.starts_with("x86_64-") {
            configure.arg("-DCMAKE_OSX_ARCHITECTURES=x86_64");
        } else if target.starts_with("aarch64-") {
            configure.arg("-DCMAKE_OSX_ARCHITECTURES=arm64");
        }
    }

    let status = command_status(&mut configure, "native runtime の CMake configure");
    if !status.success() {
        panic!(
            "native runtime の CMake configure に失敗しました: {} (status={status})",
            native_build.display()
        );
    }

    let status = command_status(
        Command::new("cmake")
            .arg("--build")
            .arg(&native_build)
            .arg("--config")
            .arg(profile)
            .arg("--target")
            .arg("reml_runtime"),
        "native runtime の CMake build",
    );
    if !status.success() {
        panic!(
            "native runtime の CMake build に失敗しました: {} (status={status})",
            native_build.display()
        );
    }

    let runtime_name = if target.contains("windows-msvc") {
        "reml_runtime.lib"
    } else {
        "libreml_runtime.a"
    };
    let runtime_lib = native_build.join(runtime_name);
    if !runtime_lib.exists() {
        panic!("native runtime が見つかりません: {}", runtime_lib.display());
    }

    println!("cargo:rustc-link-search=native={}", native_build.display());
    println!("cargo:rustc-link-lib=static=reml_runtime");
    if target.contains("windows-msvc") {
        emit_windows_pcre2_link_search();
    }

    if target.contains("apple-darwin") {
        // The native archive can also be linked without the Rust task-scope
        // registry (for example by C-only consumers).  ld64.lld otherwise
        // rejects the precise weak-import callback before the null check can
        // provide the intended optional behavior.
        println!("cargo:rustc-link-arg=-Wl,-U,_reml_std_concurrency_task_scope_finish_registered");
        for symbol in [
            "_reml_source_metadata_register_adt",
            "_reml_source_metadata_register_variant",
            "_reml_source_metadata_register_record",
            "_reml_source_metadata_adt",
            "_reml_source_metadata_variant",
            "_reml_source_metadata_record",
            "_reml_source_metadata_unregister",
        ] {
            println!("cargo:rustc-cdylib-link-arg=-Wl,-exported_symbol,{symbol}");
        }
    } else if target.contains("linux") {
        for symbol in [
            "reml_source_metadata_register_adt",
            "reml_source_metadata_register_variant",
            "reml_source_metadata_register_record",
            "reml_source_metadata_adt",
            "reml_source_metadata_variant",
            "reml_source_metadata_record",
            "reml_source_metadata_unregister",
        ] {
            println!("cargo:rustc-cdylib-link-arg=-Wl,--export-dynamic-symbol={symbol}");
        }
    }
}
