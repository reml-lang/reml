//! 数値処理の3入力だけに対する実験。通常のコンパイラの出力には適用しない。
use super::*;

pub(super) const LANES: [&str; 6] = [
    "direct",
    "direct-entry",
    "direct-promote",
    "direct-both",
    "poll",
    "poll-promote",
];

/// 最初のループより前に生成された名前付きの固定サイズ i64 スロットに限定する。
/// アドレスを他の処理へ渡すものや反復ごとの割り当ては対象外とする。
fn move_slots(ir: &str) -> Result<String> {
    let mut output = String::new();
    let mut count = 0;
    let mut remainder = ir;
    while let Some(begin) = remainder.find("\ndefine i64 @") {
        output.push_str(&remainder[..=begin]);
        remainder = &remainder[begin + 1..];
        let end = remainder.find("\n}").ok_or("関数の終端がありません")?;
        let body = &remainder[..end];
        remainder = &remainder[end..];
        let Some((signature, code)) = body.split_once("\nentry:\n") else {
            output.push_str(body);
            continue;
        };
        let Some((before, _)) = code.split_once(".head:") else {
            output.push_str(body);
            continue;
        };
        let mut slots = vec![];
        for line in before.lines() {
            let Some((name, tail)) = line.trim().split_once(" = alloca i64") else {
                continue;
            };
            if !name.contains("_addr") || !(tail.is_empty() || tail.starts_with(", !dbg !")) {
                continue;
            }
            for usage in code.lines().filter(|l| *l != line && l.contains(name)) {
                let (_, suffix) = usage.split_once(name).unwrap();
                let use_ok = usage.contains(&format!("load i64, ptr {name}"))
                    || (usage.trim_start().starts_with("store i64 ")
                        && usage.contains(&format!(", ptr {name}")))
                    || usage.contains(&format!("@llvm.dbg.declare(metadata ptr {name},"));
                if !use_ok || !(suffix.is_empty() || suffix.starts_with(',')) {
                    return Err(format!("移動できないアドレスの使用 {usage}").into());
                }
            }
            slots.push(line);
        }
        output.push_str(signature);
        output.push_str("\nentry:\n");
        count += slots.len();
        for slot in &slots {
            output.push_str(slot);
            output.push('\n');
        }
        for line in code.split_inclusive('\n') {
            if !slots.contains(&line.trim_end_matches('\n')) {
                output.push_str(line);
            }
        }
    }
    if count == 0 {
        return Err("対象の固定サイズのスロットがありません".into());
    }
    output.push_str(remainder);
    Ok(output)
}

pub(super) fn transform(lane: &str, dir: &Path, llvm: &Path) -> Result<()> {
    let original = fs::read_to_string(llvm)?;
    fs::write(dir.join("original.ll"), &original)?;
    let start = std::time::Instant::now();
    let input = if matches!(lane, "direct-entry" | "direct-both") {
        move_slots(&original)?
    } else {
        original
    };
    let moved = start.elapsed();
    let prepared = dir.join("prepared.ll");
    fs::write(&prepared, input)?;
    let opt = env::var_os("REML_LLVM_OPT").unwrap_or_else(|| "opt".into());
    let pass = if lane == "direct-entry" {
        "verify"
    } else {
        "mem2reg,verify"
    };
    let start = std::time::Instant::now();
    let status = Command::new(opt)
        .arg("-S")
        .arg(format!("-passes={pass}"))
        .arg(&prepared)
        .arg("-o")
        .arg(llvm)
        .status()?;
    if !status.success() {
        return Err(format!("LLVM 変換に失敗しました {status}").into());
    }
    let elapsed = start.elapsed();
    fs::write(
        dir.join("llvm-pass.json"),
        serde_json::to_vec_pretty(&json!({
            "passes":pass,"move_ns":moved.as_nanos(),"opt_ns":elapsed.as_nanos()
        }))?,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moves_scalar_only_and_rejects_escape() {
        let ir="\ndefine i64 @f() {\nentry:\n  br label %body\nbody:\n  %x_addr0 = alloca i64\n  store i64 1, ptr %x_addr0\n  br label %loop.head\nloop.head:\n  %tmp_addr1 = alloca i64\n  ret i64 1\n}\n";
        let moved = move_slots(ir).unwrap();
        assert!(moved.contains("entry:\n  %x_addr0 = alloca i64"));
        assert!(moved.contains("loop.head:\n  %tmp_addr1 = alloca i64"));
        assert!(
            move_slots(&ir.replace("ret i64 1", "call void @g(ptr %x_addr0)\n  ret i64 1"))
                .is_err()
        );
    }
}
