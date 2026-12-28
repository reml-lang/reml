use super::*;

fn official_packages() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../libraries/packages")
}

fn sound_package() -> PathBuf {
    official_packages().join("reml-sound")
}

const SOUND: &str = include_str!("../../../../libraries/packages/reml-sound/sound.reml");

fn audio_mir(app: &Path, work: &Path, grants: &[&str], expected: i32) -> Result<Vec<u8>> {
    let mut cmd = Command::new(tool("REML", "tools/reml", "reml")?);
    cmd.current_dir(work)
        .args(["run", "--engine", "mir", "--trait-lock", "app.lock.json"])
        .env_remove(reml_contracts::execution::NATIVE_LAUNCH_CAPABILITIES_ENV);
    if app
        .file_stem()
        .is_some_and(|name| name == "demo_performance")
    {
        cmd.args(["--timeout-ms", "180000"]);
    }
    for package in [
        "profile-audio",
        "music",
        "graph",
        "processor",
        "sound",
        "performance",
    ] {
        let types = format!("reml-{package}.traits.json");
        let code = format!("reml-{package}.code.json");
        if work.join(&types).exists() {
            cmd.args(["--trait-artifact", &types]);
        }
        if work.join(&code).exists() {
            cmd.args(["--trait-code-artifact", &code]);
        }
    }
    for grant in grants {
        cmd.args(["--capability", grant]);
    }
    let output = cmd.arg(app).output()?;
    assert_eq!(output.status.code(), Some(expected), "{output:?}");
    Ok(output.stdout)
}

/// 譜面は音声機器と音声対応ランタイムを使わないため、通常の実行でビルドを確かめる。
#[test]
fn score_package_builds_without_audio() -> Result<()> {
    let root = tempfile::tempdir()?;
    let binary = build_with_provider(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/audio/music.reml"),
        &root.path().join("work"),
        &[sound_package().join("music.reml")],
        &[],
        false,
        false,
    )?;
    execute(&mut Command::new(binary))
}

#[test]
#[ignore = "音声対応の公開 CLI と静的ランタイムが必要"]
fn offline_audio_music_and_recording() -> Result<()> {
    let root = tempfile::tempdir()?;
    let dir = root.path();
    let packages = sound_package().canonicalize()?;
    let tones = dir.join(format!("tones{}", env::consts::EXE_SUFFIX));
    execute(
        Command::new("rustc")
            .arg("--edition=2021")
            .arg(packages.join("examples").join("tones.rs"))
            .arg("-o")
            .arg(&tones),
    )?;
    execute(Command::new(&tones).arg(dir.join("sounds")))?;
    for (name, libraries, files) in [
        ("music", &["music"][..], &[][..]),
        ("units", &["music", "graph", "sound"][..], &[][..]),
        ("controls", &["graph", "sound"][..], &[][..]),
        ("chime", &["graph", "sound"][..], &["chime.wav"][..]),
        ("write", &["graph", "sound"][..], &["impulse.wav"][..]),
        ("files", &["sound"][..], &["capture.wav", "retry.wav"][..]),
        ("blocks", &["processor", "sound"][..], &["blocks.wav"][..]),
        (
            "process",
            &["processor", "sound"][..],
            &["out-4.wav", "out-5.wav", "out-6.wav", "down.wav"][..],
        ),
        (
            "performance",
            &["music", "graph", "sound", "performance"][..],
            &["long.wav"][..],
        ),
        ("track", &["sound"][..], &["segment.wav"][..]),
        ("record", &["sound"][..], &["record.wav"][..]),
        (
            "star_tone",
            &["graph", "sound"][..],
            &["attack.wav", "echo.wav"][..],
        ),
        (
            "rhythm",
            &["music", "graph", "sound", "performance"][..],
            &["rhythm.wav", "synth.wav"][..],
        ),
    ] {
        let source = if matches!(name, "rhythm" | "star_tone" | "blocks" | "chime") {
            packages.join(format!("examples/{name}.reml"))
        } else {
            Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/audio/{name}.reml"))
        };
        let app = dir.join(format!("demo_{name}.reml"));
        fs::copy(&source, &app)?;
        let libs: Vec<_> = libraries
            .iter()
            .map(|l| packages.join(format!("{l}.reml")))
            .collect();
        let work = dir.join(name);
        let mut grants = Vec::new();
        if matches!(name, "track" | "rhythm" | "files" | "process") {
            grants.push("io.fs.read");
        }
        if !files.is_empty() {
            grants.push("io.fs.write");
        }
        let binary = build_with_provider(
            &app,
            &work,
            &libs,
            &grants,
            matches!(name, "record" | "files" | "performance"),
            false,
        )?;
        if name == "files" {
            fs::write(work.join("corrupt.wav"), b"corrupt")?;
        }
        if name == "process" {
            fs::write(work.join("empty.wav"), [])?;
        }
        if grants.contains(&"io.fs.read") {
            for file in ["star.wav", "preview.wav", "music.wav"] {
                fs::copy(dir.join("sounds").join(file), work.join(file))?;
            }
        }
        let launch = grants
            .iter()
            .map(|id| format!("{id}@stable"))
            .collect::<Vec<_>>()
            .join(",");
        let output = Command::new(binary)
            .current_dir(&work)
            .env(
                reml_contracts::execution::NATIVE_LAUNCH_CAPABILITIES_ENV,
                launch,
            )
            .output()?;
        assert_eq!(output.status.code(), Some(0), "{name} {output:?}");
        for file in files {
            fs::rename(work.join(file), work.join(format!("aot-{file}")))?;
        }
        let mir = audio_mir(&app, &work, &grants, 0)?;
        assert_eq!(mir, output.stdout, "{name} の通知");
        if name == "files" {
            assert!(!work.join("duplicate.wav").exists());
            assert_eq!(fs::metadata(work.join("capture.wav"))?.len(), 44 + 960 * 2);
            assert_eq!(fs::metadata(work.join("retry.wav"))?.len(), 44 + 480 * 2);
        }
        for file in files {
            let wav = fs::read(work.join(file))?;
            if name == "chime" {
                assert_eq!(wav.len(), 44 + 88800 * 4);
            }
            if name == "write" {
                assert_eq!(wav.len(), 44 + 16 * 2);
                assert_eq!(&wav[44..46], &i16::MAX.to_le_bytes());
            }
            assert!(
                wav.len() > 44 && wav == fs::read(work.join(format!("aot-{file}")))?,
                "{file}"
            );
            if name == "record" {
                assert_eq!(wav[44..], [0; 1920]);
            }
            if name == "performance" {
                assert_eq!(wav.len(), 44 + 1296800 * 4);
            }
            if name == "process" {
                let pcm: Vec<_> = wav[44..]
                    .chunks_exact(2)
                    .map(|p| i16::from_le_bytes([p[0], p[1]]))
                    .collect();
                if *file == "down.wav" {
                    assert_eq!(pcm, [8192, 8192, 4096, 4096, 4096]);
                } else {
                    assert_eq!(pcm, [0, 2048, 4096, 6144, 16384]);
                }
            }
            if name == "blocks" {
                let actual: Vec<_> = wav[44..]
                    .chunks_exact(2)
                    .map(|b| i16::from_le_bytes([b[0], b[1]]))
                    .collect();
                assert_eq!(actual, [0, 0, 8192, -4096, 8192, -4096, 8192, -4096]);
            }
        }
        if name == "rhythm" {
            let starts: Vec<_> = (0..384000)
                .step_by(24000)
                .chain((0..384000).step_by(32000))
                .collect();
            let mut events: Vec<_> = starts
                .iter()
                .flat_map(|&at| [(at, "on"), (at + 5280, "off")])
                .collect();
            events.sort();
            let expected = events
                .iter()
                .map(|(at, kind)| format!("{kind} {at}\n"))
                .collect::<String>();
            assert_eq!(String::from_utf8(mir)?, expected.repeat(2));
        }
    }
    Ok(())
}

#[test]
#[ignore = "音声対応の公開 CLI と静的ランタイムが必要"]
fn offline_audio_mix_and_fixed_updates() -> Result<()> {
    for (name, source) in [
        ("mix", include_str!("../../tests/fixtures/audio/mix.reml")),
        (
            "updates",
            include_str!("../../tests/fixtures/audio/updates.reml"),
        ),
    ] {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path();
        let lib = dir.join("sound.reml");
        fs::write(&lib, SOUND)?;
        let app = dir.join(format!("{name}.reml"));
        fs::write(&app, source)?;
        let work = dir.join("work");
        let binary = build(&app, &work, &[lib])?;
        launch::assert_launch(&binary, name, &[("", 0)]);
        audio_mir(&app, &work, &[], 0)?;
    }
    Ok(())
}

#[test]
#[ignore = "音声対応の公開 CLI と静的ランタイムが必要"]
fn scoped_audio_sessions() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let lib = dir.join("sound.reml");
    let source = SOUND;
    let probe = r#"
// 試験ビルドの末尾だけに追加する。
pub fn check_cleanup() -> int {
  let bad = mono().{ voices: 0 }
  let wrong = mono().{ rate: 1 }
  match offline(bad) with
  | Ok(_) -> 1
  | Err(first) -> match offline(wrong) with
    | Ok(_) -> 2
    | Err(last) -> {
        let failed: Result<int, AudioError> = Err(first)
        let both = finish(failed, Err(last))
        match both with
        | Err(.Both(a, b)) -> if a.code != first.code || b.code != last.code then return 3
        | _ -> return 4
        let passed: Result<int, AudioError> = Ok(42)
        match finish(passed, Err(last)) with
        | Err(.Close(e)) -> if e.code == last.code then 0 else 5
        | _ -> 6
      }
}
"#;
    fs::write(&lib, format!("{source}{probe}"))?;
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/audio");
    for (name, virtual_audio) in [
        ("session", true),
        ("session_denied", false),
        ("capture", true),
    ] {
        let app = fixtures.join(format!("{name}.reml"));
        let work = dir.join(name);
        let binary = build_with_provider(
            &app,
            &work,
            std::slice::from_ref(&lib),
            &[],
            virtual_audio,
            false,
        )?;
        let output = Command::new(binary)
            .current_dir(&work)
            .env_remove(reml_contracts::execution::NATIVE_LAUNCH_CAPABILITIES_ENV)
            .output()?;
        assert_eq!(output.status.code(), Some(0), "{name} {output:?}");
        audio_mir(&app, &work, &[], 0)?;
    }
    Ok(())
}

#[test]
#[ignore = "音声対応の公開 CLI と静的ランタイムが必要"]
fn offline_audio_output() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let lib = dir.join("sound.reml");
    fs::write(&lib, SOUND)?;
    let app = dir.join("output.reml");
    fs::write(&app, include_str!("../../tests/fixtures/audio/output.reml"))?;
    for (name, virtual_audio, expected) in [("virtual", true, 0), ("denied", false, 9)] {
        let work = dir.join(name);
        let binary = build_with_provider(
            &app,
            &work,
            std::slice::from_ref(&lib),
            &[],
            virtual_audio,
            false,
        )?;
        let output = Command::new(&binary)
            .current_dir(dir)
            .env_remove(reml_contracts::execution::NATIVE_LAUNCH_CAPABILITIES_ENV)
            .output()?;
        assert_eq!(output.status.code(), Some(expected), "{output:?}");
        if !virtual_audio {
            assert!(String::from_utf8_lossy(&output.stdout).contains("execution.capability.denied"));
        }
        audio_mir(&app, &work, &[], expected)?;
    }
    Ok(())
}

#[test]
#[ignore = "GUI と音声を有効にした静的ランタイム、公開 AOT ツール、Linux では試験用 Wayland が必要"]
fn virtual_audio_apps() -> Result<()> {
    let root = tempfile::tempdir()?;
    let packages = official_packages();
    let sound = sound_package();
    let sounds = root.path().join("sounds");
    let tones = root
        .path()
        .join(format!("tones{}", env::consts::EXE_SUFFIX));
    execute(
        Command::new("rustc")
            .arg("--edition=2021")
            .arg(sound.join("examples").join("tones.rs"))
            .arg("-o")
            .arg(&tones),
    )?;
    execute(Command::new(&tones).arg(&sounds))?;
    for name in ["wake", "confirm", "stars", "diary", "timbre"] {
        let mut libs = vec![
            packages.join("reml-gui/events.reml"),
            sound.join("sound.reml"),
        ];
        let app = root.path().join(format!("{name}.reml"));
        let mut grants = Vec::new();
        let mut launch = "gui@experimental";
        if name == "wake" {
            fs::write(&app, include_str!("../../tests/fixtures/audio/wake.reml"))?;
        } else {
            if name == "timbre" {
                libs.push(sound.join("graph.reml"));
            } else if name == "diary" {
                grants.push("io.fs.write");
                launch = "gui@experimental,io.fs.write@stable";
            } else {
                grants.push("io.fs.read");
                launch = "gui@experimental,io.fs.read@stable";
            }
            if name == "confirm" {
                libs.push(packages.join("reml-gui/gui.reml"));
            } else {
                libs.push(packages.join("reml-draw/draw.reml"));
                if name == "stars" {
                    libs.push(packages.join("reml-game/game.reml"));
                }
            }
            libs.push(sound.join("sound_ui.reml"));
            if name == "confirm" {
                libs.push(sound.join("sound_view.reml"));
            }
            let source = fs::read_to_string(sound.join(format!("examples/{name}.reml")))?;
            let entry = "fn main() -> int = application(false)";
            assert_eq!(source.matches(entry).count(), 1);
            fs::write(
                &app,
                source.replace(entry, "fn main() -> int = application(true)"),
            )?;
        }
        let work = root.path().join(name);
        // Linux では既存の Wayland 提供元と仮想音声を組み合わせる。
        let virtual_gui = !cfg!(target_os = "linux");
        let binary = build_with_provider(&app, &work, &libs, &grants, true, virtual_gui)?;
        let output = Command::new(&binary)
            .current_dir(&sounds)
            .env(
                reml_contracts::execution::NATIVE_LAUNCH_CAPABILITIES_ENV,
                launch,
            )
            .output()?;
        assert_eq!(output.status.code(), Some(0), "{name} {output:?}");
        if name == "confirm" {
            let original = fs::read_to_string(&app)?;
            for (label, from, to, status) in [
                (
                    "cancel",
                    "[when automatic then Msg.Confirm]",
                    "[Msg.Confirm, Msg.Cancel]",
                    "取消",
                ),
                (
                    "invalid",
                    "Sound.frames(3600)",
                    "Sound.frames(0)",
                    "長さが不正です",
                ),
            ] {
                assert!(original.contains(from));
                let condition = "m.status == \"完了\"";
                assert!(original.contains(condition));
                fs::write(
                    &app,
                    original
                        .replace(from, to)
                        .replace(condition, &format!("m.status == \"{status}\"")),
                )?;
                let case = build_with_provider(
                    &app,
                    &root.path().join(label),
                    &libs,
                    &grants,
                    true,
                    virtual_gui,
                )?;
                let replay = Command::new(case)
                    .current_dir(&sounds)
                    .env(
                        reml_contracts::execution::NATIVE_LAUNCH_CAPABILITIES_ENV,
                        launch,
                    )
                    .output()?;
                assert_eq!(replay.status.code(), Some(0), "{label} {replay:?}");
            }
        }
        if name == "diary" {
            let wav = fs::read(sounds.join("diary.wav"))?;
            assert_eq!(wav.len(), 44 + 240000 * 2);
            assert!(wav[44..].iter().all(|&b| b == 0));
            let retry = Command::new(&binary)
                .current_dir(&sounds)
                .env(
                    reml_contracts::execution::NATIVE_LAUNCH_CAPABILITIES_ENV,
                    launch,
                )
                .output()?;
            assert_eq!(retry.status.code(), Some(0), "{retry:?}");
            assert_eq!(fs::read(sounds.join("diary-1.wav"))?, wav);
        }
    }
    Ok(())
}

const DRAW: &str = include_str!("../../../../libraries/packages/reml-draw/draw.reml");
const FRAME: &str = include_str!("../../tests/fixtures/graphics/draw_frame.reml");

#[test]
#[ignore = "音声用の静的ランタイムと公開 AOT ツールが必要"]
fn offline_audio_memory() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let lib = tmp.path().join("sound.reml");
    fs::write(&lib, SOUND)?;
    let app = tmp.path().join("memory.reml");
    fs::write(&app, include_str!("../../tests/fixtures/audio/memory.reml"))?;
    let binary = build(&app, &tmp.path().join("work"), &[lib])?;
    launch::assert_launch(&binary, "音声のメモリ出力", &[("", 0)]);
    audio_mir(&app, &tmp.path().join("work"), &[], 0)?;
    Ok(())
}

#[test]
#[ignore = "音声用の静的ランタイムと公開 AOT ツールが必要"]
fn offline_audio_pair() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let lib = dir.join("sound.reml");
    fs::write(&lib, SOUND)?;
    let app = dir.join("pair.reml");
    fs::write(&app, include_str!("../../tests/fixtures/audio/pair.reml"))?;
    let binary = build_with_grants(
        &app,
        &dir.join("work"),
        &[lib],
        &["io.fs.read", "io.fs.write"],
    )?;
    let moved = dir.join(format!("moved{}", env::consts::EXE_SUFFIX));
    fs::copy(binary, &moved)?;
    let mut input = b"RIFF(\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0".to_vec();
    input.extend(48000u32.to_le_bytes());
    input.extend(192000u32.to_le_bytes());
    input.extend(b"\x04\0\x10\0data\x04\0\0\0\0\x20\0\xc0");
    fs::write(dir.join("pulse.wav"), input)?;
    for (grants, denied) in [
        ("", Some("io.fs.read")),
        ("io.fs.read@stable", Some("io.fs.write")),
        ("io.fs.read@stable,io.fs.write@stable", None),
    ] {
        let output = Command::new(&moved)
            .current_dir(dir)
            .env(
                reml_contracts::execution::NATIVE_LAUNCH_CAPABILITIES_ENV,
                grants,
            )
            .output()?;
        if let Some(id) = denied {
            assert_eq!(output.status.code(), Some(1), "{output:?}");
            let error = String::from_utf8_lossy(&output.stderr);
            assert!(
                error.contains("execution.capability.denied") && error.contains(id),
                "{id} {output:?}"
            );
        } else {
            assert!(output.status.success(), "{output:?}");
        }
        assert_eq!(dir.join("pair.wav").exists(), denied.is_none());
    }
    let wav = fs::read(dir.join("pair.wav"))?;
    let work = dir.join("work");
    fs::copy(dir.join("pulse.wav"), work.join("pulse.wav"))?;
    audio_mir(&app, &work, &["io.fs.read", "io.fs.write"], 0)?;
    assert_eq!(fs::read(work.join("pair.wav"))?, wav);
    assert_eq!(wav.len(), 44 + 320 * 4);
    for (i, sample) in wav[44..].chunks_exact(4).enumerate() {
        let expected = if i == 63 || i == 127 {
            [0, 32, 0, 192]
        } else {
            [0; 4]
        };
        assert_eq!(sample, expected, "フレーム {i}");
    }
    Ok(())
}

#[test]
#[ignore = "公開 CLI と LLVM が必要"]
fn drawing_geometry() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let draw = tmp.path().join("draw.reml");
    let app = tmp.path().join("geometry.reml");
    fs::write(&draw, DRAW)?;
    fs::write(
        &app,
        include_str!("../../tests/fixtures/graphics/draw.reml"),
    )?;
    let binary = build(&app, &tmp.path().join("work"), &[draw])?;
    launch::assert_launch(&binary, "図形と色", &[("gui@experimental", 42)]);
    Ok(())
}

fn frame_test(renderer: &str) -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let draw = tmp.path().join("draw.reml");
    let app = tmp.path().join("frame.reml");
    let marker = "  for command in commands {";
    assert_eq!(DRAW.matches(marker).count(), 1);
    // 一括版では引数をすべて評価するが、不正な文字命令の後の青い矩形は実行しない。
    fs::write(
        &draw,
        DRAW.replace(
            marker,
            r#"  var step = 0
  for command in commands {
    step += 1
    match command with
    | .Fill(r, c) -> {
        if argb(c) == 0xFF0000FF then panic("失敗後の命令を実行")
        if r.width == 320 { assert(step == 1) }
        if argb(c) == 0xFF008471 { assert(step == 2) }
        if argb(c) == 0xFFFFD630 { assert(step == 3) }
      }
    | .Text(p, label, size, color) -> {
        if size == 0 { assert(step == 2) }
        if size == 18 { assert(step == 4) }
        if size == 14 { assert(step == 5) }
      }
    | .Image(_) -> ()"#,
        )
        .replace(
            "commands: List<DrawCommand>) -> Result<(), GuiError> !{gui, write}",
            "commands: List<DrawCommand>) -> Result<(), GuiError> !{gui, write, panic}",
        ),
    )?;
    let call = "exercise(win, GuiRenderer.Cpu)";
    assert_eq!(FRAME.matches(call).count(), 1);
    let source = FRAME.replace(call, &format!("exercise(win, GuiRenderer.{renderer})"));
    fs::write(&app, source)?;
    let binary = build(&app, &tmp.path().join("work"), &[draw])?;
    launch::assert_launch(&binary, renderer, &[("", 43), ("gui@experimental", 0)]);
    Ok(())
}

#[test]
#[ignore = "CPU 描画対応の実窓が必要"]
fn drawing_cpu() -> Result<()> {
    frame_test("Cpu")
}

#[test]
#[ignore = "GPU 描画対応の実窓が必要"]
fn drawing_gpu() -> Result<()> {
    frame_test("Gpu")
}
#[test]
#[ignore = "system 提供元の窓生成と描画が必要"]
fn cleanup_after_errors() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let gui = tmp.path().join("gui.reml");
    let app = tmp.path().join("failures.reml");
    let cleanup = "  let cleanup = Low.close(app)";
    assert_eq!(GUI.matches(cleanup).count(), 1);
    fs::write(
        &gui,
        GUI.replace(
            cleanup,
            r#"  let cleanup = Low.close(app)
  match cleanup with
  | Ok(_) -> ()
  | Err(_) -> panic("資源の解放に失敗")"#,
        ) + r#"
pub fn check_errors(first: GuiError, second: GuiError) -> bool {
  let primary = match finish(Err(first), Err(second)) with
    | Err(e) -> e.code == first.code
    | Ok(_) -> false
  let secondary = match finish(Ok(()), Err(second)) with
    | Err(e) -> e.code == second.code
    | Ok(_) -> false
  primary && secondary
}
"#,
    )?;
    fs::write(
        &app,
        r#"module Failures
use package(GuiProfile).profile.gui as Low
use package(Gui).gui as Gui
use package(Gui).gui.{Button, Column, View}

type Msg = More | Less
fn update(n: int, msg: Msg) -> int = n
fn view(n: int) -> View<Msg> = Column([
  Button("追加", on_press: .More, key: 7),
  Button("別の追加", on_press: .More, key: 7),
])
fn cancel(n: int) -> bool = false
fn attempt(width: int) -> Result<(), GuiError> =
  Gui.start("試験", (width, 140), 1, update, view, "dev.reml.test", GuiRenderer.Cpu, cancel)
fn main() -> int {
  let first = match attempt(0) with
    | Err(e) -> e
    | Ok(_) -> return 11
  if first.code != "profile.gui.invalid_options" then return 12
  let second = match attempt(200) with
    | Err(e) -> e
    | Ok(_) -> return 13
  if second.code != "profile.gui.duplicate_key" then return 14
  if Gui.check_errors(first, second) then 0 else 15
}
"#,
    )?;
    let binary = build(&app, &tmp.path().join("work"), &[gui])?;
    launch::assert_launch(&binary, "失敗時の後始末", &[("gui@experimental", 0)]);
    Ok(())
}
#[test]
#[ignore = "外部 CLI と system 提供元を組み込んだランタイムが必要"]
fn package_calls() -> Result<()> {
    for (name, library, consumer) in [
        (
            "borrow",
            r#"fn open(app: &write Application, w: WindowOptions) -> Result<Window, GuiError> = Low.window(app, w)
pub fn create() -> Result<(), GuiError> {
  let options: ApplicationOptions = { identifier: "dev.reml.probe", display_name: "試験", background: false }
  var app = try Low.application(options)
  let opts: WindowOptions = { title: "試験", width: 320, height: 180, visible: false }
  let w = open(app, opts)
  try Low.close(app)
  match w with
  | Ok(_) -> Ok(())
  | Err(e) -> Err(e)
}"#,
            r#"fn main() -> int = match Gui.create() with
  | Ok(_) -> 42
  | Err(_) -> 1"#,
        ),
        (
            "model",
            r#"pub fn run<M>(initial: M) -> M = initial"#,
            r#"fn main() -> int = Gui.run(42)"#,
        ),
        (
            "message",
            r#"pub fn run<M, Msg>(initial: M, msg: Msg, update: (M, Msg) -> M) -> M = update(initial, msg)"#,
            r#"type Msg = More | Less
fn update(n: int, msg: Msg) -> int = match msg with
  | .More -> n + 1
  | .Less -> n - 1
fn main() -> int = Gui.run(41, Msg.More, update)"#,
        ),
        (
            "default",
            r#"pub fn run<M>(initial: M, extra: int = 2) -> int = extra"#,
            r#"fn main() -> int = 40 + Gui.run(initial: 42)"#,
        ),
        (
            "canvas",
            r#"pub fn paint(canvas: &write Canvas, rect: PaintRect) -> Result<(), GuiError> !{gui, write} = Low.fill(canvas, rect)"#,
            r#"fn draw(canvas: &write Canvas, rect: PaintRect) -> Result<(), GuiError> !{gui, write} = Gui.paint(canvas, rect)
fn main() -> int = 42"#,
        ),
        (
            "run",
            r#"pub fn run<M>(initial: M, label: (M) -> string) -> int {
  let options: ApplicationOptions = { identifier: "dev.reml.probe", display_name: label(initial), background: false }
  match Low.application(options) with
  | Err(_) -> 43
  | Ok(opened) -> {
      var app = opened
      match Low.close(app) with
      | Ok(_) -> 42
      | Err(_) -> 1
    }
}"#,
            r#"fn title(n: int) -> string = "GUI {n}"
fn main() -> int = Gui.run(1, title)"#,
        ),
        (
            "view",
            r#"pub type View<M> = { key: int, label: string, action: Option<M>, enabled: bool }
pub fn button<M>(label: string, on_press: M, enabled: bool = true) -> View<M> =
  { key: 0, label, action: Some(on_press), enabled }
pub fn run<Model, Msg>(initial: Model, update: (Model, Msg) -> Model, view: (Model) -> List<View<Msg>>) -> Model {
  var model = initial
  for item in view(model) {
    if let Some(msg) = item.action {
      if item.enabled { model = update(model, msg) }
    }
  }
  model
}"#,
            r#"use package(Gui).gui.{View, button}
type Msg = More | Less
fn update(n: int, msg: Msg) -> int = match msg with
  | .More -> n + 1
  | .Less -> n - 1
fn view(n: int) -> List<View<Msg>> = [
  button("増やす", on_press: .More),
  button("減らす", on_press: .Less, enabled: false)
]
fn main() -> int = Gui.run(initial: 41, update: update, view: view)"#,
        ),
    ] {
        let tmp = tempfile::tempdir()?;
        let gui = tmp.path().join("gui.reml");
        let app = tmp.path().join("app.reml");
        fs::write(
            &gui,
            format!("module gui\nuse package(GuiProfile).profile.gui as Low\n{library}\n"),
        )?;
        fs::write(&app, format!("module app\nuse package(GuiProfile).profile.gui as Low\nuse package(Gui).gui as Gui\n{consumer}\n"))?;
        let binary = build(&app, &tmp.path().join("work"), &[gui])?;
        launch::assert_launch(&binary, name, &[("gui@experimental", 42)]);
    }
    Ok(())
}

#[path = "../../tests/profile_gpu_gui/launch.rs"]
mod launch;

const GUI: &str = include_str!("../../../../libraries/packages/reml-gui/gui.reml");
const TICKETS: &str = include_str!("../../../../tests/examples/gui/tickets_high.reml");

#[test]
#[ignore = "実窓とツリー ABI が必要"]
fn editable_rows() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let gui = tmp.path().join("gui.reml");
    let app = tmp.path().join("notes.reml");
    let receive = "  loop {\n    let event = try Low.receive(events, -1)";
    let redraw = "          items = view(model)\n          try present(win, items)";
    assert_eq!(GUI.matches(receive).count(), 1);
    assert_eq!(GUI.matches(redraw).count(), 1);
    // IME の確定本文を一度だけ配送した後、同じ実窓で追加、絞り込み、並べ替え、削除を行う。
    fs::write(
        &gui,
        GUI.replace(
            receive,
            r#"  var steps = 0
  assert(try Low.activate(win, 100001))
  loop {
    let incoming = try Low.receive(events, 1000)
    if incoming.kind == GuiMessageKind.Empty then panic("操作が届かない {steps}")
    let event: GuiMessage = if steps == 0 && incoming.kind == GuiMessageKind.Activated then
      incoming.{ kind: GuiMessageKind.Edited, code: 4, characters: "変更" }
      else incoming"#,
        )
        .replace(
            redraw,
            r#"        items = view(model)
        try present(win, items)
        steps += 1
        let tree = controls(items)
        if steps <= 5 { assert(has(tree, 4, "変更")) }
        if steps == 1 { assert(try Low.activate(win, 100001)) }
        if steps == 2 { assert(has(tree, 18, "") && (try Low.activate(win, 100003))) }
        if steps == 3 { assert(!has(tree, 18, "") && (try Low.activate(win, 100003))) }
        if steps == 4 { assert(has(tree, 18, "") && (try Low.activate(win, 100002))) }
        if steps == 5 { assert(try Low.activate(win, 5)) }
        if steps == 6 {
          assert(!has(tree, 4, "変更"))
          try Low.request_close(win)
        }"#,
        ) + r#"
fn has(tree: List<GuiNode>, key: int, label: string) -> bool {
  for item in tree {
    if item.kind == 7 && item.key == key && item.label == label then return true
  }
  false
}
"#,
    )?;
    fs::write(
        &app,
        include_str!("../../../../tests/examples/gui/notes.reml"),
    )?;
    let binary = build(&app, &tmp.path().join("work"), &[gui])?;
    launch::assert_launch(&binary, "メモ", &[("gui@experimental", 0)]);
    Ok(())
}

#[test]
#[ignore = "画像とカスタム描画に対応した実窓が必要"]
fn image_and_canvas() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let gui = tmp.path().join("gui.reml");
    let draw = tmp.path().join("draw.reml");
    let app = tmp.path().join("layers.reml");
    let initial = "  try present(win, items)\n  loop {";
    let redraw = "          items = view(model)\n          try present(win, items)";
    assert_eq!(GUI.matches(initial).count(), 1);
    assert_eq!(GUI.matches(redraw).count(), 1);
    fs::write(&draw, DRAW)?;
    fs::write(
        &gui,
        GUI.replace(
            initial,
            r#"  try present(win, items)
  var steps = 0
  assert(try Low.activate(win, 21))
  loop {"#,
        )
        .replace(
            redraw,
            r#"        items = view(model)
        try present(win, items)
        steps += 1
        if steps < 10 {
          assert(try Low.activate(win, 21))
        } else if steps == 10 {
          assert(try Low.activate(win, 20))
        } else {
          assert(steps == 11)
          try Low.request_close(win)
        }"#,
        ),
    )?;
    fs::write(
        &app,
        include_str!("../../../../tests/examples/gui/layers.reml"),
    )?;
    let binary = build(&app, &tmp.path().join("work"), &[draw, gui])?;
    launch::assert_launch(&binary, "重ね描画", &[("", 43), ("gui@experimental", 0)]);
    Ok(())
}

// 移設試験では同梱物をそろえてから別のディレクトリで起動する。
fn launch_or_stage(binary: &Path, name: &str, title: &str) -> Result<()> {
    if let Some(directory) = env::var_os("REML_HIGH_SMOKE_DIR") {
        let destination = Path::new(&directory).join(name);
        let mut output = fs::File::create_new(&destination)?;
        std::io::copy(&mut fs::File::open(binary)?, &mut output)?;
        output.set_permissions(fs::metadata(binary)?.permissions())?;
        println!("移設試験用の実行物 {}", destination.display());
    } else {
        launch::assert_launch(binary, title, &[("", 43), ("gui@experimental", 0)]);
    }
    Ok(())
}

#[test]
#[ignore = "実窓と表示通知が必要"]
fn timing_high() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let game = tmp.path().join("game.reml");
    let draw = tmp.path().join("draw.reml");
    let app = tmp.path().join("timing_high.reml");
    let source = include_str!("../../../../libraries/packages/reml-game/game.reml");
    let example = include_str!("../../../../tests/examples/gui/timing_high.reml");
    let replay = include_str!("../../tests/fixtures/graphics/timing_replay.reml");
    let shown = "      shown = Some(current)";
    let main = "fn main() -> int =";
    assert_eq!(source.matches(shown).count(), 1);
    assert_eq!(example.matches(main).count(), 1);
    fs::write(&draw, DRAW)?;
    fs::write(&game, source.replace(shown, &format!("{shown}\n      try Low.request_close(win)"))
        + "\npub fn test_input<A>(actions: List<Binding<A>>, tick: GameTick) -> Input<A> = input(actions, tick)\n")?;
    fs::write(
        &app,
        example.replace(main, &format!("{main}\n  if !replay() then 12 else")) + "\n" + replay,
    )?;
    let binary = build(&app, &tmp.path().join("work"), &[draw, game])?;
    launch_or_stage(&binary, "timing_high", "タイミング")
}

// 立体の作例を開き、10回提示した後に閉じる。
#[test]
#[ignore = "GPU 描画対応の実窓が必要"]
fn scenes() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let packages = official_packages();
    let draw = packages.join("reml-draw/draw.reml");
    let scene = packages.join("reml-3d/scene3d.reml");
    let source = include_str!("../../../../libraries/packages/reml-game/game.reml");
    let shown = "      shown = Some(current)";
    let start = "  var shown = unseen(initial)";
    assert_eq!(source.matches(shown).count(), 1);
    assert_eq!(source.matches(start).count(), 1);
    let game = tmp.path().join("game.reml");
    let close = "      count += 1\n      if count == 10 { try Low.request_close(win) }";
    fs::write(
        &game,
        source
            .replace(start, &format!("{start}\n  var count = 0"))
            .replace(shown, &format!("{shown}\n{close}")),
    )?;
    let path = root.join("tests/examples/gui/model.gltf").canonicalize()?;
    for name in ["triangle", "torus", "solar", "model"] {
        let app = tmp.path().join(format!("{name}.reml"));
        let example = fs::read_to_string(root.join(format!("tests/examples/gui/{name}.reml")))?;
        let reads = name == "model";
        assert_eq!(example.contains("read(\"model.gltf\")"), reads);
        fs::write(
            &app,
            example.replace("read(\"model.gltf\")", &format!("read({path:?})")),
        )?;
        let grants: &[&str] = if reads { &["io.fs.read"] } else { &[] };
        let libraries = [draw.clone(), scene.clone(), game.clone()];
        let binary = build_with_grants(&app, &tmp.path().join(name), &libraries, grants)?;
        let launch = if reads {
            "gui@experimental,io.fs.read@stable"
        } else {
            "gui@experimental"
        };
        launch::assert_launch(&binary, name, &[(launch, 0)]);
    }
    Ok(())
}

#[test]
#[ignore = "二つの実窓が必要"]
fn typed_events() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let events = tmp.path().join("events.reml");
    let app = tmp.path().join("windows.reml");
    fs::write(
        &events,
        include_str!("../../../../libraries/packages/reml-gui/events.reml"),
    )?;
    fs::write(
        &app,
        include_str!("../../tests/fixtures/graphics/events.reml"),
    )?;
    let binary = build(&app, &tmp.path().join("work"), &[events])?;
    launch::assert_launch(&binary, "二窓の通知", &[("", 43), ("gui@experimental", 0)]);
    Ok(())
}

#[test]
#[ignore = "公開フロントエンドが必要"]
fn invalid_notifications_and_arguments() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let work = tmp.path();
    let profile = work.join("profile.reml");
    let events = work.join("events.reml");
    let app = work.join("app.reml");
    fs::write(&profile, "module Profile.Gui\n")?;
    fs::write(
        &events,
        include_str!("../../../../libraries/packages/reml-gui/events.reml"),
    )?;
    let mut packages = Packages::default();
    packages.add(work, "GuiProfile", "reml-profile-gui", &profile)?;
    packages.add(work, "Events", "reml-events", &events)?;
    for (expression, expected) in [
        (
            "fn bad() -> Events.Notice = .UnknownNotice",
            "type.constructor.context_required",
        ),
        ("fn bad() -> Events.Notice = .KeyDown(42)", "type.mismatch"),
        (
            "fn bad(e: Events.Notice) -> int = match e with\n  | .End -> 1",
            "pattern.exhaustiveness.missing",
        ),
        (
            "fn bad(e: Events.Notice) -> int = e.code",
            "language.scope.unresolved_ident",
        ),
        (
            "fn bad(e: GuiMessage) = Events.decode(other: e)",
            "call.named_arg.unknown",
        ),
        (
            "fn bad(e: GuiMessage) = Events.decode(e: e, e: e)",
            "call.named_arg.duplicate",
        ),
    ] {
        fs::write(&app, format!("module app\nuse package(GuiProfile).profile.gui as Low\nuse package(Events).events as Events\n{expression}\n"))?;
        let mut command =
            Command::new(tool("REML_FRONTEND", "compiler/frontend", "reml_frontend")?);
        packages.resolve(work, identity("app", &app)?, &mut command)?;
        let output = command.current_dir(work).arg(&app).output()?;
        assert!(!output.status.success(), "{expression}");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout)?;
        assert!(
            report["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .any(|d| d["code"] == expected),
            "{expression} {}",
            report["diagnostics"]
        );
    }
    Ok(())
}

#[test]
#[ignore = "公開 CLI と LLVM が必要"]
fn evaluated_defaults() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let gui = tmp.path().join("gui.reml");
    let app = tmp.path().join("app.reml");
    fs::write(
        &gui,
        "module gui\npub fn total(n: int, extra: int = n + 2) -> int = n + extra\n",
    )?;
    fs::write(
        &app,
        r#"module app
use package(Gui).gui as Gui
fn mark(n: int) -> int {
  let _ = std.io.println("実引数")
  n
}
fn local(n: int, extra: int = n + 2) -> int = n + extra
fn main() -> int {
  if local(mark(20)) != 42 then return 1
  if Gui.total(n: mark(20)) != 42 then return 2
  Gui.total(extra: 10, n: 32)
}
"#,
    )?;
    let program = build(&app, &tmp.path().join("work"), &[gui])?;
    let output = Command::new(program)
        .env("REML_LAUNCH_CAPABILITIES", "gui@experimental")
        .output()?;
    assert_eq!(output.status.code(), Some(42));
    assert_eq!(
        String::from_utf8(output.stdout)?
            .lines()
            .collect::<Vec<_>>(),
        ["実引数", "実引数"]
    );
    Ok(())
}

fn automated() -> String {
    let initial = "  try present(win, items)\n  loop {";
    let update = "          items = view(model)\n          try present(win, items)";
    let close = "        let _ = try Events.reply(win, request, allow_close)";
    for marker in [initial, update, close] {
        assert_eq!(GUI.matches(marker).count(), 1, "{marker}");
    }
    GUI.replace(
        initial,
        r#"  try present(win, items)
  var steps = 0
  var closes = 0
  assert(screen(controls(items), 1, 800))
  assert(!(try Low.activate(win, 2)))
  assert(try Low.activate(win, 3))
  // この時点では旧画面。操作表を交換した後に遅れて更新してはいけない。
  assert(try Low.activate(win, 3))
  loop {"#,
    )
    .replace(
        update,
        r#"        items = view(model)
        try present(win, items)
        steps += 1
        if steps == 1 { assert(screen(controls(items), 2, 1600)) }
        if steps == 2 { assert(screen(controls(items), 3, 2400)) }
        if steps < 3 {
          assert(try Low.activate(win, 3))
        } else if steps == 3 {
          assert(screen(controls(items), 4, 2800))
          for i in 0..3 { let _ = try Low.redraw(win) }
          assert(!(try Low.activate(win, 3)))
          assert(try Low.activate(win, 2))
        } else {
          assert(steps == 4 && screen(controls(items), 3, 2400))
          try Low.request_close(win)
        }"#,
    )
    .replace(
        close,
        r#"      assert(steps == 4)
      closes += 1
      if closes == 1 {
        let _ = try Events.reply(win, request, false)
        assert(!(try Events.reply(win, request, true)))
        try Low.request_close(win)
      } else {
        assert(closes == 2 && allow_close)
        assert(try Events.reply(win, request, allow_close))
      }"#,
    ) + r#"
fn screen(items: List<GuiNode>, n: int, price: int) -> bool {
  var row = 0
  for item in items {
    if item.kind > 1 then continue
    row += 1
    if item.key != row || (item.kind == 1) != (row == 2 || row == 3) then return false
    if row == 1 && item.label != "星の劇場　{n}枚　合計 {price} 円" then return false
    if row == 2 && (item.label != "減らす" || item.enabled != (n > 1)) then return false
    if row == 3 && (item.label != "増やす" || item.enabled != (n < 4)) then return false
    if row == 4 && item.label != "4枚目は半額です" then return false
  }
  row == (if n == 4 then 4 else 3)
}
"#
}

#[test]
#[ignore = "実窓と共通部品を組み込んだランタイムが必要"]
fn tickets_high() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let gui = tmp.path().join("gui.reml");
    let app = tmp.path().join("tickets_high.reml");
    fs::write(&gui, automated())?;
    fs::write(&app, TICKETS)?;
    let binary = build(&app, &tmp.path().join("work"), &[gui])?;
    launch_or_stage(&binary, "tickets_high", "星の劇場")?;
    // AT-SPI と Orca には入力注入のない手動版を同じランタイムで渡す。
    if let Some(out) = env::var_os("REML_HIGH_MANUAL") {
        let gui = tmp.path().join("gui.reml");
        fs::write(&gui, GUI)?;
        let binary = build(&app, Path::new(&out), &[gui])?;
        println!("手動版 {}", binary.display());
    }
    Ok(())
}

// OS の SDK がない CI でも、実際のパッケージ解決と公開 API の型検査を通す。
#[test]
#[ignore = "公開フロントエンドが必要"]
fn sound_gui_profile_matrix() -> Result<()> {
    let packages = official_packages();
    let sound = sound_package();
    for (audio, gui) in [(false, false), (true, false), (false, true), (true, true)] {
        let root = tempfile::tempdir()?;
        let work = root.path().canonicalize()?;
        let mut libs = vec![sound.join("music.reml")];
        if audio {
            libs.push(sound.join("sound.reml"));
        }
        if gui {
            libs.push(packages.join("reml-gui/gui.reml"));
        }
        if audio && gui {
            libs.push(sound.join("sound_ui.reml"));
            libs.push(sound.join("sound_view.reml"));
        }
        let (set, needs_gui) = prepare_packages(&work, &libs, true, true)?;
        assert_eq!(needs_gui, gui);
        for (enabled, alias, source) in [
            (audio, "AudioProfile", "use package(AudioProfile).profile.audio as A\nfn position(s: &AudioSession) -> Result<int, AudioError> = A.next_frame(s)"),
            (gui, "GuiProfile", "use package(GuiProfile).profile.gui as G\nfn key(w: &Window) -> Result<WindowKey, GuiError> = G.window_key(w)"),
        ] {
            assert_eq!(set.imports.iter().any(|e| e.import_alias == alias), enabled);
            let app = work.join("main.reml");
            fs::write(&app, format!("{source}\nfn main() -> int = 0\n"))?;
            let mut cmd = Command::new(tool("REML_FRONTEND", "compiler/frontend", "reml_frontend")?);
            cmd.current_dir(&work).args(["--output", "json"]);
            set.resolve(&work, identity("app", &app)?, &mut cmd)?;
            let result = cmd.arg(&app).output()?;
            let report: serde_json::Value = serde_json::from_slice(&result.stdout)?;
            let issues = report["diagnostics"].as_array().unwrap();
            assert_eq!(result.status.success(), enabled, "{alias} {issues:?}");
            if !enabled {
                assert_eq!(issues[0]["code"], "profile.artifact.required");
                eprintln!("{alias} 無効時の診断 {}", issues[0]["code"]);
            }
        }
    }
    Ok(())
}
