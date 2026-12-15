//! Emits normalized LSP settings with separate state for discovery and loading, JSON conversion, and writing.
use super::lsp_settings::{detect_lsp_config_path, load_lsp_config_normalized_json};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub(super) fn emit_lsp_config(output_path: Option<&PathBuf>) {
    if let Some(output_path) = output_path {
        if let Some((_config_path, payload)) = read_normalized_config() {
            match serde_json::to_string_pretty(&payload) {
                Ok(body) => write_payload(output_path, body),
                Err(_) => eprintln!("[LSP] 設定の JSON 変換に失敗しました"),
            }
        }
    }
}

fn read_normalized_config() -> Option<(PathBuf, Value)> {
    if let Some(path) = detect_lsp_config_path() {
        match load_lsp_config_normalized_json(&path) {
            Ok(payload) => Some((path, payload)),
            Err(err) => {
                eprintln!("[LSP] 設定の読み込みに失敗しました: {err}");
                None
            }
        }
    } else {
        eprintln!("[LSP] 設定パスが見つからないため --emit-lsp-config をスキップしました");
        None
    }
}

fn write_payload(output_path: &Path, body: String) {
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            if let Err(err) = std::fs::create_dir_all(parent) {
                eprintln!("[LSP] 設定出力先の作成に失敗しました: {err}");
            }
        }
    }
    if let Err(err) = std::fs::write(output_path, body) {
        eprintln!("[LSP] 設定の出力に失敗しました: {err}");
    }
}
