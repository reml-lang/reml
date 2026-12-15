use std::env;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

// 実行エンジンの試験と CLI の最終リンクで同じ引数を使用する。
fn link_arg(argument: impl std::fmt::Display) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let index = NEXT.fetch_add(1, Ordering::Relaxed);
    println!("cargo:link_arg_{index:06}={argument}");
    println!("cargo:rustc-link-arg={argument}");
}

fn output(command: &mut Command, label: &str) -> String {
    let result = command
        .output()
        .unwrap_or_else(|error| panic!("failed to start {label}: {error}"));
    assert!(
        result.status.success(),
        "{label} failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout)
        .unwrap_or_else(|error| panic!("{label} emitted non UTF-8: {error}"))
        .trim()
        .to_string()
}

fn emit_llvm_link_flags(flags: &str) {
    let mut values = flags.split_whitespace();
    while let Some(value) = values.next() {
        if cfg!(target_os = "windows") && value.eq_ignore_ascii_case("libxml2s.lib") {
            continue;
        }
        if let Some(path) = value
            .strip_prefix("-LIBPATH:")
            .or_else(|| value.strip_prefix("/LIBPATH:"))
        {
            println!("cargo:rustc-link-search=native={path}");
        } else if value.to_ascii_lowercase().ends_with(".lib") {
            link_arg(value);
        } else if let Some(path) = value.strip_prefix("-L") {
            println!("cargo:rustc-link-search=native={path}");
        } else if let Some(library) = value.strip_prefix("-l") {
            println!("cargo:rustc-link-lib={library}");
        } else if value == "-framework" {
            if let Some(framework) = values.next() {
                println!("cargo:rustc-link-lib=framework={framework}");
            }
        } else if value.starts_with("-Wl,") {
            link_arg(value);
        }
    }
}

fn main() {
    println!("cargo:rustc-check-cfg=cfg(reml_audio)");
    println!("cargo:rerun-if-env-changed=REML_AUDIO_MINIAUDIO_DIR");
    if std::env::var_os("REML_AUDIO_MINIAUDIO_DIR").is_some() {
        println!("cargo:rustc-cfg=reml_audio");
    }
    // GUI 付き開発用 CLI 自身もランタイムの共有ライブラリをロードする。
    println!("cargo:rerun-if-env-changed=REML_GUI_RESKIA_BUILD_DIR");
    println!("cargo:rerun-if-env-changed=REML_GUI_ACCESSKIT_DIR");
    if env::var("TARGET").as_deref() == Ok("aarch64-apple-darwin") {
        if let Some(reskia) = env::var_os("REML_GUI_RESKIA_BUILD_DIR") {
            let mut dirs = vec![PathBuf::from(reskia)];
            if let Some(sdk) = env::var_os("REML_GUI_ACCESSKIT_DIR") {
                dirs.push(PathBuf::from(sdk).join("lib/macos/arm64/shared"));
            }
            for dir in dirs {
                let path = dir.canonicalize().expect("GUI 共有ライブラリの検索先");
                link_arg(format_args!("-Wl,-rpath,{}", path.display()));
            }
        }
    }
    println!("cargo:rerun-if-changed=src/orc_bridge.cpp");
    println!("cargo:rerun-if-changed=src/engines/pcre2_version.c");
    println!("cargo:rerun-if-env-changed=LLVM_CONFIG");
    println!("cargo:rerun-if-env-changed=LLVM_LIB");
    println!("cargo:rerun-if-env-changed=PCRE2_PREFIX");
    if env::var_os("CARGO_FEATURE_ORC_JIT").is_none() {
        return;
    }

    let llvm_config = env::var("LLVM_CONFIG").unwrap_or_else(|_| "llvm-config".into());
    let version = output(
        Command::new(&llvm_config).arg("--version"),
        "llvm-config --version",
    );
    assert!(
        version.starts_with("19."),
        "orc-jit requires LLVM 19.1+; found {version}"
    );
    let minor = version
        .split('.')
        .nth(1)
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(0);
    assert!(minor >= 1, "orc-jit requires LLVM 19.1+; found {version}");

    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let target = env::var("TARGET").unwrap_or_default();

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let windows = target.contains("windows");
    let object = out_dir.join(if windows {
        "orc_bridge.obj"
    } else {
        "orc_bridge.o"
    });
    let archive = out_dir.join(if windows {
        "reml_orc_bridge.lib"
    } else {
        "libreml_orc_bridge.a"
    });
    let cxxflags = output(
        Command::new(&llvm_config).arg("--cxxflags"),
        "llvm-config --cxxflags",
    );
    let clang = env::var("CXX").unwrap_or_else(|_| {
        if windows {
            "clang-cl".into()
        } else {
            "clang++".into()
        }
    });
    let mut compile = Command::new(clang);
    compile.args(cxxflags.split_whitespace());
    if windows {
        compile.arg("/c");
    } else {
        compile.args(["-fPIC", "-c"]);
    }
    if cfg!(target_os = "macos") {
        let sdk = output(
            Command::new("xcrun").arg("--show-sdk-path"),
            "xcrun SDK lookup",
        );
        compile.arg("-isysroot").arg(sdk);
    }
    compile.arg(manifest.join("src/orc_bridge.cpp"));
    if windows {
        compile.arg(format!("/Fo{}", object.display()));
    } else {
        compile.arg("-o").arg(&object);
    }
    let status = compile.status().expect("failed to start clang++");
    assert!(status.success(), "failed to compile ORC bridge");
    let status = if windows {
        Command::new(env::var("LLVM_LIB").unwrap_or_else(|_| "llvm-lib".into()))
            .arg(format!("/OUT:{}", archive.display()))
            .arg(&object)
            .status()
            .expect("failed to start llvm-lib")
    } else {
        Command::new("ar")
            .args(["crus"])
            .arg(&archive)
            .arg(&object)
            .status()
            .expect("failed to start ar")
    };
    assert!(status.success(), "failed to archive ORC bridge");

    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=static=reml_orc_bridge");
    let llvm_flags = output(
        Command::new(&llvm_config).args([
            "--ldflags",
            "--system-libs",
            "--libs",
            "orcjit",
            "native",
            "core",
            "executionengine",
            "jitlink",
        ]),
        "llvm-config link flags",
    );
    emit_llvm_link_flags(&llvm_flags);
    if windows {
        // The official LLVM 19 MSVC archive includes rpmalloc overrides while
        // Rust uses the Universal CRT. Keep the host CRT definitions.
        link_arg("/FORCE:MULTIPLE");
        if let Some(root) = env::var_os("VCPKG_ROOT") {
            let library_dir = PathBuf::from(root).join("installed/x64-windows/lib");
            println!("cargo:rustc-link-search=native={}", library_dir.display());
            // Keep this after the force-loaded native archive: link.exe scans
            // archive members in command-line order.
            link_arg(library_dir.join("pcre2-8.lib").display());
        } else {
            link_arg("pcre2-8.lib");
        }
        for library in [
            "psapi", "shell32", "ole32", "uuid", "advapi32", "ws2_32", "ntdll",
        ] {
            println!("cargo:rustc-link-lib=dylib={library}");
        }
    } else if cfg!(target_os = "macos") {
        link_arg("-Wl,-export_dynamic");
        println!("cargo:rustc-link-lib=framework=CoreFoundation");
        println!("cargo:rustc-link-lib=framework=CoreServices");
        println!("cargo:rustc-link-lib=dylib=c++");
        if let Some(prefix) = env::var_os("PCRE2_PREFIX").filter(|value| !value.is_empty()) {
            let library_dir = PathBuf::from(prefix).join("lib");
            println!("cargo:rustc-link-search=native={}", library_dir.display());
        }
        link_arg("-lpcre2-8");
    } else if cfg!(target_os = "linux") {
        link_arg("-Wl,--export-dynamic");
        println!("cargo:rustc-link-lib=dylib=stdc++");
        println!("cargo:rustc-link-lib=dylib=pcre2-8");
    } else {
        panic!("orc-jit is supported only on macOS, Linux, and Windows");
    }
}
