//! 追跡するテキストとリンク先に端末固有の値を持ち込まない。
use std::{error::Error, fs, path::Path, process::Command};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn reason(path: &str, line: &str) -> Option<&'static str> {
    if let Some((dir, name)) = path.rsplit_once('/') {
        if (dir == ".reml/plugins" || dir.ends_with("/.reml/plugins"))
            && matches!(
                name,
                "installed.json" | "installed.lock" | "development.json" | "development.lock"
            )
        {
            return Some("インストール結果は試験用ディレクトリで生成してください");
        }
    }
    // コンパイラ本の相対化例。合本と分冊で同じ例だけを許す。
    let book = matches!(
        path,
        "docs/books/compiler/book.md"
            | "docs/books/compiler/volumes/V18-runtime-dsl-embedded-lsp-test-dsl.md"
            | "docs/books/compiler/volumes/V15-runtime-stdlib-io-path-time.md"
    );
    if !line.contains('/') && !line.contains('\\') && !line.contains('-') {
        return None;
    }
    let mut normalized;
    let mut text = line;
    if line.contains('\\') {
        // JSON や正規表現でエスケープされた区切りも、パスとして照合する。
        normalized = line
            .replace("\\/", "/")
            .replace("\\\\", "/")
            .replace('\\', "/");
        text = &normalized;
    }
    if book && (text.contains("/Users/") || text.contains("/users/")) {
        normalized = text
            .replace(concat!("/Users/", "a/reml/..."), "")
            .replace(concat!("C:/Users/", "A`"), "")
            .replace(concat!("c:/users/", "B`"), "");
        text = &normalized;
    }
    for marker in ["/Users/", "/home/", "/Volumes/", "/users/"] {
        if text.match_indices(marker).any(|(i, _)| {
            let prefix = &text[..i];
            let rest = &text[i + marker.len()..];
            // URL のパスや相対パスの一部分はホームディレクトリではない。
            !prefix.ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '.')
                && rest.starts_with(|c: char| {
                    c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '%')
                })
        }) {
            return Some("個人の絶対パスを相対パスか試験用の値に変更してください");
        }
    }
    if text.len() >= 36 && text.contains('-') && (text.contains("uid") || text.contains("UID")) {
        let lower = text.to_ascii_lowercase();
        if [
            "volume uuid",
            "volume_uuid",
            "volumeuuid",
            "volume-uuid",
            "disk_uuid",
            "diskuuid",
        ]
        .iter()
        .any(|name| lower.contains(name))
            && lower
                .split(|c: char| !c.is_ascii_hexdigit() && c != '-')
                .any(|s| s.len() == 36 && s.split('-').map(str::len).eq([8, 4, 4, 4, 12]))
        {
            return Some("ディスクの識別値を個人設定に移してください");
        }
    }
    None
}

fn inspect(path: &str, bytes: &[u8]) -> Result<usize> {
    if let Some(message) = reason(path, path) {
        eprintln!("{path}:1 {message}");
        return Ok(1);
    }
    if bytes.contains(&0) {
        return Ok(0);
    }
    let mut count = 0;
    for (index, line) in String::from_utf8_lossy(bytes).lines().enumerate() {
        if let Some(message) = reason(path, line) {
            eprintln!("{path}:{} {message}", index + 1);
            count += 1;
        }
    }
    Ok(count)
}

fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new("git").current_dir(root).args(args).output()?;
    if !output.status.success() {
        return Err("追跡対象の取得に失敗しました".into());
    }
    Ok(output.stdout)
}

pub fn run(root: &Path) -> Result<()> {
    let root = &root.canonicalize()?;
    let list = git(root, &["ls-files", "--stage", "-z"])?;
    let deleted = git(root, &["ls-files", "--deleted", "-z"])?;
    let removed: std::collections::HashSet<_> = std::str::from_utf8(&deleted)?
        .split_terminator('\0')
        .collect();
    let mut files = 0;
    let mut failures = 0;
    for entry in std::str::from_utf8(&list)?.split_terminator('\0') {
        let (meta, path) = entry.split_once('\t').ok_or("追跡情報が不正です")?;
        if !meta.ends_with(" 0") {
            return Err(format!("{path} の競合を解消してください").into());
        }
        let full = root.join(path);
        if removed.contains(path) || meta.starts_with("160000 ") {
            continue;
        }
        let parent = full.parent().ok_or("親ディレクトリがありません")?;
        if parent.canonicalize()? != parent {
            return Err(format!("{path} の親ディレクトリがリンクです").into());
        }
        let info = fs::symlink_metadata(&full)
            .map_err(|_| format!("{path} を確認できません。削除もステージしてください"))?;
        let bytes = if info.file_type().is_symlink() {
            fs::read_link(&full)?
                .to_string_lossy()
                .into_owned()
                .into_bytes()
        } else if info.is_file() {
            fs::read(&full).map_err(|_| format!("{path} を読み込めません"))?
        } else {
            return Err(format!("{path} は通常ファイルでもリンクでもありません").into());
        };
        failures += inspect(path, &bytes)?;
        files += 1;
    }
    // ステージ後に作業コピーだけを直した場合も検出する。
    let staged = git(
        root,
        &[
            "diff",
            "--cached",
            "--name-only",
            "--diff-filter=ACMRT",
            "-z",
        ],
    )?;
    for path in std::str::from_utf8(&staged)?.split_terminator('\0') {
        let bytes = git(root, &["show", &format!(":{path}")])?;
        failures += inspect(path, &bytes)?;
    }
    if files == 0 || failures > 0 {
        return Err(format!("端末固有の情報の検査に失敗。対象{files}件、指摘{failures}件").into());
    }
    println!("端末固有の情報を検査しました（{files}ファイル）");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detects_local_values() {
        for sample in [
            concat!("file:///", "Users/", "sample/work"),
            concat!(r"\/Users\/", r"sample\/work"),
            concat!("/", "home/", "sample/file"),
            concat!("/", "Volumes/", "test-disk/root"),
            concat!("C:", "\\Users", "\\sample\\work"),
            concat!("volume_uuid = ", "00000000-0000-", "0000-0000-000000000000"),
        ] {
            assert!(reason("input", sample).is_some());
        }
        for name in [
            "installed.json",
            "installed.lock",
            "development.json",
            "development.lock",
        ] {
            assert_eq!(
                inspect(&format!("demo/.reml/plugins/{name}"), b"").unwrap(),
                1
            );
        }
    }
    #[test]
    fn preserves_portable_examples() {
        assert!(reason(".reml/targets/native.json", "file:///workspace/path").is_none());
        assert!(reason("manual", "https://example.org/home/guide").is_none());
        let sample = concat!("/", "Users/a/reml/...");
        assert!(reason("docs/books/compiler/book.md", sample).is_none());
        assert!(reason("fixture", sample).is_some());
        assert_eq!(inspect("binary", b"\0data").unwrap(), 0);
    }
}
