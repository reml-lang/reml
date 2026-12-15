//! ソースの外に配置した実行ファイルと両ランタイムだけで動作を確認する。
use serde_json::{json, Value};
use std::{
    env,
    error::Error,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const NATIVE: &str = if cfg!(windows) {
    "reml_runtime_native.lib"
} else {
    "libreml_runtime_native.a"
};
const RUST: &str = if cfg!(windows) {
    "reml_runtime_rust.lib"
} else {
    "libreml_runtime_rust.a"
};
const ARCHIVE: &str = if cfg!(windows) {
    "reml_runtime.lib"
} else {
    "libreml_runtime.a"
};

fn binary(name: &str) -> String {
    format!("{name}{}", env::consts::EXE_SUFFIX)
}

fn required(path: PathBuf) -> Result<PathBuf> {
    if !path.is_file() {
        return Err(format!("必須のファイルがありません {}", path.display()).into());
    }
    Ok(path.canonicalize()?)
}

fn installed(root: &Path, name: &str) -> Result<PathBuf> {
    let path = required(root.join(name))?;
    if !path.starts_with(root) {
        return Err(format!("配布先の外を参照しています {name} → {}", path.display()).into());
    }
    Ok(path)
}

pub(super) struct Toolchain {
    cli: PathBuf,
    frontend: PathBuf,
    backend: PathBuf,
    native: PathBuf,
    rust: PathBuf,
}

impl Toolchain {
    pub(super) fn development(repository: &Path) -> Result<Self> {
        let target = env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| repository.join("runtime/target"));
        Ok(Self {
            cli: crate::workflow::binary(repository, "REML_CLI", "tools/reml", "reml")?,
            frontend: crate::workflow::binary(
                repository,
                "REML_FRONTEND",
                "compiler/frontend",
                "reml_frontend",
            )?,
            backend: crate::workflow::binary(
                repository,
                "REML_BACKEND",
                "compiler/backend/llvm",
                "reml_backend",
            )?,
            native: required(
                env::var_os("REML_RUNTIME_PATH")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| repository.join("runtime/native/build").join(ARCHIVE)),
            )?,
            rust: required(
                env::var_os("REML_RUST_RUNTIME_PATH")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| target.join("debug").join(ARCHIVE)),
            )?,
        })
    }

    fn stage(&self, root: &Path) -> Result<()> {
        let bin = root.join("bin");
        let lib = root.join("lib");
        fs::create_dir_all(&bin)?;
        fs::create_dir_all(&lib)?;
        let dap = required(
            env::var_os("REML_MIR_DAP")
                .map(PathBuf::from)
                .unwrap_or_else(|| self.cli.with_file_name(binary("reml_mir_dap"))),
        )?;
        for (from, to) in [
            (&self.cli, bin.join(binary("reml"))),
            (&self.frontend, bin.join(binary("reml_frontend"))),
            (&self.backend, bin.join(binary("reml_backend"))),
            (&dap, bin.join(binary("reml_mir_dap"))),
            (&self.native, lib.join(NATIVE)),
            (&self.rust, lib.join(RUST)),
        ] {
            fs::copy(from, to)?;
        }
        Ok(())
    }

    fn package(root: &Path) -> Result<Self> {
        Ok(Self {
            cli: installed(root, &format!("bin/{}", binary("reml")))?,
            frontend: installed(root, &format!("bin/{}", binary("reml_frontend")))?,
            backend: installed(root, &format!("bin/{}", binary("reml_backend")))?,
            native: installed(root, &format!("lib/{NATIVE}"))?,
            rust: installed(root, &format!("lib/{RUST}"))?,
        })
    }

    fn configure(&self, command: &mut Command) {
        command
            .env("REML_CLI", &self.cli)
            .env("REML_FRONTEND", &self.frontend)
            .env("REML_BACKEND", &self.backend)
            .env("REML_RUNTIME_PATH", &self.native)
            .env("REML_RUST_RUNTIME_PATH", &self.rust);
    }

    pub(super) fn command(&self) -> Command {
        let mut command = Command::new(&self.cli);
        self.configure(&mut command);
        command
    }
}

fn debugger(mut cmd: Command, directory: &Path) -> Result<()> {
    let mut child = cmd
        .current_dir(directory)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let body = json!({"seq":1,"type":"request","command":"initialize","arguments":{}}).to_string();
    write!(
        child.stdin.take().ok_or("DAP 入力なし")?,
        "Content-Length: {}\r\n\r\n{body}",
        body.len()
    )?;
    let output = child.wait_with_output()?;
    let data = std::str::from_utf8(&output.stdout)?;
    let (header, rest) = data.split_once("\r\n\r\n").ok_or("DAP ヘッダーなし")?;
    let len: usize = header
        .strip_prefix("Content-Length: ")
        .ok_or("DAP 長さなし")?
        .parse()?;
    let reply: Value = serde_json::from_str(rest.get(..len).ok_or("DAP 応答の長さ不一致")?)?;
    if !output.status.success()
        || reply["command"] != "initialize"
        || reply["success"] != true
        || reply["body"]["supportsConfigurationDoneRequest"] != true
    {
        return Err(format!("デバッガの初期化に失敗 {reply}").into());
    }
    Ok(())
}

pub fn run(repository: &Path) -> Result<()> {
    let temp = tempfile::Builder::new()
        .prefix("reml-distribution-")
        .tempdir()?;
    let work = temp.path().canonicalize()?;
    let repository = repository.canonicalize()?;
    let package = if let Some(root) = env::var_os("REML_DISTRIBUTION_DIR") {
        PathBuf::from(root).canonicalize()?
    } else {
        work.join("toolchain")
    };
    if package.starts_with(&repository) || work.starts_with(&repository) {
        return Err("配布先と作業場所はソースツリーの外に置いてください".into());
    }
    if env::var_os("REML_DISTRIBUTION_DIR").is_none() {
        Toolchain::development(&repository)?.stage(&package)?;
    }
    let tools = Toolchain::package(&package)?;
    let dap = installed(&package, &format!("bin/{}", binary("reml_mir_dap")))?;
    let version = tools
        .command()
        .current_dir(&work)
        .arg("--version")
        .output()?;
    if !version.status.success() || version.stdout.is_empty() {
        return Err("配布した CLI の版を取得できません".into());
    }
    println!(
        "distribution.version {}",
        String::from_utf8_lossy(&version.stdout).trim()
    );
    let mut standalone = Command::new(dap);
    tools.configure(&mut standalone);
    debugger(standalone, &work)?;
    let mut integrated = tools.command();
    integrated.args(["debug", "--dap"]);
    debugger(integrated, &work)?;
    println!("distribution.dap 単独起動と CLI 経由の応答が一致");
    let source = "tests/examples/execution/scalar_zero.reml";
    fs::copy(repository.join(source), work.join("main.reml"))?;
    let mir = tools
        .command()
        .current_dir(&work)
        .args(["run", "--engine", "mir", "main.reml"])
        .output()?;
    if !mir.status.success() {
        return Err(format!("distribution.mir {}", String::from_utf8_lossy(&mir.stderr)).into());
    }
    // 指定したフロントエンドを起動できないときに、開発用の実行ファイルへ戻らないことを確かめる。
    let absent = tools
        .command()
        .env("REML_FRONTEND", work.join("missing-frontend"))
        .current_dir(&work)
        .args(["run", "--engine", "mir", "main.reml"])
        .output()?;
    if absent.status.success()
        || !String::from_utf8_lossy(&absent.stderr).contains("execution.mir.frontend_unavailable")
    {
        return Err(format!(
            "配布ファイル不足時の拒否が不正です {}",
            String::from_utf8_lossy(&absent.stderr)
        )
        .into());
    }
    println!("distribution.mir {source} とフロントエンド不足時の拒否");
    // 起動した比較器だけがリポジトリ内の一覧を読む。各 CLI の入力と作業場所は外部に限定する。
    let compare = work.join("compare");
    for mode in ["public-smoke", "replay"] {
        let mut comparison = Command::new(env::current_exe()?);
        tools.configure(&mut comparison);
        let status = comparison
            .current_dir(&repository)
            .env("REML_COMPARE_ISOLATED", "1")
            .args(["mlir-compare", mode])
            .arg(&compare)
            .status()?;
        if !status.success() {
            return Err(format!("distribution.{mode} {status}").into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_packaged_tools_cannot_fall_back_to_the_checkout() {
        let directory = tempfile::tempdir().unwrap();
        assert!(Toolchain::package(directory.path()).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn tools_linked_outside_the_package_are_rejected() {
        let directory = tempfile::tempdir().unwrap();
        let outside = tempfile::NamedTempFile::new().unwrap();
        std::os::unix::fs::symlink(outside.path(), directory.path().join("reml")).unwrap();
        let root = directory.path().canonicalize().unwrap();
        assert!(installed(&root, "reml").is_err());
    }
}
