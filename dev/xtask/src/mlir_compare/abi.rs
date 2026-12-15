//! 配布物からモジュール境界、外部宣言、タスクとハンドラを検査する。
use super::*;

pub(super) fn cases(selection: &str) -> Vec<Case> {
    let list: &[(&str, &str)] = if selection == "extended" {
        &[
            ("scalars", ""),
            ("public_values", "公開関数\n"),
            ("closures", ""),
            ("capture_text", "左🌱\n右🌱\n左🌱\n"),
            ("capture_panic", "捕捉解除\n呼び出し元\n入口\n"),
            ("task_capture", ""),
            (
                "cancel_reason",
                "外側の後始末\n同期関数の後始末\n間接呼び出しの後始末\n",
            ),
            ("resume", "再開後\n本体終了\n戻り節\n"),
            (
                "nested",
                "内側再開\n内側終了\n内側戻り節\n外側再開\n外側終了\n外側戻り節\n入口\n",
            ),
            ("nested_panic", "内側再開\n内側終了\n外側終了\n入口\n"),
            ("mixed", "値🌱を選択\n値🌱\n"),
        ]
    } else {
        &[
            ("modules", "呼び出し元の後始末\n"),
            ("scalar", ""),
            ("foreign", ""),
            ("handler", ""),
            ("task", ""),
            ("cancel", "外側の後始末\n同期関数の後始末\n"),
        ]
    };
    list.iter()
        .copied()
        .map(|(name, stdout)| Case {
            name: name.to_owned(),
            success_exit: None,
            stdout: stdout.to_owned(),
            panic: match name {
                "capture_panic" => Some("間接呼び出し中断".to_owned()),
                "nested_panic" => Some("再開後に中断".to_owned()),
                _ => None,
            },
            cleanup: vec![],
        })
        .collect()
}

pub(super) fn prepare(root: &Path, group: &Path, name: &str) -> Result<PathBuf> {
    let fixtures = root.join("dev/xtask/mlir/abi");
    if !matches!(
        name,
        "cancel" | "modules" | "mixed" | "scalars" | "cancel_reason"
    ) {
        let source = fixtures.join(format!("{name}.reml"));
        fs::copy(&source, group.join("input.reml"))?;
        return Ok(source);
    }
    let project = group.join("project");
    fs::create_dir(&project)?;
    for entry in fs::read_dir(fixtures.join(name))? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            fs::copy(entry.path(), project.join(entry.file_name()))?;
        }
    }
    if name == "cancel_reason" {
        fs::copy(fixtures.join("cancel/signal.rs"), project.join("signal.rs"))?;
    }
    if matches!(name, "cancel" | "scalars" | "cancel_reason") {
        let status = Command::new("rustc")
            .current_dir(&project)
            .args([
                "--edition",
                "2021",
                "--crate-type",
                "lib",
                "-O",
                "--emit=obj",
                "-o",
                "signal.o",
                "signal.rs",
            ])
            .status()?;
        if !status.success() {
            return Err(format!("開始確認用のオブジェクト生成に失敗 {status}").into());
        }
    }
    Ok(project)
}

// ファイル表の番号は DWARF の版により 0 または 1 から始まる。
#[test]
fn dwarf_line_must_match_the_source_file() {
    let table = r#"file_names[  1]:
        name: "/project/main.reml"
        file_names[  2]:
        name: "measure.reml"
        0x00000000 12  4  1
        0x00000018  5  7  2"#;
    assert!(contains_line(table, "main.reml", 12));
    assert!(contains_line(table, "measure.reml", 5));
    assert!(!contains_line(table, "main.reml", 5));
    assert!(!contains_line(table, "other.reml", 12));
}

fn contains_line(table: &str, file: &str, line: usize) -> bool {
    let mut index = None;
    let mut files = Vec::new();
    for row in table.lines().map(str::trim) {
        if let Some(id) = row
            .strip_prefix("file_names[")
            .and_then(|s| s.split_once(']'))
        {
            index = id.0.trim().parse::<usize>().ok();
        } else if let Some(path) = row.strip_prefix("name:") {
            if Path::new(path.trim().trim_matches('"')).ends_with(file) {
                if let Some(id) = index {
                    files.push(id);
                }
            }
        } else if row.starts_with("0x") {
            let mut columns = row.split_whitespace();
            let number = columns.nth(1).and_then(|v| v.parse::<usize>().ok());
            let id = columns.nth(1).and_then(|v| v.parse::<usize>().ok());
            if number == Some(line) && id.is_some_and(|v| files.contains(&v)) {
                return true;
            }
        }
    }
    false
}

pub(super) fn inspect(group: &Path, name: &str, lanes: &[&str], replay: bool) -> Result<()> {
    for lane in lanes {
        let here = group.join(lane);
        let artifacts = here.join("artifacts");
        let ir = fs::read_to_string(artifacts.join("module.ll"))?;
        let expected = match name {
            "modules" => "define i64 @root_u002ELeft_u002Eadjust(i64",
            "scalar" => "define i64 @adjust(i64",
            "foreign" => "call i64 @llabs(i64",
            "task" | "cancel" | "task_capture" | "cancel_reason" => {
                "call ptr @reml_std_concurrency_task_join_task("
            }
            "mixed" => "define i64 @root_u002EMeasure_u002Econvert(double",
            "handler" | "resume" | "nested" | "nested_panic" => "define i32 @main(",
            "closures" | "capture_text" | "capture_panic" => "call ptr @reml_closure_new",
            "scalars" => "call double @divide_number(",
            "public_values" => "define double @ratio(double",
            _ => return Err(format!("未登録の境界試験 {name}").into()),
        };
        if !ir.contains(expected) {
            return Err(format!("{lane} LLVM IR に {expected} がありません").into());
        }
        if matches!(name, "cancel" | "cancel_reason")
            && (!ir.contains("@reml_native_task_poll_cancellation_v1(")
                || !ir.contains("@reml_std_concurrency_task_cancel("))
        {
            return Err(format!("{lane} 取消しの要求または確認がありません").into());
        }
        let required: &[&str] = match name {
            "public_values" => &[
                "define i32 @delta(i32",
                "define i32 @high(i32",
                "define i64 @wide()",
                "define ptr @note()",
            ],
            "scalars" => &[
                "call i32 @difference(i32",
                "call i32 @high_bits(i32",
                "call i64 @read_number()",
                "call void @save_number(i64",
            ],
            "cancel_reason" => &["@reml_call", "@reml_option_some("],
            _ => &[],
        };
        for fragment in required {
            if !ir.contains(fragment) {
                return Err(format!("{lane} 署名が一致しません {fragment}").into());
            }
        }
        if matches!(name, "task_capture" | "cancel_reason") {
            let mut lines = ir.lines();
            let call = lines
                .find(|s| s.contains("call ptr @reml_perform1("))
                .ok_or("spawn の呼び出しがありません")?;
            let owner = call
                .split_once(", ptr ")
                .and_then(|(_, s)| s.split_once(')'))
                .ok_or("spawn の引数がありません")?
                .0;
            if !lines
                .next()
                .is_some_and(|s| s.contains(&format!("call void @dec_ref(ptr {owner})")))
            {
                return Err(format!("{lane} spawn の一時参照を解放していません").into());
            }
        }
        if *lane == "public-direct" {
            continue;
        }
        for option in ["--verify", "--debug-line"] {
            let path = here.join(format!("dwarf{option}.txt"));
            if !replay {
                let output = Command::new("llvm-dwarfdump")
                    .arg(option)
                    .arg(artifacts.join("module.o"))
                    .output()?;
                fs::write(&path, output.stdout)?;
                if !output.status.success() {
                    return Err(format!(
                        "{lane} 行番号表の検証に失敗 {}",
                        String::from_utf8_lossy(&output.stderr)
                    )
                    .into());
                }
            }
            let text = fs::read_to_string(path)?;
            if option == "--verify" && !text.contains("No errors.") {
                return Err(format!("{lane} DWARF の検証記録が不完全です").into());
            }
            if option == "--debug-line" {
                let points: &[(&str, usize)] = match name {
                    "capture_panic" => &[("capture_panic.reml", 9)],
                    "nested_panic" => &[("nested_panic.reml", 12)],
                    "mixed" => &[("measure.reml", 5), ("main.reml", 12)],
                    _ => &[],
                };
                for &(file, line) in points {
                    if !contains_line(&text, file, line) {
                        return Err(
                            format!("{lane} 行番号表に {file} の {line} 行目がありません").into(),
                        );
                    }
                }
            }
            if option == "--debug-line"
                && (!text.contains(".reml\"")
                    || text.contains("module.mlir")
                    || (name == "modules"
                        && (!text.contains("left.reml") || !text.contains("main.reml"))))
            {
                return Err(format!("{lane} 行番号表と入力が一致しません").into());
            }
        }
    }
    Ok(())
}
