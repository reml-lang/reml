//! フロントエンドの静的エラーと、型付き MIR の未対応範囲を区別する。
use super::*;

#[derive(Serialize, Deserialize)]
struct Rejection {
    source: String,
    stage: String,
    reason: String,
}

fn examples() -> Vec<Rejection> {
    [
        (
            "borrow_capture",
            "frontend",
            "ownership.storage.borrow_escape",
        ),
        (
            "resume_type",
            "frontend",
            "effects.handler.resume_type_mismatch",
        ),
        ("resume_twice", "frontend", "effects.handler.invalid_resume"),
        (
            "disabled",
            "frontend",
            "effects.syntax.experimental_feature_required",
        ),
        (
            "public_float32",
            "backend",
            "公開関数 echo のシンボルまたは ABI は未対応",
        ),
        (
            "public_text",
            "backend",
            "公開関数 echo のシンボルまたは ABI は未対応",
        ),
        (
            "callback_two",
            "backend",
            "関数 apply の宣言または効果は未対応",
        ),
        (
            "task",
            "backend",
            "モジュールに未対応の宣言またはメタデータがあります",
        ),
        ("resume_after", "backend", "操作節は末尾で一度だけ再開"),
    ]
    .into_iter()
    .map(|(source, stage, reason)| Rejection {
        source: source.into(),
        stage: stage.into(),
        reason: reason.into(),
    })
    .collect()
}

pub(super) fn run(root: &Path, dir: &Path, replay: bool) -> Result<()> {
    let manifest = dir.join("expected.json");
    if !replay {
        record_tools(dir, true)?;
        fs::write(&manifest, serde_json::to_vec_pretty(&examples())?)?;
    }
    let cases: Vec<Rejection> = serde_json::from_slice(&fs::read(&manifest)?)?;
    if cases.is_empty() {
        return Err("拒否の期待値がありません".into());
    }
    let mut failures = vec![];
    for case in cases {
        let name = &case.source;
        let group = dir.join(name);
        let source = if name == "disabled" {
            root.join("dev/xtask/mlir/abi/resume.reml")
        } else {
            root.join(format!("dev/xtask/mlir/reject/{name}.reml"))
        };
        if !replay {
            fs::create_dir(&group)?;
            fs::copy(&source, group.join("input.reml"))?;
        }
        for route in ["direct", "conversion", "optimize"] {
            if route == "direct" && case.stage == "backend" {
                continue;
            }
            let lane = format!("public-{route}");
            let here = group.join(&lane);
            if !replay {
                invoke(root, &source, &lane, &here, true)?;
            }
            let outcome: Value = serde_json::from_slice(&fs::read(here.join("outcome.json"))?)?;
            let stderr = fs::read_to_string(here.join("stderr"))?;
            let expected_route = if route == "direct" { "direct" } else { "mlir" };
            let stages = outcome["timings"]
                .as_array()
                .ok_or("段階がありません")?
                .iter()
                .map(|t| t["stage"].as_str().unwrap_or_default())
                .collect::<Vec<_>>();
            let frontend = case.stage == "frontend";
            let expected_stages = if frontend {
                &["frontend"][..]
            } else {
                &["frontend", "backend"][..]
            };
            if stages != expected_stages
                || outcome["termination"]
                    != if frontend {
                        "rejected"
                    } else {
                        "internal_failure"
                    }
                || outcome["exit_status"] != if name == "disabled" { 2 } else { 1 }
                || fs::read_to_string(here.join("exit"))? != "1"
                || outcome["diagnostics"][0]["code"]
                    != if frontend {
                        case.reason.as_str()
                    } else {
                        "execution.aot.backend_failed"
                    }
                || outcome["diagnostics"][0]["stage"] != case.stage
                || !stderr.contains(&case.reason)
                || (!frontend && !stderr.contains("backend.mlir:"))
                || !outcome["audit"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|e| e["llvm_route"] == expected_route))
                || !fs::read(here.join("stdout"))?.is_empty()
                || ["program", "module.o", "module.ll"]
                    .iter()
                    .any(|file| here.join("artifacts").join(file).exists())
            {
                failures.push(format!(
                    "{name} {route} {stages:?} {} {}",
                    outcome["termination"], outcome["diagnostics"][0]["code"]
                ));
            } else {
                println!("{name} {route} {} で拒否を確認", case.stage);
            }
        }
    }
    if !failures.is_empty() {
        return Err(failures.join("\n").into());
    }
    Ok(())
}
