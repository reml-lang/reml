//! S8 の隔離試験。生成直後の純粋な積だけを専用プロセスで実行し、実機には接続しない。
#![cfg(all(reml_audio, unix))]

use reml_runtime::profile_audio::{
    graph::Node,
    processor::{check::inspect, Block, Offline, Processor},
    Cue, Error, Session,
};
use std::{fs, path::Path, process::Command};

type Kernel = unsafe extern "C" fn(f64, f64) -> f64;
struct Attenuate(Kernel);

impl Processor for Attenuate {
    fn process(&mut self, mut block: Block<'_>) -> Result<(), Error> {
        for (input, output) in block.pairs() {
            for (&x, y) in input.iter().zip(output) {
                // 関数本体と ABI はビルド後に照合し、処理中はライブラリを保持する。
                *y = unsafe { (self.0)(x as f64, 0.25) } as f32;
            }
        }
        Ok(())
    }
}

// デバッグ情報を除いた LLVM の全命令を照合する。参照外の関数や初期化子は取り込まない。
fn isolated_ir(module: &str) -> Option<String> {
    let mut definitions = module.split("define double @attenuate(double %sample, double %gain)");
    definitions.next()?;
    let body = definitions.next()?.split_once('{')?.1.split_once('}')?.0;
    if definitions.next().is_some() {
        return None;
    }
    let code = body
        .lines()
        .map(str::trim)
        .filter(|s| {
            !s.is_empty() && !s.starts_with(';') && !s.starts_with("call void @llvm.dbg.value(")
        })
        .map(|s| s.split(", !dbg !").next().unwrap())
        .collect::<Vec<_>>();
    if code
        != [
            "entry:",
            "%fmul1 = fmul double %sample, %gain",
            "ret double %fmul1",
        ]
    {
        return None;
    }
    Some(format!(
        "define double @attenuate(double %sample, double %gain) {{\n{}\n}}\n",
        code.join("\n")
    ))
}

#[test]
#[ignore = "音声対応の公開 CLI、LLVM と Clang が必要"]
fn checked_aot_in_isolation() -> Result<(), Box<dyn std::error::Error>> {
    let work = tempfile::tempdir()?;
    let root = work.path();
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tools/reml/tests/fixtures/audio/attenuate.reml");
    fs::copy(src, root.join("attenuate.reml"))?;
    let result = Command::new(std::env::var_os("REML").expect("REML を指定してください"))
        .current_dir(root)
        .env_remove("REML_LAUNCH_CAPABILITIES")
        .args(["build", "--engine", "aot", "attenuate.reml"])
        .output()?;
    assert!(result.status.success(), "{result:?}");
    let d = root.join("build/reml/attenuate/native");
    let mir = serde_json::from_slice(&fs::read(d.join("module.mir.json"))?)?;
    assert_eq!(inspect(&mir, "attenuate")?, 4);
    let module = fs::read_to_string(d.join("module.ll"))?;
    let ir = isolated_ir(&module).expect("未確認の LLVM 命令または ABI");
    assert!(isolated_ir(&ir.replace("entry:", "entry:\n  call void @wait()")).is_none());
    fs::write(root.join("kernel.ll"), ir)?;
    let lib = root.join(format!("kernel{}", std::env::consts::DLL_SUFFIX));
    assert!(Command::new("clang")
        .current_dir(root)
        .args(["-shared", "-fPIC", "-O2", "kernel.ll", "-o"])
        .arg(&lib)
        .status()?
        .success());
    let loaded = unsafe { libloading::Library::new(&lib)? };
    let kernel = unsafe { loaded.get::<Kernel>(b"attenuate")? };
    let mut processor = Offline::new(Attenuate(*kernel), 48000, 2, 127).unwrap();
    let tone = vec![
        Node {
            owner: 1,
            value: 440.0,
            low: 440.0,
            high: 440.0,
            ..Node::default()
        },
        Node {
            owner: 1,
            kind: 5,
            source: 1,
            ..Node::default()
        },
    ];
    let mut session = Session::offline(48000, 2, 1, 1, 1).unwrap();
    session.synth(tone, 48000, Cue::at(0)).unwrap();
    let mut input = [0.0; 254];
    let mut output = [0.0; 254];
    let mut remaining = 48000;
    let mut energy = 0.0;
    while remaining > 0 {
        let n = remaining.min(127);
        session.render(&mut input[..2 * n]).unwrap();
        processor
            .process(&input[..2 * n], &mut output[..2 * n])
            .unwrap();
        for i in 0..2 * n {
            assert_eq!(output[i], input[i] * 0.25);
            energy += output[i].abs();
        }
        remaining -= n;
    }
    assert!(energy > 0.0);
    assert_eq!(processor.position(), 48000);
    Ok(())
}
