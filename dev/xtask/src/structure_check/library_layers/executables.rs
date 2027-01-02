//! 標準の関数を使う小さな実行ファイルが読み込む、共有ライブラリを調べる。
use super::Layers;
use std::{
    collections::BTreeSet,
    error::Error,
    fs,
    path::Path,
    process::{Command, Output},
};

const SYSTEM: &str = "macos";

/// 読み込んでよいライブラリの範囲。
#[derive(Clone, Copy)]
enum Allowed {
    /// C ライブラリだけ。`base` と値だけの段。
    C,
    /// OS が標準で備えるもの。
    System,
}

struct Program {
    name: &'static str,
    source: &'static str,
    allowed: Allowed,
    /// 登録済みの外部ライブラリのうち、必ず読み込むもの。
    external: &'static [&'static str],
}

const PROGRAMS: [Program; 4] = [
    Program {
        name: "base",
        source: include_str!("programs/base.reml"),
        allowed: Allowed::C,
        external: &[],
    },
    Program {
        name: "value",
        source: include_str!("programs/value.reml"),
        allowed: Allowed::C,
        external: &[],
    },
    Program {
        name: "os",
        source: include_str!("programs/os.reml"),
        allowed: Allowed::System,
        external: &[],
    },
    // 正規表現パターンはコンパイル時に表へ変換するので、外部ライブラリは要らない。
    Program {
        name: "pattern",
        source: include_str!("programs/pattern.reml"),
        allowed: Allowed::C,
        external: &[],
    },
];

pub(crate) fn run(repository: &Path) -> Result<(), Box<dyn Error>> {
    if !cfg!(target_os = "macos") {
        return Err("実行ファイルのライブラリの検査は macOS だけに対応しています".into());
    }
    let layers = Layers::read(repository)?;
    let cli = crate::workflow::binary(repository, "REML_CLI", "tools/reml", "reml")?;
    let directory = tempfile::tempdir()?;
    let mut problems = Vec::new();
    for program in &PROGRAMS {
        let source = format!("{}.reml", program.name);
        fs::write(directory.path().join(&source), program.source)?;
        succeed(
            program.name,
            Command::new(&cli)
                .current_dir(directory.path())
                .args(["build", "--engine", "aot", &source]),
        )?;
        let executable = directory
            .path()
            .join("build/reml")
            .join(program.name)
            .join("native/program");
        succeed(program.name, &mut Command::new(&executable))?;
        let output = succeed(
            program.name,
            Command::new("otool").arg("-L").arg(&executable),
        )?;
        let found = loaded(std::str::from_utf8(&output.stdout)?);
        println!(
            "{}: {}",
            program.name,
            found.iter().cloned().collect::<Vec<_>>().join(", ")
        );
        problems.extend(compare(&layers, program, &found));
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("\n  ").into())
    }
}

fn succeed(name: &str, command: &mut Command) -> Result<Output, Box<dyn Error>> {
    let output = command.output()?;
    if output.status.success() {
        return Ok(output);
    }
    Err(format!(
        "{name}: {:?} が失敗しました。{}{}",
        command.get_program(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
    .into())
}

/// `otool -L` の結果から、ライブラリとフレームワークの名前を取り出す。
fn loaded(output: &str) -> BTreeSet<String> {
    output
        .lines()
        .skip(1)
        .filter_map(|line| line.split_whitespace().next())
        .map(|path| {
            let file = path.rsplit('/').next().unwrap_or(path);
            let file = file.strip_prefix("lib").unwrap_or(file);
            file.split('.').next().unwrap_or(file).to_owned()
        })
        .collect()
}

fn compare(layers: &Layers, program: &Program, found: &BTreeSet<String>) -> Vec<String> {
    let groups = match program.allowed {
        Allowed::C => vec![&layers.c_libraries],
        Allowed::System => vec![
            &layers.c_libraries,
            &layers.system_libraries,
            &layers.system_frameworks,
        ],
    };
    let allowed: BTreeSet<_> = groups
        .into_iter()
        .filter_map(|names| names.get(SYSTEM))
        .flatten()
        .map(String::as_str)
        .collect();
    let mut problems: Vec<_> = found
        .iter()
        .map(String::as_str)
        .filter(|name| {
            !allowed.contains(name)
                && !(program.external.contains(name)
                    && layers.external_libraries.contains_key(*name))
        })
        .map(|name| format!("{} が、許可していない {name} を読み込みます", program.name))
        .collect();
    problems.extend(
        program
            .external
            .iter()
            .filter(|name| !found.contains(**name))
            .map(|name| {
                format!(
                    "{} は {name} を読み込まなくなりました。登録を直してください",
                    program.name
                )
            }),
    );
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 許可していないライブラリと読み込まなくなったライブラリを報告する() {
        let layers: Layers = toml::from_str(
            "[c_libraries]\nmacos = [\"System\"]\n[system_libraries]\nmacos = [\"objc\"]\n\
             [system_frameworks]\nmacos = [\"Metal\"]\n[external_libraries]\n\"xkbcommon\" = \"vendor.xkbcommon\"",
        )
        .unwrap();
        let output = "program:\n\t/usr/lib/libSystem.B.dylib (compatibility version 1.0.0)\n\
             \t/usr/lib/libobjc.A.dylib (x)\n\t/opt/lib/libxkbcommon.0.dylib (x)\n\
             \t/System/Library/Frameworks/Metal.framework/Versions/A/Metal (x)\n";
        let found = loaded(output);
        assert_eq!(
            found,
            ["Metal", "System", "objc", "xkbcommon"]
                .map(str::to_owned)
                .into()
        );
        let program = |allowed, external| Program {
            name: "p",
            source: "",
            allowed,
            external,
        };
        assert!(compare(&layers, &program(Allowed::System, &["xkbcommon"]), &found).is_empty());
        assert_eq!(
            compare(&layers, &program(Allowed::System, &[]), &found).len(),
            1
        );
        assert_eq!(compare(&layers, &program(Allowed::C, &[]), &found).len(), 3);
        let system = BTreeSet::from(["System".to_owned()]);
        assert!(compare(&layers, &program(Allowed::C, &[]), &system).is_empty());
        assert_eq!(
            compare(&layers, &program(Allowed::C, &["xkbcommon"]), &system).len(),
            1
        );
    }
}
