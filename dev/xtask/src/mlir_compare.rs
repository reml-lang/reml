//! 同じソースから生成した AOT の比較。実行結果を保存して再判定できる。
mod abi;
mod measure;
mod reject;
mod routes;
mod ssa;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    env,
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const PASSES: &str =
    "canonicalize,sroa,mem2reg,canonicalize,cse,sccp,loop-invariant-code-motion,canonicalize,cse";
const LANES: [&str; 3] = ["direct", "conversion", "passes"];
const SMOKE: [&str; 5] = [
    "branch_call",
    "loop_panic_defer",
    "loop_match_list_adt",
    "borrowed_slice_transform",
    "dynamic_division_remainder",
];
const BENCH: [&str; 3] = [
    "fixed_array_reduction",
    "borrowed_slice_transform",
    "dynamic_division_remainder",
];

#[derive(Deserialize, Serialize, Debug)]
#[serde(deny_unknown_fields)]
struct Case {
    name: String,
    stdout: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    success_exit: Option<u8>,
    #[serde(default)]
    panic: Option<String>,
    #[serde(default)]
    cleanup: Vec<String>,
}

impl Case {
    fn exit(&self) -> i32 {
        if self.panic.is_some() {
            1
        } else {
            i32::from(self.success_exit.unwrap_or(42))
        }
    }

    fn validate(&self, stdout: &str, stderr: &str, outcome: &Value) -> Result<()> {
        if outcome["termination"] != "exited"
            || outcome["exit_status"] != self.exit()
            || outcome["signal"] != Value::Null
            || outcome["cache_status"] != "disabled"
        {
            return Err(format!(
                "終了値{}・キャッシュ無効を期待。実測 {} {} signal={} cache={} 診断={}",
                self.exit(),
                outcome["termination"],
                outcome["exit_status"],
                outcome["signal"],
                outcome["cache_status"],
                outcome["diagnostics"]
            )
            .into());
        }
        equal("標準出力", &self.stdout, stdout)?;
        let diagnostics = &outcome["diagnostics"];
        if let Some(message) = &self.panic {
            let first = &diagnostics[0];
            if diagnostics.as_array().map(Vec::len) != Some(1)
                || first["code"] != "execution.program.panic"
                || first["stage"] != "execute"
            {
                return Err(format!("実行時 panic を期待。実測 {diagnostics}").into());
            }
            let actual = first["message"].as_str().ok_or("主診断なし")?;
            // 構造化フレームがないときは標準エラーの Message 行で原因を確認する。
            if actual != message
                && !(self.cleanup.is_empty() && actual == "Reml runtime reported a program panic")
            {
                return Err(format!("主診断の期待値 {message}、実測 {actual}").into());
            }
            let failures = &first["details"]["cleanup_failures"];
            let expected: Vec<_> = self
                .cleanup
                .iter()
                .map(|m| json!({"code":"execution.program.panic","message":m}))
                .collect();
            if !(self.cleanup.is_empty() && failures.is_null()) && *failures != json!(expected) {
                return Err(format!("後始末の診断の期待値 {expected:?}、実測 {failures}").into());
            }
            let bar = "===============================================";
            let mut report =
                format!("\n{bar}\nPANIC: Runtime Error\n{bar}\nMessage: {message}\n{bar}\n\n");
            for failure in &self.cleanup {
                report.push_str(&format!("Cleanup failure: {failure}\n"));
            }
            report.push_str(&format!("execution.program.panic: {actual}\n"));
            equal("標準エラー", &report, stderr)?;
        } else {
            equal("標準エラー", "", stderr)?;
            if diagnostics != &json!([]) {
                return Err(format!("予期しない診断 {diagnostics}").into());
            }
        }
        Ok(())
    }
}

fn equal(field: &str, expected: &str, actual: &str) -> Result<()> {
    if actual != expected {
        return Err(format!("{field} の期待値 {expected:?}、実測 {actual:?}").into());
    }
    Ok(())
}

fn normalized(stderr: &str) -> String {
    // パニック報告のヘッダー以外に出た同名の行は比較から落とさない。
    let Some((before, report)) = stderr
        .split_once("PANIC: Runtime Error\n===============================================\n")
    else {
        return stderr.to_owned();
    };
    let mut lines = report.split_inclusive('\n');
    if !lines.next().is_some_and(|l| l.starts_with("Time:    "))
        || !lines.next().is_some_and(|l| l.starts_with("PID:     "))
    {
        return stderr.to_owned();
    }
    format!(
        "{before}PANIC: Runtime Error\n===============================================\n{}",
        lines.collect::<String>()
    )
}

// 公開例の長い比較を独立したプロセスに分割する。保管時は各組の期待値を残す。
fn partition(mut cases: Vec<Case>, spec: &str) -> Result<Vec<Case>> {
    let (part, total) = spec.split_once('/').ok_or("分割指定は 番号/総数 です")?;
    let (part, total) = (part.parse::<usize>()?, total.parse::<usize>()?);
    if !(1..=cases.len()).contains(&total) || !(1..=total).contains(&part) {
        return Err("分割番号または総数が範囲外です".into());
    }
    let mut i = 0;
    cases.retain(|_| {
        let keep = i % total == part - 1;
        i += 1;
        keep
    });
    Ok(cases)
}

fn cases(root: &Path, selection: &str) -> Result<Vec<Case>> {
    if selection == "general" {
        return Ok(serde_json::from_slice(&fs::read(
            root.join("dev/xtask/mlir/general.json"),
        )?)?);
    }
    if matches!(selection, "abi" | "extended") {
        return Ok(abi::cases(selection));
    }
    if selection == "cancellation" {
        return Ok(vec![Case {
            name: selection.to_owned(),
            success_exit: None,
            stdout: "外側の後始末\n同期関数の後始末\n外側の後始末\n同期関数の後始末\n間接呼び出しの後始末\n".into(),
            panic: None,
            cleanup: vec![],
        }]);
    }
    let mut all: Vec<Case> =
        serde_json::from_slice(&fs::read(root.join("dev/xtask/mlir/examples.json"))?)?;
    let mut names = std::collections::BTreeSet::new();
    for case in &all {
        if !names.insert(case.name.clone()) {
            return Err(format!("重複した入力 {}", case.name).into());
        }
    }
    let mut files = std::collections::BTreeSet::new();
    for entry in fs::read_dir(root.join("tests/examples/execution"))? {
        let file = entry?.file_name();
        if let Some(name) = file
            .to_string_lossy()
            .strip_prefix("mlir_")
            .and_then(|s| s.strip_suffix(".reml"))
        {
            files.insert(name.to_owned());
        }
    }
    if names != files {
        return Err(format!(
            "入力と期待値の対応漏れ {:?}",
            files.symmetric_difference(&names)
        )
        .into());
    }
    let checks: Vec<Case> =
        serde_json::from_slice(&fs::read(root.join("dev/xtask/mlir/checks.json"))?)?;
    let mut fixtures = std::collections::BTreeSet::new();
    for case in &checks {
        if !names.insert(case.name.clone()) {
            return Err(format!("重複した入力 {}", case.name).into());
        }
        fixtures.insert(case.name.clone());
    }
    let checks_dir = root.join("dev/xtask/mlir/cases");
    let mut available = std::collections::BTreeSet::new();
    for entry in fs::read_dir(&checks_dir)? {
        if let Some(name) = entry?.file_name().to_string_lossy().strip_suffix(".reml") {
            available.insert(name.to_string());
        }
    }
    if fixtures != available {
        return Err(format!(
            "補助入力と期待値の対応漏れ {:?}",
            fixtures.symmetric_difference(&available)
        )
        .into());
    }
    all.extend(checks);
    all.retain(|case| match selection {
        "all" | "public" => true,
        "values" => case.name.starts_with("number_") || case.name.starts_with("text_"),
        "unit" => case.name.starts_with("unit_"),
        "reuse" => case.name == "borrowed_slice_transform",
        "reuse-checks" => {
            case.name.starts_with("reuse_")
                || matches!(
                    case.name.as_str(),
                    "slice_values" | "slice_bounds" | "unit_early"
                )
        }
        "examples" => files.contains(&case.name),
        "checks" => fixtures.contains(&case.name),
        "bounds" => {
            case.name.starts_with("index_")
                || case.name == "slice_values"
                || case.panic.as_deref() == Some("array index is out of range")
        }
        "smoke" | "public-smoke" => SMOKE.contains(&case.name.as_str()),
        "public-bench" | "bench" | "poll" | "ssa" => BENCH.contains(&case.name.as_str()),
        name => case.name == name,
    });
    if all.is_empty() {
        return Err(format!("入力がありません {selection}").into());
    }
    Ok(all)
}

// 過去の計測条件と要因別の試験に限り、子プロセスの引数を補う。
pub(super) fn forward() -> Result<()> {
    let mut args = env::args().skip(1).collect::<Vec<_>>();
    let mut cmd = match env::var("REML_COMPARE_DRIVER")?.as_str() {
        "backend" => {
            let mut command =
                Command::new(env::var_os("REML_COMPARE_BACKEND").ok_or("バックエンド未指定")?);
            let lane = env::var("REML_COMPARE_LANE")?;
            if !lane.starts_with("direct-") {
                command
                    .arg("--experimental-mlir")
                    .arg("--emit-mlir")
                    .arg(env::var_os("REML_COMPARE_OUTPUT").ok_or("MLIR 出力未指定")?)
                    .env("REML_MLIR_OPT", env::current_exe()?)
                    .env("REML_COMPARE_DRIVER", "opt");
                if lane.starts_with("poll") {
                    command.arg("--mlir-poll-cancellation");
                }
                if lane == "reuse" {
                    command.arg("--mlir-reuse-slice-check");
                }
            }
            if matches!(
                lane.as_str(),
                "direct-entry" | "direct-promote" | "direct-both" | "poll-promote"
            ) {
                let llvm = args
                    .windows(2)
                    .find(|pair| pair[0] == "--emit-llvm")
                    .ok_or("LLVM 出力未指定")?;
                let output =
                    PathBuf::from(env::var_os("REML_COMPARE_OUTPUT").ok_or("比較出力未指定")?);
                let status = command.args(&args).status()?;
                if !status.success() {
                    std::process::exit(status.code().unwrap_or(1));
                }
                return ssa::transform(
                    &lane,
                    output.parent().ok_or("出力先がありません")?,
                    Path::new(&llvm[1]),
                );
            }
            command
        }
        "opt" => {
            let mut command =
                Command::new(env::var_os("REML_COMPARE_OPT").ok_or("mlir-opt 未指定")?);
            command.env_remove("REML_COMPARE_DRIVER");
            if args[0] != "--version" {
                let prefix = "--pass-pipeline=builtin.module(";
                let pipeline = args
                    .iter_mut()
                    .find(|a| a.starts_with(prefix))
                    .ok_or("パス列が見つかりません")?;
                if matches!(env::var("REML_COMPARE_LANE")?.as_str(), "passes" | "reuse") {
                    pipeline.insert_str(prefix.len(), &format!("{PASSES},"));
                }
                fs::write(
                    PathBuf::from(env::var_os("REML_COMPARE_OUTPUT").ok_or("MLIR 出力未指定")?)
                        .with_extension("pipeline"),
                    pipeline,
                )?;
            }
            command
        }
        _ => return Err("不明な比較用ツール".into()),
    };
    cmd.args(args);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(cmd.exec().into())
    }
    #[cfg(not(unix))]
    {
        std::process::exit(cmd.status()?.code().unwrap_or(1))
    }
}

fn record_tools(dir: &Path, mlir: bool) -> Result<()> {
    let mut tools = json!({"os":env::consts::OS,"arch":env::consts::ARCH});
    for (key, default) in [
        ("REML_LLVM_OPT", "opt"),
        ("REML_LLC", "llc"),
        ("REML_CLANG", "clang"),
        ("REML_MLIR_OPT", "mlir-opt"),
        ("REML_MLIR_TRANSLATE", "mlir-translate"),
    ] {
        if !mlir && key.starts_with("REML_MLIR_") {
            continue;
        }
        let path = env::var_os(key).unwrap_or_else(|| default.into());
        let output = Command::new(&path)
            .arg("--version")
            .output()
            .map_err(|e| format!("{key} {path:?} {e}"))?;
        if !output.status.success() {
            return Err(format!("{key} 版の確認に失敗しました {}", output.status).into());
        }
        tools[key] = json!({"path":path.to_string_lossy(),"version":String::from_utf8_lossy(&output.stdout).lines().next()});
    }
    for key in [
        "REML_CLI",
        "REML_FRONTEND",
        "REML_BACKEND",
        "REML_RUNTIME_PATH",
        "REML_RUST_RUNTIME_PATH",
    ] {
        if let Some(path) = env::var_os(key) {
            tools[key] = json!(path.to_string_lossy());
        }
    }
    fs::write(dir.join("tools.json"), serde_json::to_vec_pretty(&tools)?)?;
    Ok(())
}

fn invoke(root: &Path, source: &Path, lane: &str, dir: &Path, keep: bool) -> Result<()> {
    fs::create_dir(dir)?;
    let backend = env::var_os("REML_BACKEND")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("compiler/backend/llvm/target/debug/reml_backend"));
    let cli = env::var_os("REML_CLI")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("tools/reml/target/debug/reml"));
    let mut cmd = Command::new(cli);
    let timeout = env::var("REML_COMPARE_STAGE_TIMEOUT_MS").unwrap_or_else(|_| "90000".to_owned());
    cmd.current_dir(root)
        .args([
            "run",
            "--engine",
            "aot",
            "--backend",
            "llvm",
            "--target",
            "native",
            "--profile",
            "debug",
            "--optimization",
            "2",
            "--stage-timeout-ms",
            &timeout,
            "--timeout-ms",
            "30000",
            "--outcome",
        ])
        .arg(dir.join("outcome.json"));
    if keep {
        cmd.arg("--keep-artifacts").arg(dir.join("artifacts"));
    }
    if source.ends_with("mlir/cancellation.reml") {
        // 合図ファイルを実行ごとに分離し、前回の合図を読み取れないようにする。
        cmd.current_dir(dir).args([
            "--capability",
            "filesystem",
            "--env",
            "REML_ASYNC_SCHEDULER=1",
            "--env",
            "REML_ASYNC_WORKERS=3",
        ]);
    }
    if let Some(route) = lane.strip_prefix("public-") {
        if route == "direct" {
            cmd.args(["--llvm-route", "direct"]);
        } else {
            cmd.args(["--llvm-route", "mlir", "--mlir-passes", route]);
        }
    } else if lane != "direct" {
        cmd.env("REML_BACKEND", env::current_exe()?)
            .env("REML_COMPARE_BACKEND", backend)
            .env(
                "REML_COMPARE_OPT",
                env::var_os("REML_MLIR_OPT").unwrap_or_else(|| "mlir-opt".into()),
            )
            .env("REML_COMPARE_OUTPUT", dir.join("module.mlir"))
            .env("REML_COMPARE_LANE", lane)
            .env("REML_COMPARE_DRIVER", "backend");
    }
    let task = source.ends_with("cancel/project")
        || source.ends_with("abi/task.reml")
        || source.ends_with("cancel_reason/project")
        || source.ends_with("abi/task_capture.reml");
    if task {
        cmd.args([
            "--env",
            "REML_ASYNC_SCHEDULER=1",
            "--env",
            "REML_ASYNC_WORKERS=3",
        ]);
    }
    if !dir.parent().is_some_and(|p| p.ends_with("disabled"))
        && (task
            || source.ends_with("abi/handler.reml")
            || source.ends_with("abi/resume.reml")
            || source.ends_with("abi/nested.reml")
            || source.ends_with("abi/nested_panic.reml")
            || source.parent().is_some_and(|p| p.ends_with("mlir/reject")))
    {
        cmd.arg("--experimental-effects");
    }
    if cfg!(target_os = "linux") && env::var_os("REML_COMPARE_LLD").is_some() {
        cmd.args(["--linker", "lld"]);
    }
    cmd.arg(source);
    fs::write(dir.join("command.txt"), format!("{cmd:?}\n"))?;
    let result = cmd.output().map_err(|e| {
        format!(
            "{lane} {} の起動失敗 {e}",
            cmd.get_program().to_string_lossy()
        )
    })?;
    fs::write(dir.join("stdout"), result.stdout)?;
    fs::write(dir.join("stderr"), result.stderr)?;
    fs::write(
        dir.join("exit"),
        result
            .status
            .code()
            .map_or_else(|| result.status.to_string(), |c| c.to_string()),
    )?;
    Ok(())
}

fn check(case: &Case, dir: &Path, lanes: &[&str]) -> Result<()> {
    let mut reference = None;
    for &lane in lanes {
        let here = dir.join(lane);
        let read = |name: &str| fs::read_to_string(here.join(name));
        let outcome: Value = serde_json::from_str(
            &read("outcome.json")
                .map_err(|e| format!("{lane} outcome {e}、標準エラー {:?}", read("stderr")))?,
        )?;
        let stdout = read("stdout")?;
        let stderr = normalized(&read("stderr")?);
        case.validate(&stdout, &stderr, &outcome)
            .map_err(|e| format!("{lane} {e}"))?;
        equal("CLI 終了状態", &case.exit().to_string(), &read("exit")?)?;
        let mir = fs::read(here.join("artifacts/module.mir.json"))?;
        if let Some(route) = lane.strip_prefix("public-") {
            let selection = outcome["audit"]
                .as_array()
                .and_then(|events| {
                    events
                        .iter()
                        .find(|e| e["event"] == "execution.native_aot_toolchain")
                })
                .ok_or("経路の記録がありません")?;
            let is_direct = route == "direct";
            let mlir = here.join("artifacts/module.mlir");
            if selection["llvm_route"] != (if is_direct { "direct" } else { "mlir" })
                || mlir.is_file() == is_direct
            {
                return Err(format!("{lane} 経路と成果物が不一致 {selection}").into());
            }
            if !is_direct {
                let pipeline = selection["mlir_pipeline"]
                    .as_str()
                    .ok_or("パス列がありません")?;
                if !pipeline.contains("convert-func-to-llvm")
                    || pipeline.contains(PASSES) != (route == "optimize")
                    || selection["poll_cancellation"] != true
                    || fs::read(&mlir)?.is_empty()
                    || fs::read(mlir)?
                        != fs::read(dir.join("public-conversion/artifacts/module.mlir"))?
                {
                    return Err(format!("{lane} MLIR またはパス列に不整合 {selection}").into());
                }
            }
        } else if !lane.starts_with("direct") {
            let pipeline = read("module.pipeline")?;
            let mlir = read("module.mlir")?;
            if lane.starts_with("poll")
                && !mlir.contains("llvm.call @reml_native_task_poll_cancellation_v1")
            {
                return Err("ループに取消し確認がありません".into());
            }
            if mlir.is_empty()
                || !pipeline.contains("convert-func-to-llvm")
                || pipeline.contains(PASSES) != matches!(lane, "passes" | "reuse")
            {
                return Err(format!("{lane} MLIR またはパス列に不整合 {pipeline}").into());
            }
            if lane == "passes" && mlir != fs::read_to_string(dir.join("conversion/module.mlir"))? {
                return Err("パス適用前の MLIR が不一致".into());
            }
            if lane == "poll-promote" && mlir != fs::read_to_string(dir.join("poll/module.mlir"))? {
                return Err("LLVM パス適用前の MLIR が不一致".into());
            }
        }
        let observation = (mir, stdout, stderr, outcome["diagnostics"].clone());
        if let Some((bytes, _, _, _)) = &reference {
            if bytes != &observation.0 {
                return Err(format!("{lane} 型付き MIR が {} と不一致", lanes[0]).into());
            }
            if Some(&observation) != reference.as_ref() {
                return Err(format!("{lane} 実行結果が {} と不一致", lanes[0]).into());
            }
        } else {
            reference = Some(observation);
        }
    }
    Ok(())
}

pub(super) fn run(args: &[String]) -> Result<()> {
    let [mode, path] = args else {
        return Err("mlir-compare <smoke|all|public-smoke|public|routes|reject|abi|extended|general|values|public-bench|examples|checks|bounds|unit|bench|poll|ssa|reuse|reuse-checks|cancellation|replay|入力名> <実行ディレクトリ>".into());
    };
    let dir = env::current_dir()?.join(path);
    let replay = mode == "replay";
    // 保管先では保存済みの期待値と生成物だけで再判定できる。
    let root = if replay {
        dir.clone()
    } else {
        super::find_repo_root()?
    };
    if mode == "routes" {
        fs::create_dir(&dir)?;
        return routes::run(&root, &dir);
    }
    if !replay {
        fs::create_dir(&dir)?;
        fs::write(dir.join("selection"), mode)?;
    }
    let selection = fs::read_to_string(dir.join("selection"))?;
    if selection == "reject" {
        return reject::run(&root, &dir, replay);
    }
    let manifest = dir.join("expected.json");
    let cases: Vec<Case> = if replay {
        serde_json::from_slice(&fs::read(&manifest)?)?
    } else {
        let mut selected = cases(&root, &selection)?;
        if selection == "public" {
            if let Ok(spec) = env::var("REML_COMPARE_SHARD") {
                selected = partition(selected, &spec)?;
                fs::write(dir.join("shard"), spec)?;
            }
        }
        fs::write(&manifest, serde_json::to_vec_pretty(&selected)?)?;
        selected
    };
    if cases.is_empty() {
        return Err("比較対象がありません".into());
    }
    let lanes: &[&str] = match selection.as_str() {
        "public-smoke" | "public" | "abi" | "general" | "values" | "extended" | "public-bench" => {
            &["public-direct", "public-conversion", "public-optimize"]
        }
        "bench" => &LANES,
        "poll" => &["direct", "conversion", "poll"],
        "ssa" => &ssa::LANES,
        "reuse" => &["conversion", "passes", "reuse"],
        "reuse-checks" => &["direct", "conversion", "passes", "reuse"],
        "cancellation" => &["direct"],
        _ => &LANES[..2],
    };
    if !replay {
        record_tools(&dir, selection != "cancellation")?;
    }
    let mut failures = vec![];
    for case in &cases {
        let group = dir.join(&case.name);
        let result = (|| -> Result<()> {
            if !replay {
                fs::create_dir(&group)?;
                let mut source =
                    root.join(format!("tests/examples/execution/mlir_{}.reml", case.name));
                if selection == "general" {
                    source = root.join(format!("tests/examples/execution/{}.reml", case.name));
                } else if selection == "cancellation" {
                    source = root.join("dev/xtask/mlir/cancellation.reml");
                } else if !source.is_file() {
                    source = root.join(format!("dev/xtask/mlir/cases/{}.reml", case.name));
                }
                if matches!(selection.as_str(), "abi" | "extended") {
                    source = abi::prepare(&root, &group, &case.name)?;
                } else {
                    fs::copy(&source, group.join("input.reml"))?;
                }
                // MIR に記録されるソース位置も比較するので、3 経路が同じ作業場所と入力を使う。
                let workspace = if selection == "public-smoke"
                    && env::var_os("REML_COMPARE_ISOLATED").is_some()
                {
                    source = group.join("input.reml");
                    &group
                } else {
                    &root
                };
                for lane in lanes {
                    invoke(workspace, &source, lane, &group.join(lane), true)?;
                }
            }
            check(case, &group, lanes)?;
            if matches!(selection.as_str(), "abi" | "extended") {
                abi::inspect(&group, &case.name, lanes, replay)?;
            }
            // 小容量の試験機では再判定に使わない実行ファイルだけを照合成功後に省く。
            if !replay
                && matches!(
                    selection.as_str(),
                    "public" | "general" | "abi" | "extended" | "public-smoke" | "values"
                )
                && env::var_os("REML_COMPARE_COMPACT").is_some()
            {
                for lane in lanes {
                    let program = group.join(lane).join("artifacts/program");
                    if program.is_file() {
                        fs::write(
                            program.with_extension("size"),
                            fs::metadata(&program)?.len().to_string(),
                        )?;
                        fs::remove_file(&program)?;
                    }
                }
            }
            Ok(())
        })();
        match result {
            Ok(()) => println!("{} {}条件で期待値と一致", case.name, lanes.len()),
            Err(e) => {
                let failure = format!("{} {e} ({})", case.name, group.display());
                eprintln!("{failure}");
                failures.push(failure);
            }
        }
    }
    if !replay {
        fs::write(dir.join("failures.txt"), failures.join("\n"))?;
    }
    if !failures.is_empty() {
        return Err(format!(
            "{}件中{}件失敗。再判定 cargo xtask mlir-compare replay {}",
            cases.len(),
            failures.len(),
            dir.display()
        )
        .into());
    }
    if !replay
        && matches!(
            selection.as_str(),
            "public-bench" | "bench" | "poll" | "ssa" | "reuse"
        )
    {
        measure::run(
            &root,
            &dir,
            &cases,
            lanes,
            matches!(selection.as_str(), "public-bench" | "bench"),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn outcome(code: i32) -> Value {
        json!({"termination":"exited","exit_status":code,"signal":null,"cache_status":"disabled","diagnostics":[]})
    }
    #[test]
    fn only_ignores_runtime_header_metadata() {
        let plain = "Time:    01\nPID:     1\n";
        assert_eq!(normalized(plain), plain);
        let header = "PANIC: Runtime Error\n===============================================\n";
        assert_eq!(
            normalized(&format!("{header}{plain}Message: test\n{plain}")),
            format!("{header}Message: test\n{plain}")
        );
    }

    #[test]
    fn normal_exit_is_independent_of_panic_and_timeout() {
        let mut case: Case = serde_json::from_str(r#"{"name":"old","stdout":""}"#).unwrap();
        case.validate("", "", &outcome(42)).unwrap();
        for expected in [0, 1, 30, 42] {
            case.success_exit = Some(expected);
            let code = i32::from(expected);
            case.validate("", "", &outcome(code)).unwrap();
            assert!(case.validate("", "", &outcome(code + 1)).is_err());
            let mut timeout = outcome(code);
            timeout["termination"] = json!("timed_out");
            assert!(case.validate("", "", &timeout).is_err());
        }
        case.success_exit = Some(1);
        let mut panic = outcome(1);
        panic["diagnostics"] = json!([{"code":"execution.program.panic"}]);
        assert!(case.validate("", "", &panic).is_err());
        case.panic = Some("本体".into());
        assert!(case.validate("", "", &outcome(1)).is_err());
    }

    #[test]
    fn registered_examples() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let general = cases(&root, "general").unwrap();
        assert_eq!(
            general.iter().map(Case::exit).collect::<Vec<_>>(),
            [0, 0, 0, 30]
        );
        for case in general {
            assert!(root
                .join(format!("tests/examples/execution/{}.reml", case.name))
                .is_file());
        }
        let full = cases(&root, "public").unwrap();
        let mut seen = std::collections::HashSet::new();
        for spec in ["1/3", "2/3", "3/3"] {
            for case in partition(cases(&root, "public").unwrap(), spec).unwrap() {
                assert!(seen.insert(case.name));
            }
        }
        assert_eq!(seen.len(), full.len());
        assert!(partition(full, "4/3").is_err());
        assert_eq!(cases(&root, "smoke").unwrap().len(), SMOKE.len());
        assert_eq!(cases(&root, "bench").unwrap().len(), BENCH.len());
    }

    #[test]
    fn rejects_common_wrong_output_and_signal() {
        let case = Case {
            name: "branch_call".into(),
            success_exit: None,
            stdout: "then\nelse\n".into(),
            panic: None,
            cleanup: vec![],
        };
        for _ in &LANES {
            assert!(case.validate("else\nthen\n", "", &outcome(42)).is_err());
        }
        let mut exit = outcome(42);
        exit["signal"] = json!(11);
        assert!(case.validate(&case.stdout, "", &exit).is_err());
    }

    #[test]
    fn panic_checks_order_primary_and_cleanup() {
        let case = Case {
            name: "panic".into(),
            success_exit: None,
            stdout: "内\n外\n".into(),
            panic: Some("本体".into()),
            cleanup: vec!["後始末".into()],
        };
        let mut exit = outcome(1);
        exit["diagnostics"] = json!([{"code":"execution.program.panic","stage":"execute","message":"本体","details":{"cleanup_failures":[{"code":"execution.program.panic","message":"後始末"}]}}]);
        let err=normalized("\n===============================================\nPANIC: Runtime Error\n===============================================\nTime:    12\nPID:     13\nMessage: 本体\n===============================================\n\nCleanup failure: 後始末\nexecution.program.panic: 本体\n");
        case.validate(&case.stdout, &err, &exit).unwrap();
        assert!(case.validate("外\n内\n", &err, &exit).is_err());
        exit["diagnostics"][0]["message"] = json!("別の原因");
        assert!(case.validate(&case.stdout, &err, &exit).is_err());
        exit["diagnostics"][0]["message"] = json!("本体");
        exit["diagnostics"][0]["details"]["cleanup_failures"] = json!([]);
        assert!(case.validate(&case.stdout, &err, &exit).is_err());
    }
}
