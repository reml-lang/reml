use std::process::Command;

const HELPER: &str = "module helper

pub type Holder<T> = | Holder(T)

pub struct Rect { width: int }

impl Rect {
  pub fn scaled(&self, by: int) -> int = self.width * by
  pub prop twice: int = self.width * 2
}

impl<T> Holder<T> {
  pub fn weight(&self, by: int = 1, plus extra: int = 2) -> int = by + extra
}

pub fn rect() -> Rect = Rect { width: 3 }

pub fn held() -> Holder<int> = Holder(1)
";

const MAIN: &str = "module main

use package.helper as helper

fn main() -> int = helper.rect().scaled(10) + helper.rect().twice + helper.held().weight(plus: 3)
";

#[test]
fn inherent_members_of_another_module_run_on_mir_and_aot() {
    let root = std::env::temp_dir().join(format!("reml-inherent-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("reml.toml"),
        "[package]\nname = \"inherent-members\"\nversion = \"0.1.0\"\n\n[build]\nentry = \"main.reml\"\nsource_root = \".\"\n",
    )
    .unwrap();
    std::fs::write(root.join("helper.reml"), HELPER).unwrap();
    std::fs::write(root.join("main.reml"), MAIN).unwrap();
    for engine in ["mir", "aot"] {
        let result = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine])
            .arg(&root)
            .output()
            .unwrap();
        assert_eq!(
            result.status.code(),
            Some(40),
            "{engine}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    std::fs::remove_dir_all(root).unwrap();
}
