use std::path::PathBuf;

use crate::protocol::{OpenDocumentResult, SaveDocumentResult};

pub fn open(path: &str) -> Result<OpenDocumentResult, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("ファイルパスが空です。".to_string());
    }

    let candidate = PathBuf::from(trimmed);
    let metadata = std::fs::metadata(&candidate)
        .map_err(|err| format!("ファイルを参照できません: {trimmed} ({err})"))?;
    if !metadata.is_file() {
        return Err(format!("ファイルを指定してください: {trimmed}"));
    }

    let canonical = candidate
        .canonicalize()
        .map_err(|err| format!("ファイルパスの解決に失敗しました: {trimmed} ({err})"))?;
    let content = std::fs::read_to_string(&canonical)
        .map_err(|err| format!("UTF-8 テキストとして読み込めません: {trimmed} ({err})"))?;

    Ok(OpenDocumentResult {
        path: canonical.to_string_lossy().to_string(),
        content,
    })
}

pub fn save(path: &str, content: &str) -> Result<SaveDocumentResult, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("ファイルパスが空です。".to_string());
    }

    let candidate = PathBuf::from(trimmed);
    let metadata = std::fs::metadata(&candidate)
        .map_err(|err| format!("ファイルを参照できません: {trimmed} ({err})"))?;
    if !metadata.is_file() {
        return Err(format!("ファイルを指定してください: {trimmed}"));
    }

    let canonical = candidate
        .canonicalize()
        .map_err(|err| format!("ファイルパスの解決に失敗しました: {trimmed} ({err})"))?;
    std::fs::write(&canonical, content).map_err(|err| {
        format!(
            "ファイル保存に失敗しました: {} ({err})",
            canonical.display()
        )
    })?;

    Ok(SaveDocumentResult {
        path: canonical.to_string_lossy().to_string(),
    })
}
