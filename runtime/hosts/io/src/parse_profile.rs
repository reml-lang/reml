//! 解析の計測結果をファイルへ出力する。親ディレクトリの作成を先に試みる。

use super::{ParserProfile, Path};
use std::fs;

pub(super) fn write_profile(profile: &ParserProfile, path: &Path) -> std::io::Result<()> {
    create_parent(path)?;
    let body = serde_json::to_string_pretty(&profile.to_json())?;
    fs::write(path, body)
}

fn create_parent(path: &Path) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    Ok(())
}
