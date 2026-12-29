//! `@link` に書いた OS のライブラリが、`reml.toml` の指定なしでリンクされることを公開 CLI で確かめる。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::path::Path;
use std::process::{Command, Output};

fn run(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "aot"])
        .args(["--capability", "ffi", "--capability", "native"])
        .args(arguments)
        .output()
        .expect("Reml のプログラムを実行する")
}

/// Foundation のクラスを名前で探す。フレームワークの関数は直接参照しない。
const FOUNDATION: &str = r#"
struct Version { major: i64, minor: i64, patch: i64 }
@link(framework: "Foundation")
@link(library: "objc")
extern "C" {
  fn objc_getClass(name: std.interop.c.string.CStrView) -> Option<CPtr<u8>>;
  fn sel_registerName(name: std.interop.c.string.CStrView) -> Option<CPtr<u8>>;
  @link_name("objc_msgSend") fn send_id(target: Option<CPtr<u8>>, selector: Option<CPtr<u8>>) -> Option<CPtr<u8>>;
  @link_name("objc_msgSend") fn send_u64(target: Option<CPtr<u8>>, selector: Option<CPtr<u8>>) -> u64;
  @link_name("objc_msgSend") fn send_f64(target: Option<CPtr<u8>>, selector: Option<CPtr<u8>>) -> f64;
  @link_name("objc_msgSend") fn send_version(target: Option<CPtr<u8>>, selector: Option<CPtr<u8>>) -> Version;
}
fn main() -> int = unsafe {
  let info = send_id(objc_getClass(c"NSProcessInfo"), sel_registerName(c"processInfo"))
  if info.is_none() { return 1 }
  if send_u64(info, sel_registerName(c"activeProcessorCount")) == 0 { return 2 }
  if send_f64(info, sel_registerName(c"systemUptime")) <= 0.0 { return 3 }
  if send_version(info, sel_registerName(c"operatingSystemVersion")).major <= 0 { return 4 }
  0
}
"#;

const AUDIO: &str = r#"
@link(framework: "AudioToolbox")
extern "C" { pub fn AudioComponentCount(description: Option<CPtr<u8>>) -> u32; }
"#;

#[test]
fn a_single_file_links_the_frameworks_it_names() {
    let audio =
        format!("{AUDIO}\nfn main() -> int = unsafe {{ let _ = AudioComponentCount(None); 0 }}");
    for optimization in ["0", "2"] {
        for source in [FOUNDATION, &audio] {
            let output = run(&["--optimization", optimization, "-c", source]);
            assert_eq!(output.status.code(), Some(0), "O{optimization}: {output:?}");
        }
    }
}

/// 指定したものだけをリンクし、既定のフレームワークを全部付ける2回目のリンクに進まない。
#[test]
fn only_the_named_frameworks_are_loaded() {
    let work = tempfile::tempdir().expect("作業フォルダを作る");
    let source = work.path().join("main.reml");
    std::fs::write(&source, FOUNDATION).expect("例を書く");
    let kept = work.path().join("kept");
    let output = run(&[
        "--profile",
        "debug",
        "--keep-artifacts",
        kept.to_str().unwrap(),
        source.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let loaded = Command::new("otool")
        .arg("-L")
        .arg(kept.join("program"))
        .output()
        .expect("otool を実行する");
    let loaded = String::from_utf8_lossy(&loaded.stdout);
    assert!(loaded.contains("Foundation.framework"), "{loaded}");
    assert!(loaded.contains("libobjc"), "{loaded}");
    assert!(!loaded.contains("AppKit.framework"), "{loaded}");
}

#[test]
fn a_module_carries_its_links_to_the_program() {
    let project = tempfile::tempdir().expect("作業フォルダを作る");
    let source = project.path().join("src");
    std::fs::create_dir(&source).expect("ソースの置き場所を作る");
    std::fs::write(
        project.path().join("reml.toml"),
        "[package]\nname = \"extern-links\"\nversion = \"0.1.0\"\n\n[build]\nentry = \"src/main.reml\"\n",
    )
    .expect("設定を書く");
    std::fs::write(source.join("sound.reml"), format!("module sound\n{AUDIO}")).expect("例を書く");
    std::fs::write(
        source.join("main.reml"),
        "module main\nuse package.sound as Sound\nfn main() -> int = unsafe { let _ = Sound.AudioComponentCount(None); 0 }\n",
    )
    .expect("例を書く");
    let cache = project.path().join("cache");
    let project = project.path().to_str().unwrap();
    for arguments in [
        vec![project],
        vec!["--cache-dir", cache.to_str().unwrap(), project],
    ] {
        let output = run(&arguments);
        assert_eq!(output.status.code(), Some(0), "{arguments:?}: {output:?}");
    }
}

/// 別の単位に置かれる補助関数、総称関数の実体、直和型の文字列を、分割コンパイルでも参照できる。
#[test]
fn split_builds_share_helpers_between_units() {
    let project = tempfile::tempdir().expect("作業フォルダを作る");
    let source = project.path().join("src");
    std::fs::create_dir(&source).expect("ソースの置き場所を作る");
    std::fs::write(
        project.path().join("reml.toml"),
        "[package]\nname = \"split-units\"\nversion = \"0.1.0\"\n\n[build]\nentry = \"src/main.reml\"\n",
    )
    .expect("設定を書く");
    std::fs::write(
        source.join("parts.reml"),
        r#"module parts
extern "C" fn strcmp(a: CPtr<i8>, b: std.interop.c.string.CStrView) -> i32;
extern "C" fn strerror(code: i32) -> Option<CPtr<i8>>;
pub type Action = | Run(int) | Skip
struct Pair { a: i32, b: i32 }
fn same<T>(value: T) -> T = value
pub fn second() -> int { let pair = Pair { a: 1 as i32, b: 2 as i32 }; same(pair).b as int }
pub fn amount(action: Action) -> int = match action with | .Run(value) -> value | .Skip -> 0
pub fn action(run: bool) -> Action = if run { Run(3) } else { Skip }
pub fn has_message() -> bool = match unsafe strerror(2) with
  | .Some(message) -> unsafe strcmp(message, c"") > 0
  | .None -> false
"#,
    )
    .expect("例を書く");
    std::fs::write(
        source.join("main.reml"),
        "module main\nuse package.parts as Parts\nfn main() -> int = if Parts.has_message() { Parts.second() + Parts.amount(Parts.action(true)) - 5 } else { 1 }\n",
    )
    .expect("例を書く");
    let project = project.path().to_str().unwrap();
    for optimization in ["0", "1", "2"] {
        for cache in [None, Some(tempfile::tempdir().expect("保存先を作る"))] {
            let mut arguments = vec!["--optimization", optimization];
            if let Some(cache) = &cache {
                arguments.extend(["--cache-dir", cache.path().to_str().unwrap()]);
            }
            arguments.push(project);
            let output = run(&arguments);
            assert_eq!(output.status.code(), Some(0), "O{optimization}: {output:?}");
        }
    }
}

const PROGRAM: &str = "@link(framework: \"NAME\")\nextern \"C\" fn labs(value: i64) -> i64;\nextern \"C\" fn abs(value: i32) -> i32;\nfn main() -> int = unsafe CALL(-3) as int - 3\n";

/// 指定だけを変えても、保存済みの実行ファイルを使い回さない。
#[test]
fn changing_only_the_link_rebuilds_the_program() {
    let work = tempfile::tempdir().expect("作業フォルダを作る");
    let source = work.path().join("main.reml");
    let cache = work.path().join("cache");
    let run_with = |name: &str, call: &str| {
        std::fs::write(&source, PROGRAM.replace("NAME", name).replace("CALL", call))
            .expect("例を書く");
        run(&[
            "--cache-dir",
            cache.to_str().unwrap(),
            source.to_str().unwrap(),
        ])
    };
    let output = run_with("Foundation", "labs");
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let output = run_with("RemlMissingFramework", "labs");
    assert_ne!(output.status.code(), Some(0), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("RemlMissingFramework"),
        "{output:?}"
    );
    // 使わない関数の指定は、リンクしない。
    let output = run_with("RemlMissingFramework", "abs");
    assert_eq!(output.status.code(), Some(0), "{output:?}");
}

#[test]
fn an_engine_without_native_linking_points_to_aot() {
    let work = tempfile::tempdir().expect("作業フォルダを作る");
    let source = work.path().join("main.reml");
    std::fs::write(
        &source,
        PROGRAM
            .replace("NAME", "Foundation")
            .replace("CALL", "labs"),
    )
    .expect("例を書く");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--target", "wasm32-unknown-unknown"])
        .args(["--capability", "ffi"])
        .arg(&source)
        .output()
        .expect("Reml のプログラムを実行する");
    assert_ne!(output.status.code(), Some(0), "{output:?}");
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(
        error.contains("execution.engine.unsupported") && error.contains("@link"),
        "{error}"
    );
}
