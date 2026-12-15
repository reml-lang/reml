//! 変換前の入力と実行結果を照合してから、コンパイルと実行を別々に測る。
use super::*;
use std::{io::Write, time::Instant};

const ORDERS: [[usize; 3]; 6] = [
    [0, 1, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
    [0, 2, 1],
    [1, 0, 2],
];
const STAGES: [&str; 4] = ["frontend", "backend", "llvm_object", "link"];

fn compile(root: &Path, case: &Case, lane: &str, dir: &Path) -> Result<[u64; 4]> {
    let source = root.join(format!("tests/examples/execution/mlir_{}.reml", case.name));
    invoke(root, &source, lane, dir, false)?;
    let outcome: Value = serde_json::from_slice(&fs::read(dir.join("outcome.json"))?)?;
    equal(
        "CLI 終了状態",
        &case.exit().to_string(),
        &fs::read_to_string(dir.join("exit"))?,
    )?;
    case.validate(
        &fs::read_to_string(dir.join("stdout"))?,
        &fs::read_to_string(dir.join("stderr"))?,
        &outcome,
    )?;
    let mut times = [0; 4];
    for (i, stage) in STAGES.iter().enumerate() {
        let timing = &outcome["timings"][i];
        if timing["stage"] != *stage {
            return Err(format!("{stage} の計測値がありません").into());
        }
        times[i] = timing["elapsed_ns"].as_u64().ok_or("計測値が不正です")?;
    }
    Ok(times)
}

fn execute(case: &Case, artifacts: &Path) -> Result<u64> {
    let mut command = Command::new(artifacts.join("program"));
    let start = Instant::now();
    let result = command.output()?;
    let elapsed = start.elapsed().as_nanos() as u64;
    if result.status.code() != Some(case.exit()) || !result.stderr.is_empty() {
        return Err(format!("{} 実行失敗 {result:?}", case.name).into());
    }
    equal(
        "標準出力",
        &case.stdout,
        std::str::from_utf8(&result.stdout)?,
    )?;
    Ok(elapsed)
}

fn inspect(artifacts: &Path) -> Result<u64> {
    let object = artifacts.join("module.o");
    let asm = Command::new("llvm-objdump")
        .args(["--disassemble", "--reloc"])
        .arg(&object)
        .output()?;
    if !asm.status.success() {
        return Err(format!("逆アセンブル失敗 {asm:?}").into());
    }
    fs::write(artifacts.join("module.asm"), asm.stdout)?;
    let sizes = Command::new("llvm-size").arg("-A").arg(object).output()?;
    if !sizes.status.success() {
        return Err(format!("コードサイズの取得失敗 {sizes:?}").into());
    }
    let sections = String::from_utf8(sizes.stdout)?;
    fs::write(artifacts.join("sections.txt"), &sections)?;
    let text = sections
        .lines()
        .find_map(|line| {
            let mut fields = line.split_whitespace();
            match fields.next()? {
                "__text" | ".text" => fields.next(),
                _ => None,
            }
        })
        .ok_or("コードセクションがありません")?;
    Ok(text.parse()?)
}

fn stats(samples: &mut [u64]) -> Value {
    samples.sort_unstable();
    let n = samples.len();
    json!({"min":samples[0],"median":(samples[(n-1)/2]+samples[n/2]) as f64/2.0,"max":samples[n-1]})
}

pub(super) fn run(
    root: &Path,
    dir: &Path,
    cases: &[Case],
    lanes: &[&str],
    measure_build: bool,
) -> Result<()> {
    let timing = dir.join("timing");
    fs::create_dir(&timing)?;
    let mut table = fs::File::create(timing.join("compile-ns.csv"))?;
    let mut native = fs::File::create(timing.join("execute-ns.csv"))?;
    writeln!(
        table,
        "case,lane,trial,order,frontend,backend,llvm_object,link,total"
    )?;
    writeln!(native, "case,lane,trial,order,execute")?;
    let mut summary = json!({});
    for case in cases {
        let group = dir.join(&case.name);
        let mut builds = vec![[0; 6]; lanes.len()];
        let mut runs = vec![Vec::with_capacity(12); lanes.len()];
        for &lane in lanes {
            let artifacts = group.join(lane).join("artifacts");
            summary[&case.name][lane]["text_bytes"] = json!(inspect(&artifacts)?);
            if measure_build {
                compile(
                    root,
                    case,
                    lane,
                    &timing.join(format!("{}-{lane}-warmup", case.name)),
                )?;
            }
        }
        for (trial, order) in ORDERS.iter().filter(|_| measure_build).enumerate() {
            for (position, &index) in order.iter().enumerate() {
                let lane = lanes[index];
                let sample = timing.join(format!("{}-{lane}-{trial}", case.name));
                let parts = compile(root, case, lane, &sample)?;
                let total = parts.iter().sum::<u64>();
                builds[index][trial] = total;
                let [frontend, backend, object, link] = parts;
                writeln!(
                    table,
                    "{},{lane},{},{},{frontend},{backend},{object},{link},{total}",
                    case.name,
                    trial + 1,
                    position + 1
                )?;
            }
            println!("{} コンパイル {}/6", case.name, trial + 1);
        }
        for lane in lanes {
            execute(case, &group.join(lane).join("artifacts"))?;
        }
        for trial in 0..12 {
            let order = execution_order(trial, lanes.len());
            for (position, &index) in order.iter().enumerate() {
                let lane = lanes[index];
                let elapsed = execute(case, &group.join(lane).join("artifacts"))?;
                runs[index].push(elapsed);
                writeln!(
                    native,
                    "{},{lane},{},{},{elapsed}",
                    case.name,
                    trial + 1,
                    position + 1
                )?;
            }
        }
        for (index, lane) in lanes.iter().enumerate() {
            let item = &mut summary[&case.name][*lane];
            if measure_build {
                item["compile_ns"] = stats(&mut builds[index]);
            }
            item["execute_ns"] = stats(&mut runs[index]);
            println!("{} {lane} {item}", case.name);
        }
        fs::write(
            timing.join("summary.json"),
            serde_json::to_vec_pretty(&summary)?,
        )?;
    }
    Ok(())
}

fn execution_order(trial: usize, count: usize) -> Vec<usize> {
    if count == 3 {
        return ORDERS[trial % 6].to_vec();
    }
    // 各条件を各位置に2回ずつ置き、後半は逆順で回す。
    let mut order = (0..count).map(|i| (i + trial) % count).collect::<Vec<_>>();
    if trial >= count {
        order.reverse();
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn balanced_orders_and_medians() {
        let mut orders = std::collections::HashSet::new();
        for order in ORDERS {
            assert!(orders.insert(order));
            let mut indices = order;
            indices.sort();
            assert_eq!(indices, [0, 1, 2]);
        }
        assert_eq!(
            stats(&mut [55, 1, 5, 10, 70, 20]),
            json!({"min":1,"median":15.0,"max":70})
        );
    }
}
