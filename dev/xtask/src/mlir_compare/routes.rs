//! 配布配置の reml だけを入口にして、引数とキャッシュの境界を確認する。
use super::*;

pub(super) fn run(root: &Path, dir: &Path) -> Result<()> {
    let cli = env::var_os("REML_CLI")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("tools/reml/target/debug/reml"));
    let input = root.join("tests/examples/execution/mlir_branch_call.reml");
    let absent = dir.join("missing-mlir-opt");
    let invoke = |name: &str,
                  verb: &str,
                  args: &[&str],
                  opt: Option<&Path>,
                  exit: Option<i32>|
     -> Result<Value> {
        let here = dir.join(name);
        fs::create_dir(&here)?;
        let mut cmd = Command::new(&cli);
        cmd.arg(verb)
            .args(args)
            .arg("--outcome")
            .arg(here.join("outcome.json"));
        if let Ok(ms) = env::var("REML_COMPARE_STAGE_TIMEOUT_MS") {
            cmd.args(["--stage-timeout-ms", &ms]);
        }
        if cfg!(target_os = "linux")
            && env::var_os("REML_COMPARE_LLD").is_some()
            && (exit.is_some() || opt.is_some())
        {
            cmd.args(["--linker", "lld"]);
        }
        if verb == "build" {
            cmd.arg("--keep-artifacts").arg(here.join("artifacts"));
        } else if exit.is_some() || opt.is_some() {
            cmd.arg("--cache-dir").arg(dir.join("cache"));
        }
        if let Some(tool) = opt {
            cmd.env("REML_MLIR_OPT", tool);
        }
        cmd.arg(&input);
        fs::write(here.join("command.txt"), format!("{cmd:?}\n"))?;
        let result = cmd.output()?;
        fs::write(here.join("stdout"), &result.stdout)?;
        fs::write(here.join("stderr"), &result.stderr)?;
        let outcome: Value =
            serde_json::from_slice(&fs::read(here.join("outcome.json")).map_err(|e| {
                format!("{name} {e} {:?}", String::from_utf8_lossy(&result.stderr))
            })?)?;
        if let Some(code) = exit {
            if result.status.code() != Some(code)
                || outcome["exit_status"] != code
                || outcome["termination"] != "exited"
                || outcome["diagnostics"] != json!([])
                || !result.stderr.is_empty()
                || (verb == "run" && result.stdout != b"then\nelse\n")
            {
                return Err(format!("{name} 終了状態または出力が不一致 {outcome}").into());
            }
        } else if result
            .status
            .code()
            .is_none_or(|code| code == 0 || code == 42)
            || outcome["diagnostics"][0]["code"].is_null()
            || outcome["cache_status"] == "hit"
        {
            return Err(format!("{name} 拒否されませんでした {outcome}").into());
        }
        println!(
            "{name} {} {}",
            outcome["termination"], outcome["cache_status"]
        );
        Ok(outcome)
    };
    let direct = ["--backend", "llvm", "--llvm-route", "direct"];
    let mlir = ["--llvm-route", "mlir"];
    let optimize = ["--mlir-passes", "optimize", "--llvm-route", "mlir"];
    let mut keys = std::collections::BTreeMap::new();
    for (name, args, route, status, group) in [
        ("default", &[][..], "direct", "miss", 0),
        ("conversion", &mlir, "mlir", "miss", 1),
        ("explicit", &direct, "direct", "hit", 0),
        ("conversion-again", &mlir, "mlir", "hit", 1),
        ("optimize", &optimize, "mlir", "miss", 2),
        ("optimize-again", &optimize, "mlir", "hit", 2),
    ] {
        let out = invoke(
            name,
            "run",
            args,
            (route == "direct").then_some(absent.as_path()),
            Some(42),
        )?;
        let key = out["cache_key"].as_str().ok_or("キーがありません")?;
        if out["cache_status"] != status
            || keys.entry(key.to_owned()).or_insert(group) != &group
            || !out["audit"].as_array().is_some_and(|events| {
                events.iter().any(|e| {
                    e["event"] == "execution.native_aot_toolchain" && e["llvm_route"] == route
                })
            })
        {
            return Err(format!("{name} 経路かキャッシュが不一致 {out}").into());
        }
    }
    if keys.len() != 3 {
        return Err("キャッシュキー数が不一致".into());
    }
    for (name, args) in [
        ("build-default", &[][..]),
        ("build-direct", &direct),
        ("build-mlir", &mlir),
        ("build-optimize", &optimize),
    ] {
        let out = invoke(name, "build", args, None, Some(0))?;
        let artifacts = dir.join(name).join("artifacts");
        let program = Command::new(artifacts.join("program")).output()?;
        if program.status.code() != Some(42)
            || program.stdout != b"then\nelse\n"
            || !program.stderr.is_empty()
            || artifacts.join("module.mlir").is_file() != args.contains(&"mlir")
            || out["timings"]
                .as_array()
                .ok_or("段階の記録なし")?
                .iter()
                .map(|t| &t["stage"])
                .ne(["frontend", "backend", "llvm_object", "link"])
        {
            return Err(format!("{name} 成果物か段階順が不一致 {out}").into());
        }
    }
    for args in [
        ["--backend", "qbe", "--llvm-route", "direct"],
        ["--backend", "cranelift", "--llvm-route", "mlir"],
        ["--engine", "mir", "--llvm-route", "mlir"],
        ["--engine", "llvm_jit", "--llvm-route", "direct"],
        ["--target", "wasm32-unknown-unknown", "--llvm-route", "mlir"],
        ["--llvm-route", "direct", "--mlir-passes", "optimize"],
    ] {
        let out = invoke(&format!("reject-{}", args[1]), "run", &args, None, None)?;
        if out["diagnostics"][0]["code"] != "execution.target.combination_unsupported" {
            return Err(format!("組み合わせの診断が不一致 {out}").into());
        }
    }
    for (name, path, reason) in [
        ("missing", absent, "toolchain.missing"),
        ("version", PathBuf::from("rustc"), "version_unsupported"),
    ] {
        let out = invoke(name, "run", &mlir, Some(&path), None)?;
        if !out["diagnostics"][0]["message"]
            .as_str()
            .is_some_and(|s| s.contains(reason))
        {
            return Err(format!("{name} ツールの診断が不一致 {out}").into());
        }
    }
    // 同じ版の別ツールに差し替える。ヒットすると変換失敗を見落とす。
    let other = env::var_os("REML_MLIR_TRANSLATE").unwrap_or_else(|| "mlir-translate".into());
    let out = invoke("swap", "run", &mlir, Some(Path::new(&other)), None)?;
    if out["cache_status"] != "miss"
        || out["timings"]
            .as_array()
            .and_then(|t| t.last())
            .is_none_or(|t| t["stage"] != "backend")
    {
        return Err(format!("差し替え後の停止位置が不一致 {out}").into());
    }
    Ok(())
}
