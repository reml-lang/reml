//! LSP サーバープロセスの起動・停止・再起動を管理する。

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// LSP 起動時に利用するコマンド設定を表す。
#[derive(Debug, Clone)]
pub struct LspCommandConfig {
    /// 実行ファイル名または絶対パス。
    pub program: String,
    /// 実行時に渡す追加引数。
    pub args: Vec<String>,
}

impl Default for LspCommandConfig {
    fn default() -> Self {
        resolve_command_config()
    }
}

/// 現在の LSP プロセス状態を UI へ返す。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspProcessState {
    /// LSP が起動中かどうか。
    pub running: bool,
    /// 起動中プロセスの PID。停止中は `None`。
    pub pid: Option<u32>,
    /// LSP ワークスペースルート（絶対パス）。
    pub workspace_root: Option<String>,
    /// 利用中の実行ファイル名またはパス。
    pub command: String,
    /// 利用中の引数。
    pub args: Vec<String>,
    /// initialize result から抽出した server capabilities。
    pub capabilities: LspServerCapabilities,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LspServerCapabilities {
    pub hover: bool,
    pub definition: bool,
    pub references: bool,
    pub document_symbols: bool,
    pub rename: bool,
    pub formatting: bool,
    pub range_formatting: bool,
    pub code_actions: bool,
    pub completion: bool,
    pub semantic_tokens: bool,
    pub inlay_hints: bool,
    pub signature_help: bool,
    pub workspace_symbols: bool,
    pub semantic_token_types: Vec<String>,
    pub semantic_token_modifiers: Vec<String>,
}

/// 停止操作の結果を表す。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspStopResult {
    /// 停止済みなら `true`。
    pub stopped: bool,
    /// 停止対象プロセスの PID。
    pub previous_pid: Option<u32>,
}

/// `didOpen` / `didChange` / `didSave` 通知の結果を表す。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspDocumentSyncResult {
    /// 対象ドキュメント URI（`file://...`）。
    pub uri: String,
    /// 通知時点のドキュメントバージョン。
    pub version: i32,
    /// 送信した LSP メソッド名。
    pub method: String,
}

/// hover 応答の最小表現。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspHoverResult {
    /// 対象ドキュメント URI。
    pub uri: String,
    /// 要求位置（行）。
    pub line: u32,
    /// 要求位置（列）。
    pub character: u32,
    /// hover 本文。`None` は hover なし。
    pub contents: Option<String>,
    /// サーバーが返した範囲。
    pub range: Option<LspRange>,
}

/// 定義ジャンプ先の位置情報。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LspDefinitionLocation {
    /// 定義先 URI。
    pub uri: String,
    /// 定義先範囲。
    pub range: LspRange,
}

/// `textDocument/definition` 応答の最小表現。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspDefinitionResult {
    /// リクエスト元 URI。
    pub uri: String,
    /// 要求位置（行）。
    pub line: u32,
    /// 要求位置（列）。
    pub character: u32,
    /// 定義候補一覧。
    pub locations: Vec<LspDefinitionLocation>,
}

/// `textDocument/references` 応答の最小表現。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspReferencesResult {
    /// リクエスト元 URI。
    pub uri: String,
    /// 要求位置（行）。
    pub line: u32,
    /// 要求位置（列）。
    pub character: u32,
    /// 参照位置一覧。
    pub locations: Vec<LspDefinitionLocation>,
}

/// document symbol の最小表現。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LspDocumentSymbolItem {
    /// symbol 名。
    pub name: String,
    /// LSP SymbolKind。
    pub kind: Option<u32>,
    /// symbol 全体範囲。
    pub range: LspRange,
    /// 選択範囲。
    pub selection_range: LspRange,
    /// 子 symbol。
    pub children: Vec<LspDocumentSymbolItem>,
}

/// `textDocument/documentSymbol` 応答の最小表現。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspDocumentSymbolsResult {
    /// 対象 URI。
    pub uri: String,
    /// symbol 一覧。
    pub symbols: Vec<LspDocumentSymbolItem>,
}

/// `textDocument/rename` 応答を raw WorkspaceEdit として保持する。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspRenameResult {
    pub uri: String,
    pub line: u32,
    pub character: u32,
    pub edit: Option<Value>,
}

/// `textDocument/formatting` 応答を raw TextEdit 配列として保持する。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspFormattingResult {
    pub uri: String,
    pub edits: Vec<Value>,
}

/// `textDocument/codeAction` 応答を raw CodeAction 配列として保持する。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspCodeActionsResult {
    pub uri: String,
    pub line: u32,
    pub character: u32,
    pub actions: Vec<Value>,
}

/// `reml/commandDryRun` 応答を raw payload として保持する。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspCommandDryRunResult {
    pub command: String,
    pub result: Option<Value>,
}

/// 補完候補の最小表現。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LspCompletionItem {
    /// 候補ラベル。
    pub label: String,
    /// 補足情報。
    pub detail: Option<String>,
    /// ドキュメント説明。
    pub documentation: Option<String>,
    /// 挿入文字列。
    pub insert_text: Option<String>,
    pub filter_text: Option<String>,
    pub sort_text: Option<String>,
    pub text_edit: Option<LspCompletionEdit>,
    #[serde(default)]
    pub additional_text_edits: Vec<LspCompletionEdit>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LspCompletionEdit {
    pub range: LspRange,
    pub new_text: String,
}

/// `textDocument/completion` 応答の最小表現。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspCompletionResult {
    /// リクエスト元 URI。
    pub uri: String,
    /// 要求位置（行）。
    pub line: u32,
    /// 要求位置（列）。
    pub character: u32,
    /// 補完候補一覧。
    pub items: Vec<LspCompletionItem>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspRawResult {
    pub method: String,
    pub result: Option<Value>,
}

/// LSP の Position 表現。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LspPosition {
    /// 0-origin 行番号。
    pub line: u32,
    /// 0-origin 列番号。
    pub character: u32,
}

/// LSP の Range 表現。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LspRange {
    /// 開始位置。
    pub start: LspPosition,
    /// 終了位置。
    pub end: LspPosition,
}

/// Problems パネルに渡す単一診断。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LspDiagnosticItem {
    /// 診断範囲。
    pub range: LspRange,
    /// LSP severity（1-4）。
    pub severity: Option<u8>,
    /// 診断コード。
    pub code: Option<Value>,
    /// 診断発生元。
    pub source: Option<String>,
    /// 診断メッセージ。
    pub message: String,
}

/// `textDocument/publishDiagnostics` 通知の最小表現。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LspDiagnosticsEvent {
    /// 通知対象 URI。
    pub uri: String,
    /// 診断一覧。
    pub diagnostics: Vec<LspDiagnosticItem>,
    /// 任意のドキュメントバージョン。
    pub version: Option<i32>,
}

#[derive(Debug, Clone)]
struct LspResponseEnvelope {
    id: u64,
    result: Option<Value>,
    error: Option<Value>,
}

/// 単一ワークスペース向けの LSP プロセス管理を担う。
#[derive(Debug)]
pub struct LspProcessManager {
    command: LspCommandConfig,
    initialize_on_start: bool,
    child: Option<Child>,
    workspace_root: Option<PathBuf>,
    document_versions: HashMap<String, i32>,
    diagnostics_rx: Option<Receiver<LspDiagnosticsEvent>>,
    responses_rx: Option<Receiver<LspResponseEnvelope>>,
    pending_responses: HashMap<u64, LspResponseEnvelope>,
    next_request_id: u64,
    started_at: Option<SystemTime>,
    capabilities: LspServerCapabilities,
}

impl Default for LspProcessManager {
    fn default() -> Self {
        Self {
            command: LspCommandConfig::default(),
            initialize_on_start: true,
            child: None,
            workspace_root: None,
            document_versions: HashMap::new(),
            diagnostics_rx: None,
            responses_rx: None,
            pending_responses: HashMap::new(),
            next_request_id: 1,
            started_at: None,
            capabilities: LspServerCapabilities::default(),
        }
    }
}

impl LspProcessManager {
    /// コマンド設定を注入してマネージャーを生成する。
    #[allow(dead_code)]
    pub fn with_command(command: LspCommandConfig) -> Self {
        Self {
            command,
            initialize_on_start: false,
            child: None,
            workspace_root: None,
            document_versions: HashMap::new(),
            diagnostics_rx: None,
            responses_rx: None,
            pending_responses: HashMap::new(),
            next_request_id: 1,
            started_at: None,
            capabilities: LspServerCapabilities::default(),
        }
    }

    /// LSP を起動し、現在状態を返す。
    pub fn start(&mut self, workspace_root: &str) -> Result<LspProcessState, String> {
        let canonical_root = validate_workspace_root(workspace_root)?;
        self.refresh_terminated_child()?;

        if let Some(existing_root) = &self.workspace_root {
            if existing_root == &canonical_root && self.child.is_some() {
                return Ok(self.current_state());
            }
        }

        if self.child.is_some() {
            self.stop()?;
        }

        let mut command = Command::new(&self.command.program);
        command
            .args(self.command.args.iter())
            .current_dir(&canonical_root)
            .env("REML_WORKSPACE_ROOT", canonical_root.as_os_str())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let child = command.spawn().map_err(|err| {
            format!(
                "LSP サーバーを起動できませんでした: command={} args={:?} ({err})",
                self.command.program, self.command.args
            )
        })?;
        self.workspace_root = Some(canonical_root);
        self.document_versions.clear();
        self.diagnostics_rx = None;
        self.responses_rx = None;
        self.pending_responses.clear();
        self.next_request_id = 1;
        self.started_at = Some(SystemTime::now());
        self.capabilities = LspServerCapabilities::default();
        self.child = Some(child);
        self.attach_message_reader()?;
        if self.initialize_on_start {
            if let Err(error) = self.initialize_lsp_session() {
                let _ = self.stop();
                return Err(error);
            }
        }

        Ok(self.current_state())
    }

    /// LSP を停止する。
    pub fn stop(&mut self) -> Result<LspStopResult, String> {
        self.refresh_terminated_child()?;

        let mut stopped = true;
        let previous_pid = self.child.as_ref().map(Child::id);
        if let Some(mut child) = self.child.take() {
            stopped = terminate_child(&mut child)?;
        }

        self.workspace_root = None;
        self.document_versions.clear();
        self.diagnostics_rx = None;
        self.responses_rx = None;
        self.pending_responses.clear();
        self.next_request_id = 1;
        self.started_at = None;
        self.capabilities = LspServerCapabilities::default();
        Ok(LspStopResult {
            stopped,
            previous_pid,
        })
    }

    /// LSP を再起動する。
    #[allow(dead_code)]
    pub fn restart(&mut self, workspace_root: &str) -> Result<LspProcessState, String> {
        let _ = self.stop()?;
        self.start(workspace_root)
    }

    /// 現在保持している状態を返す。
    pub fn state(&mut self) -> Result<LspProcessState, String> {
        self.refresh_terminated_child()?;
        Ok(self.current_state())
    }

    /// `textDocument/didOpen` を送信する。
    pub fn notify_did_open(
        &mut self,
        path: &str,
        content: &str,
        language_id: &str,
    ) -> Result<LspDocumentSyncResult, String> {
        self.refresh_terminated_child()?;
        let canonical_path = validate_document_path(path)?;
        let uri = to_file_uri(&canonical_path);
        let version = 1;
        self.document_versions.insert(uri.clone(), version);

        let normalized_language_id = {
            let trimmed = language_id.trim();
            if trimmed.is_empty() {
                "reml"
            } else {
                trimmed
            }
        };
        self.send_notification(
            "textDocument/didOpen",
            json!({
                "textDocument": {
                    "uri": uri,
                    "languageId": normalized_language_id,
                    "version": version,
                    "text": content,
                }
            }),
        )?;

        Ok(LspDocumentSyncResult {
            uri,
            version,
            method: "textDocument/didOpen".to_string(),
        })
    }

    /// `textDocument/didChange` を送信する。
    pub fn notify_did_change(
        &mut self,
        path: &str,
        content: &str,
    ) -> Result<LspDocumentSyncResult, String> {
        self.refresh_terminated_child()?;
        let canonical_path = validate_document_path(path)?;
        let uri = to_file_uri(&canonical_path);
        let version = self.bump_document_version(&uri);

        self.send_notification(
            "textDocument/didChange",
            json!({
                "textDocument": {
                    "uri": uri,
                    "version": version,
                },
                "contentChanges": [
                    {
                        "text": content,
                    }
                ]
            }),
        )?;

        Ok(LspDocumentSyncResult {
            uri,
            version,
            method: "textDocument/didChange".to_string(),
        })
    }

    /// `textDocument/didSave` を送信する。
    pub fn notify_did_save(
        &mut self,
        path: &str,
        content: Option<&str>,
    ) -> Result<LspDocumentSyncResult, String> {
        self.refresh_terminated_child()?;
        let canonical_path = validate_document_path(path)?;
        let uri = to_file_uri(&canonical_path);
        let version = *self.document_versions.entry(uri.clone()).or_insert(1);

        let params = if let Some(text) = content {
            json!({
                "textDocument": { "uri": uri },
                "text": text,
            })
        } else {
            json!({
                "textDocument": { "uri": uri },
            })
        };
        self.send_notification("textDocument/didSave", params)?;

        Ok(LspDocumentSyncResult {
            uri,
            version,
            method: "textDocument/didSave".to_string(),
        })
    }

    /// `textDocument/didClose` を送信する。
    pub fn notify_did_close(&mut self, path: &str) -> Result<LspDocumentSyncResult, String> {
        self.refresh_terminated_child()?;
        let canonical_path = validate_document_path(path)?;
        let uri = to_file_uri(&canonical_path);
        let version = self.document_versions.remove(&uri).unwrap_or(1);

        self.send_notification(
            "textDocument/didClose",
            json!({
                "textDocument": {
                    "uri": uri,
                }
            }),
        )?;

        Ok(LspDocumentSyncResult {
            uri,
            version,
            method: "textDocument/didClose".to_string(),
        })
    }

    /// `textDocument/hover` を送信し、結果を待機する。
    pub fn request_hover(
        &mut self,
        path: &str,
        line: u32,
        character: u32,
    ) -> Result<LspHoverResult, String> {
        let started = Instant::now();
        self.refresh_terminated_child()?;
        let canonical_path = validate_document_path(path)?;
        let uri = to_file_uri(&canonical_path);

        let request_id = self.send_request(
            "textDocument/hover",
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": line, "character": character },
            }),
        )?;
        let response = match self.wait_for_response(request_id, Duration::from_millis(1500)) {
            Ok(response) => response,
            Err(error) => {
                log_lsp_response_time("textDocument/hover", started.elapsed(), false);
                return Err(error);
            }
        };
        if let Some(error) = response.error {
            log_lsp_response_time("textDocument/hover", started.elapsed(), false);
            return Err(format!("hover リクエストが失敗しました: {error}"));
        }

        let (contents, range) = parse_hover_result(response.result);
        log_lsp_response_time("textDocument/hover", started.elapsed(), true);
        Ok(LspHoverResult {
            uri,
            line,
            character,
            contents,
            range,
        })
    }

    /// `textDocument/definition` を送信し、結果を待機する。
    pub fn request_definition(
        &mut self,
        path: &str,
        line: u32,
        character: u32,
    ) -> Result<LspDefinitionResult, String> {
        let started = Instant::now();
        self.refresh_terminated_child()?;
        let canonical_path = validate_document_path(path)?;
        let uri = to_file_uri(&canonical_path);

        let request_id = self.send_request(
            "textDocument/definition",
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": line, "character": character },
            }),
        )?;
        let response = match self.wait_for_response(request_id, Duration::from_millis(1500)) {
            Ok(response) => response,
            Err(error) => {
                log_lsp_response_time("textDocument/definition", started.elapsed(), false);
                return Err(error);
            }
        };
        if let Some(error) = response.error {
            log_lsp_response_time("textDocument/definition", started.elapsed(), false);
            return Err(format!("definition リクエストが失敗しました: {error}"));
        }

        let locations = parse_definition_result(response.result);
        log_lsp_response_time("textDocument/definition", started.elapsed(), true);
        Ok(LspDefinitionResult {
            uri,
            line,
            character,
            locations,
        })
    }

    /// `textDocument/references` を送信し、結果を待機する。
    pub fn request_references(
        &mut self,
        path: &str,
        line: u32,
        character: u32,
    ) -> Result<LspReferencesResult, String> {
        let started = Instant::now();
        self.refresh_terminated_child()?;
        let canonical_path = validate_document_path(path)?;
        let uri = to_file_uri(&canonical_path);

        let request_id = self.send_request(
            "textDocument/references",
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": line, "character": character },
                "context": { "includeDeclaration": true },
            }),
        )?;
        let response = match self.wait_for_response(request_id, Duration::from_millis(1500)) {
            Ok(response) => response,
            Err(error) => {
                log_lsp_response_time("textDocument/references", started.elapsed(), false);
                return Err(error);
            }
        };
        if let Some(error) = response.error {
            log_lsp_response_time("textDocument/references", started.elapsed(), false);
            return Err(format!("references リクエストが失敗しました: {error}"));
        }

        let locations = parse_definition_result(response.result);
        log_lsp_response_time("textDocument/references", started.elapsed(), true);
        Ok(LspReferencesResult {
            uri,
            line,
            character,
            locations,
        })
    }

    /// `textDocument/documentSymbol` を送信し、結果を待機する。
    pub fn request_document_symbols(
        &mut self,
        path: &str,
    ) -> Result<LspDocumentSymbolsResult, String> {
        let started = Instant::now();
        self.refresh_terminated_child()?;
        let canonical_path = validate_document_path(path)?;
        let uri = to_file_uri(&canonical_path);

        let request_id = self.send_request(
            "textDocument/documentSymbol",
            json!({
                "textDocument": { "uri": uri },
            }),
        )?;
        let response = match self.wait_for_response(request_id, Duration::from_millis(1500)) {
            Ok(response) => response,
            Err(error) => {
                log_lsp_response_time("textDocument/documentSymbol", started.elapsed(), false);
                return Err(error);
            }
        };
        if let Some(error) = response.error {
            log_lsp_response_time("textDocument/documentSymbol", started.elapsed(), false);
            return Err(format!("documentSymbol リクエストが失敗しました: {error}"));
        }

        let symbols = parse_document_symbols_result(response.result);
        log_lsp_response_time("textDocument/documentSymbol", started.elapsed(), true);
        Ok(LspDocumentSymbolsResult { uri, symbols })
    }

    /// `textDocument/rename` を送信し、raw WorkspaceEdit を返す。
    pub fn request_rename(
        &mut self,
        path: &str,
        line: u32,
        character: u32,
        new_name: &str,
    ) -> Result<LspRenameResult, String> {
        let started = Instant::now();
        self.refresh_terminated_child()?;
        let canonical_path = validate_document_path(path)?;
        let uri = to_file_uri(&canonical_path);

        let request_id = self.send_request(
            "textDocument/rename",
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": line, "character": character },
                "newName": new_name,
            }),
        )?;
        let response = self.wait_for_response(request_id, Duration::from_millis(1500))?;
        if let Some(error) = response.error {
            log_lsp_response_time("textDocument/rename", started.elapsed(), false);
            return Err(format!("rename リクエストが失敗しました: {error}"));
        }
        log_lsp_response_time("textDocument/rename", started.elapsed(), true);
        Ok(LspRenameResult {
            uri,
            line,
            character,
            edit: response.result.filter(|value| !value.is_null()),
        })
    }

    /// `textDocument/formatting` を送信し、raw TextEdit 配列を返す。
    pub fn request_formatting(&mut self, path: &str) -> Result<LspFormattingResult, String> {
        let started = Instant::now();
        self.refresh_terminated_child()?;
        let canonical_path = validate_document_path(path)?;
        let uri = to_file_uri(&canonical_path);

        let request_id = self.send_request(
            "textDocument/formatting",
            json!({
                "textDocument": { "uri": uri },
                "options": { "tabSize": 2, "insertSpaces": true },
            }),
        )?;
        let response = self.wait_for_response(request_id, Duration::from_millis(1500))?;
        if let Some(error) = response.error {
            log_lsp_response_time("textDocument/formatting", started.elapsed(), false);
            return Err(format!("formatting リクエストが失敗しました: {error}"));
        }
        let edits = response
            .result
            .and_then(|value| value.as_array().cloned())
            .unwrap_or_default();
        log_lsp_response_time("textDocument/formatting", started.elapsed(), true);
        Ok(LspFormattingResult { uri, edits })
    }

    /// `textDocument/rangeFormatting` を送信し、raw TextEdit 配列を返す。
    pub fn request_range_formatting(
        &mut self,
        path: &str,
        start_line: u32,
        start_character: u32,
        end_line: u32,
        end_character: u32,
    ) -> Result<LspFormattingResult, String> {
        let started = Instant::now();
        self.refresh_terminated_child()?;
        let canonical_path = validate_document_path(path)?;
        let uri = to_file_uri(&canonical_path);

        let request_id = self.send_request(
            "textDocument/rangeFormatting",
            json!({
                "textDocument": { "uri": uri },
                "range": {
                    "start": { "line": start_line, "character": start_character },
                    "end": { "line": end_line, "character": end_character },
                },
                "options": { "tabSize": 2, "insertSpaces": true },
            }),
        )?;
        let response = self.wait_for_response(request_id, Duration::from_millis(1500))?;
        if let Some(error) = response.error {
            log_lsp_response_time("textDocument/rangeFormatting", started.elapsed(), false);
            return Err(format!("rangeFormatting リクエストが失敗しました: {error}"));
        }
        let edits = response
            .result
            .and_then(|value| value.as_array().cloned())
            .unwrap_or_default();
        log_lsp_response_time("textDocument/rangeFormatting", started.elapsed(), true);
        Ok(LspFormattingResult { uri, edits })
    }

    /// `textDocument/codeAction` を送信し、raw CodeAction 配列を返す。
    pub fn request_code_actions(
        &mut self,
        path: &str,
        line: u32,
        character: u32,
    ) -> Result<LspCodeActionsResult, String> {
        let started = Instant::now();
        self.refresh_terminated_child()?;
        let canonical_path = validate_document_path(path)?;
        let uri = to_file_uri(&canonical_path);

        let request_id = self.send_request(
            "textDocument/codeAction",
            json!({
                "textDocument": { "uri": uri },
                "range": {
                    "start": { "line": line, "character": character },
                    "end": { "line": line, "character": character },
                },
                "context": { "diagnostics": [] },
            }),
        )?;
        let response = self.wait_for_response(request_id, Duration::from_millis(1500))?;
        if let Some(error) = response.error {
            log_lsp_response_time("textDocument/codeAction", started.elapsed(), false);
            return Err(format!("codeAction リクエストが失敗しました: {error}"));
        }
        let actions = response
            .result
            .and_then(|value| value.as_array().cloned())
            .unwrap_or_default();
        log_lsp_response_time("textDocument/codeAction", started.elapsed(), true);
        Ok(LspCodeActionsResult {
            uri,
            line,
            character,
            actions,
        })
    }

    /// `textDocument/completion` を送信し、結果を待機する。
    pub fn request_completion(
        &mut self,
        path: &str,
        line: u32,
        character: u32,
    ) -> Result<LspCompletionResult, String> {
        let started = Instant::now();
        self.refresh_terminated_child()?;
        let canonical_path = validate_document_path(path)?;
        let uri = to_file_uri(&canonical_path);

        let request_id = self.send_request(
            "textDocument/completion",
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": line, "character": character },
            }),
        )?;
        let response = match self.wait_for_response(request_id, Duration::from_millis(1500)) {
            Ok(response) => response,
            Err(error) => {
                log_lsp_response_time("textDocument/completion", started.elapsed(), false);
                return Err(error);
            }
        };
        if let Some(error) = response.error {
            log_lsp_response_time("textDocument/completion", started.elapsed(), false);
            return Err(format!("completion リクエストが失敗しました: {error}"));
        }

        let items = parse_completion_result(response.result);
        log_lsp_response_time("textDocument/completion", started.elapsed(), true);
        Ok(LspCompletionResult {
            uri,
            line,
            character,
            items,
        })
    }

    pub fn request_signature_help(
        &mut self,
        path: &str,
        line: u32,
        character: u32,
    ) -> Result<LspRawResult, String> {
        self.request_position_raw("textDocument/signatureHelp", path, line, character)
    }

    pub fn request_inlay_hints(&mut self, path: &str) -> Result<LspRawResult, String> {
        let canonical_path = validate_document_path(path)?;
        let uri = to_file_uri(&canonical_path);
        let request_id = self.send_request(
            "textDocument/inlayHint",
            json!({
                "textDocument": { "uri": uri },
                "range": {
                    "start": { "line": 0, "character": 0 },
                    "end": { "line": 200000, "character": 0 },
                },
            }),
        )?;
        let response = self.wait_for_response(request_id, Duration::from_millis(1500))?;
        if let Some(error) = response.error {
            return Err(format!("inlayHint リクエストが失敗しました: {error}"));
        }
        Ok(LspRawResult {
            method: "textDocument/inlayHint".to_string(),
            result: response.result,
        })
    }

    pub fn request_semantic_tokens(&mut self, path: &str) -> Result<LspRawResult, String> {
        let canonical_path = validate_document_path(path)?;
        let uri = to_file_uri(&canonical_path);
        let request_id = self.send_request(
            "textDocument/semanticTokens/full",
            json!({ "textDocument": { "uri": uri } }),
        )?;
        let response = self.wait_for_response(request_id, Duration::from_millis(1500))?;
        if let Some(error) = response.error {
            return Err(format!("semanticTokens リクエストが失敗しました: {error}"));
        }
        Ok(LspRawResult {
            method: "textDocument/semanticTokens/full".to_string(),
            result: response.result,
        })
    }

    pub fn request_workspace_symbols(&mut self, query: &str) -> Result<LspRawResult, String> {
        let request_id = self.send_request("workspace/symbol", json!({ "query": query }))?;
        let response = self.wait_for_response(request_id, Duration::from_millis(1500))?;
        if let Some(error) = response.error {
            return Err(format!(
                "workspace/symbol リクエストが失敗しました: {error}"
            ));
        }
        Ok(LspRawResult {
            method: "workspace/symbol".to_string(),
            result: response.result,
        })
    }

    pub fn request_execute_command(
        &mut self,
        command: &str,
        arguments: Value,
    ) -> Result<LspRawResult, String> {
        let request_id = self.send_request(
            "workspace/executeCommand",
            json!({
                "command": command,
                "arguments": arguments.as_array().cloned().unwrap_or_default(),
            }),
        )?;
        let response = self.wait_for_response(request_id, Duration::from_millis(1500))?;
        if let Some(error) = response.error {
            return Err(format!(
                "workspace/executeCommand リクエストが失敗しました: {error}"
            ));
        }
        Ok(LspRawResult {
            method: "workspace/executeCommand".to_string(),
            result: response.result,
        })
    }

    pub fn request_command_dry_run(
        &mut self,
        command: &str,
        arguments: Value,
    ) -> Result<LspCommandDryRunResult, String> {
        let request_id = self.send_request(
            "reml/commandDryRun",
            json!({
                "command": command,
                "arguments": arguments.as_array().cloned().unwrap_or_default(),
            }),
        )?;
        let response = self.wait_for_response(request_id, Duration::from_millis(1500))?;
        if let Some(error) = response.error {
            return Err(format!(
                "reml/commandDryRun リクエストが失敗しました: {error}"
            ));
        }
        Ok(LspCommandDryRunResult {
            command: command.to_string(),
            result: response.result,
        })
    }

    fn request_position_raw(
        &mut self,
        method: &str,
        path: &str,
        line: u32,
        character: u32,
    ) -> Result<LspRawResult, String> {
        self.refresh_terminated_child()?;
        let canonical_path = validate_document_path(path)?;
        let uri = to_file_uri(&canonical_path);
        let request_id = self.send_request(
            method,
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": line, "character": character },
            }),
        )?;
        let response = self.wait_for_response(request_id, Duration::from_millis(1500))?;
        if let Some(error) = response.error {
            return Err(format!("{method} リクエストが失敗しました: {error}"));
        }
        Ok(LspRawResult {
            method: method.to_string(),
            result: response.result,
        })
    }

    /// 診断イベントをキューから取り出す。
    pub fn drain_diagnostics(&mut self) -> Vec<LspDiagnosticsEvent> {
        let Some(receiver) = self.diagnostics_rx.as_ref() else {
            return Vec::new();
        };

        let mut events = Vec::new();
        let mut disconnected = false;
        loop {
            match receiver.try_recv() {
                Ok(event) => events.push(event),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if disconnected {
            self.diagnostics_rx = None;
        }
        events
    }

    /// 既に終了した子プロセスを状態から除去する。
    fn refresh_terminated_child(&mut self) -> Result<(), String> {
        if let Some(child) = &mut self.child {
            match child.try_wait() {
                Ok(Some(_status)) => {
                    self.child = None;
                    self.workspace_root = None;
                    self.document_versions.clear();
                    self.diagnostics_rx = None;
                    self.responses_rx = None;
                    self.pending_responses.clear();
                    self.next_request_id = 1;
                    self.started_at = None;
                    self.capabilities = LspServerCapabilities::default();
                }
                Ok(None) => {}
                Err(err) => {
                    return Err(format!("LSP プロセス状態の確認に失敗しました: {err}"));
                }
            }
        }
        Ok(())
    }

    /// 現在状態を `LspProcessState` へ変換する。
    fn current_state(&self) -> LspProcessState {
        LspProcessState {
            running: self.child.is_some(),
            pid: self.child.as_ref().map(Child::id),
            workspace_root: self
                .workspace_root
                .as_ref()
                .map(|path| path.to_string_lossy().to_string()),
            command: self.command.program.clone(),
            args: self.command.args.clone(),
            capabilities: self.capabilities.clone(),
        }
    }

    /// ドキュメントバージョンを 1 増分して返す。
    fn bump_document_version(&mut self, uri: &str) -> i32 {
        let current = self.document_versions.entry(uri.to_string()).or_insert(0);
        *current += 1;
        *current
    }

    /// JSON-RPC 通知を LSP プロセス標準入力へ送信する。
    fn send_notification(&mut self, method: &str, params: Value) -> Result<(), String> {
        self.write_message(json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params,
        }))
    }

    /// JSON-RPC リクエストを送信し、採番した `id` を返す。
    fn send_request(&mut self, method: &str, params: Value) -> Result<u64, String> {
        let id = self.next_request_id;
        self.next_request_id = self.next_request_id.saturating_add(1);
        self.write_message(json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        }))?;
        Ok(id)
    }

    /// JSON payload を LSP フレームとして標準入力へ送る。
    fn write_message(&mut self, payload: Value) -> Result<(), String> {
        let child = self
            .child
            .as_mut()
            .ok_or_else(|| "LSP プロセスが起動していません。".to_string())?;
        let stdin = child
            .stdin
            .as_mut()
            .ok_or_else(|| "LSP 標準入力へ接続できません。".to_string())?;

        let payload = payload.to_string();
        let frame = format!("Content-Length: {}\r\n\r\n{}", payload.len(), payload);
        stdin
            .write_all(frame.as_bytes())
            .map_err(|err| format!("LSP メッセージ送信に失敗しました ({err})"))?;
        stdin
            .flush()
            .map_err(|err| format!("LSP メッセージフラッシュに失敗しました ({err})"))?;
        Ok(())
    }

    /// 指定 `id` のレスポンスを待機する。
    fn wait_for_response(
        &mut self,
        request_id: u64,
        timeout: Duration,
    ) -> Result<LspResponseEnvelope, String> {
        if let Some(found) = self.pending_responses.remove(&request_id) {
            return Ok(found);
        }

        let receiver = self
            .responses_rx
            .as_ref()
            .ok_or_else(|| "LSP 応答チャネルが初期化されていません。".to_string())?;

        let deadline = Instant::now() + timeout;
        let mut disconnected = false;
        loop {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let remain = deadline.saturating_duration_since(now);
            match receiver.recv_timeout(remain) {
                Ok(response) => {
                    if response.id == request_id {
                        return Ok(response);
                    }
                    self.pending_responses.insert(response.id, response);
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => break,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }

        if disconnected {
            self.responses_rx = None;
        }
        Err(format!("LSP 応答タイムアウト: request_id={request_id}"))
    }

    /// LSP stdout 監視スレッドを起動して通知/応答を受信する。
    fn attach_message_reader(&mut self) -> Result<(), String> {
        let child = self
            .child
            .as_mut()
            .ok_or_else(|| "LSP プロセスが起動していません。".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "LSP 標準出力へ接続できません。".to_string())?;

        let (diag_tx, diag_rx) = mpsc::channel();
        let (resp_tx, resp_rx) = mpsc::channel();
        self.diagnostics_rx = Some(diag_rx);
        self.responses_rx = Some(resp_rx);

        thread::spawn(move || {
            run_message_reader(stdout, diag_tx, resp_tx);
        });
        Ok(())
    }

    /// `initialize` と `initialized` を送信してセッションを確立する。
    fn initialize_lsp_session(&mut self) -> Result<(), String> {
        let workspace_root = self
            .workspace_root
            .as_ref()
            .ok_or_else(|| "LSP ワークスペース状態が初期化されていません。".to_string())?;
        let workspace_uri = to_file_uri(workspace_root.as_path());
        let workspace_name = workspace_root
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("workspace");
        let initialization_options = workspace_lsp_options(workspace_root)?;

        let request_id = self.send_request(
            "initialize",
            json!({
                "processId": std::process::id(),
                "clientInfo": {
                    "name": "reml_minimal_ide_tauri",
                    "version": env!("CARGO_PKG_VERSION"),
                },
                "rootUri": workspace_uri,
                "workspaceFolders": [
                    {
                        "uri": workspace_uri,
                        "name": workspace_name,
                    }
                ],
                "capabilities": {},
                "initializationOptions": initialization_options,
            }),
        )?;

        let response = self.wait_for_response(request_id, Duration::from_millis(5000))?;
        if let Some(error) = response.error {
            return Err(format!("LSP initialize リクエストが失敗しました: {error}"));
        }
        self.capabilities = parse_server_capabilities(response.result.as_ref());

        self.send_notification("initialized", json!({}))?;
        Ok(())
    }
}

fn parse_server_capabilities(result: Option<&Value>) -> LspServerCapabilities {
    let capabilities = result
        .and_then(|value| value.get("capabilities"))
        .and_then(Value::as_object);
    let Some(capabilities) = capabilities else {
        return LspServerCapabilities::default();
    };

    let semantic_legend = capabilities
        .get("semanticTokensProvider")
        .and_then(|value| value.get("legend"));
    LspServerCapabilities {
        hover: provider_enabled(capabilities.get("hoverProvider")),
        definition: provider_enabled(capabilities.get("definitionProvider")),
        references: provider_enabled(capabilities.get("referencesProvider")),
        document_symbols: provider_enabled(capabilities.get("documentSymbolProvider")),
        rename: provider_enabled(capabilities.get("renameProvider")),
        formatting: provider_enabled(capabilities.get("documentFormattingProvider")),
        range_formatting: provider_enabled(capabilities.get("documentRangeFormattingProvider")),
        code_actions: provider_enabled(capabilities.get("codeActionProvider")),
        completion: provider_enabled(capabilities.get("completionProvider")),
        semantic_tokens: provider_enabled(capabilities.get("semanticTokensProvider")),
        inlay_hints: provider_enabled(capabilities.get("inlayHintProvider")),
        signature_help: provider_enabled(capabilities.get("signatureHelpProvider")),
        workspace_symbols: provider_enabled(capabilities.get("workspaceSymbolProvider")),
        semantic_token_types: semantic_legend
            .and_then(|legend| legend.get("tokenTypes"))
            .and_then(Value::as_array)
            .map(|items| string_array(items.as_slice()))
            .unwrap_or_default(),
        semantic_token_modifiers: semantic_legend
            .and_then(|legend| legend.get("tokenModifiers"))
            .and_then(Value::as_array)
            .map(|items| string_array(items.as_slice()))
            .unwrap_or_default(),
    }
}

fn string_array(items: &[Value]) -> Vec<String> {
    items
        .iter()
        .filter_map(Value::as_str)
        .map(ToString::to_string)
        .collect()
}

fn provider_enabled(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Bool(enabled)) => *enabled,
        Some(Value::Object(_)) => true,
        _ => false,
    }
}

/// LSP リクエスト応答時間を backend log として出力する。
fn log_lsp_response_time(method: &str, duration: Duration, success: bool) {
    let timestamp_unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    let event_method = method.replace(['/', ':'], "_");
    let state = if success { "succeeded" } else { "failed" };
    let level = if success { "INFO" } else { "WARN" };

    eprintln!(
        "{}",
        json!({
            "timestamp_unix_ms": timestamp_unix_ms,
            "level": level,
            "channel": "backend",
            "event": format!("lsp.request.{event_method}.{state}"),
            "message": "LSP request timing",
            "meta": {
                "method": method,
                "duration_ms": duration.as_millis(),
                "success": success,
            }
        })
    );
}

/// LSP stdout から通知と応答を読み取り、チャネルへ流す。
fn run_message_reader(
    stdout: ChildStdout,
    diag_tx: mpsc::Sender<LspDiagnosticsEvent>,
    resp_tx: mpsc::Sender<LspResponseEnvelope>,
) {
    let mut reader = BufReader::new(stdout);
    loop {
        let message = match read_lsp_message(&mut reader) {
            Ok(Some(message)) => message,
            Ok(None) => break,
            Err(_) => break,
        };

        if let Some(event) = extract_publish_diagnostics(&message) {
            if diag_tx.send(event).is_err() {
                break;
            }
            continue;
        }
        if let Some(response) = extract_response(message) {
            if resp_tx.send(response).is_err() {
                break;
            }
        }
    }
}

/// LSP フレームを 1 件読み取り、JSON payload を返す。
fn read_lsp_message(reader: &mut BufReader<ChildStdout>) -> Result<Option<Value>, String> {
    let mut content_length: Option<usize> = None;
    let mut line = String::new();

    loop {
        line.clear();
        let read = reader
            .read_line(&mut line)
            .map_err(|err| format!("LSP ヘッダ読み取りに失敗しました: {err}"))?;
        if read == 0 {
            return Ok(None);
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((key, value)) = trimmed.split_once(':') {
            if key.eq_ignore_ascii_case("content-length") {
                let length = value.trim().parse::<usize>().map_err(|err| {
                    format!("LSP Content-Length の解析に失敗しました: {value} ({err})")
                })?;
                content_length = Some(length);
            }
        }
    }

    let length =
        content_length.ok_or_else(|| "LSP Content-Length が見つかりません。".to_string())?;
    let mut payload = vec![0u8; length];
    reader
        .read_exact(&mut payload)
        .map_err(|err| format!("LSP payload 読み取りに失敗しました: {err}"))?;
    let value: Value = serde_json::from_slice(&payload)
        .map_err(|err| format!("LSP payload の JSON 解析に失敗しました: {err}"))?;
    Ok(Some(value))
}

/// JSON-RPC payload から `publishDiagnostics` を抽出する。
fn extract_publish_diagnostics(message: &Value) -> Option<LspDiagnosticsEvent> {
    let method = message.get("method")?.as_str()?;
    if method != "textDocument/publishDiagnostics" {
        return None;
    }
    let params = message.get("params")?;
    serde_json::from_value(params.clone()).ok()
}

/// JSON-RPC payload からレスポンスを抽出する。
fn extract_response(message: Value) -> Option<LspResponseEnvelope> {
    if message.get("method").is_some() {
        return None;
    }

    let id_value = message.get("id")?;
    let id = id_value
        .as_u64()
        .or_else(|| id_value.as_i64().and_then(|raw| u64::try_from(raw).ok()))?;
    let result = message.get("result").cloned();
    let error = message.get("error").cloned();
    if result.is_none() && error.is_none() {
        return None;
    }

    Some(LspResponseEnvelope { id, result, error })
}

/// hover の JSON 結果から表示テキストと範囲を抽出する。
fn parse_hover_result(result: Option<Value>) -> (Option<String>, Option<LspRange>) {
    let Some(value) = result else {
        return (None, None);
    };
    if value.is_null() {
        return (None, None);
    }

    let range = value
        .get("range")
        .and_then(|candidate| serde_json::from_value::<LspRange>(candidate.clone()).ok());
    let contents = value.get("contents").and_then(normalize_hover_contents);
    (contents, range)
}

/// definition の JSON 結果からロケーション配列を抽出する。
fn parse_definition_result(result: Option<Value>) -> Vec<LspDefinitionLocation> {
    let Some(value) = result else {
        return Vec::new();
    };
    if value.is_null() {
        return Vec::new();
    }

    if let Ok(single) = serde_json::from_value::<LspDefinitionLocation>(value.clone()) {
        return vec![single];
    }
    if let Some(single) = parse_location_link(&value) {
        return vec![single];
    }
    if let Some(items) = value.as_array() {
        return items
            .iter()
            .filter_map(|item| {
                serde_json::from_value::<LspDefinitionLocation>(item.clone())
                    .ok()
                    .or_else(|| parse_location_link(item))
            })
            .collect();
    }
    Vec::new()
}

/// LocationLink 互換形式を `LspDefinitionLocation` へ変換する。
fn parse_location_link(value: &Value) -> Option<LspDefinitionLocation> {
    let object = value.as_object()?;
    let uri = object.get("targetUri")?.as_str()?.to_string();
    let range_value = object.get("targetRange")?;
    let range = serde_json::from_value::<LspRange>(range_value.clone()).ok()?;
    Some(LspDefinitionLocation { uri, range })
}

/// completion の JSON 結果から候補配列を抽出する。
fn parse_completion_result(result: Option<Value>) -> Vec<LspCompletionItem> {
    let Some(value) = result else {
        return Vec::new();
    };
    if value.is_null() {
        return Vec::new();
    }

    if let Some(items) = value.as_array() {
        return items
            .iter()
            .filter_map(parse_completion_item)
            .collect::<Vec<_>>();
    }
    if let Some(items) = value.get("items").and_then(Value::as_array) {
        return items
            .iter()
            .filter_map(parse_completion_item)
            .collect::<Vec<_>>();
    }
    Vec::new()
}

/// documentSymbol の JSON 結果から symbol 配列を抽出する。
fn parse_document_symbols_result(result: Option<Value>) -> Vec<LspDocumentSymbolItem> {
    let Some(value) = result else {
        return Vec::new();
    };
    if value.is_null() {
        return Vec::new();
    }

    let Some(items) = value.as_array() else {
        return Vec::new();
    };

    items
        .iter()
        .filter_map(parse_document_symbol_item)
        .collect()
}

fn parse_document_symbol_item(value: &Value) -> Option<LspDocumentSymbolItem> {
    let object = value.as_object()?;
    let name = object.get("name")?.as_str()?.to_string();
    let kind = object
        .get("kind")
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok());

    if let (Some(range_value), Some(selection_range_value)) =
        (object.get("range"), object.get("selectionRange"))
    {
        let range = serde_json::from_value::<LspRange>(range_value.clone()).ok()?;
        let selection_range =
            serde_json::from_value::<LspRange>(selection_range_value.clone()).ok()?;
        let children = object
            .get("children")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(parse_document_symbol_item)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        return Some(LspDocumentSymbolItem {
            name,
            kind,
            range,
            selection_range,
            children,
        });
    }

    let location = object.get("location")?.as_object()?;
    let range = serde_json::from_value::<LspRange>(location.get("range")?.clone()).ok()?;
    Some(LspDocumentSymbolItem {
        name,
        kind,
        range: range.clone(),
        selection_range: range,
        children: Vec::new(),
    })
}

/// CompletionItem 互換 JSON を `LspCompletionItem` へ変換する。
fn parse_completion_item(value: &Value) -> Option<LspCompletionItem> {
    let object = value.as_object()?;
    let label = object.get("label")?.as_str()?.to_string();
    let detail = object
        .get("detail")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let documentation = object.get("documentation").and_then(|doc| match doc {
        Value::String(text) => Some(text.clone()),
        Value::Object(map) => map
            .get("value")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        _ => None,
    });
    let insert_text = object
        .get("insertText")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);

    Some(LspCompletionItem {
        label,
        detail,
        documentation,
        insert_text,
        filter_text: object.get("filterText").and_then(Value::as_str).map(str::to_owned),
        sort_text: object.get("sortText").and_then(Value::as_str).map(str::to_owned),
        text_edit: object.get("textEdit").and_then(|edit| serde_json::from_value(edit.clone()).ok()),
        additional_text_edits: object.get("additionalTextEdits").and_then(Value::as_array)
            .into_iter().flatten()
            .filter_map(|edit| serde_json::from_value(edit.clone()).ok())
            .collect(),
    })
}

fn workspace_lsp_options(root: &Path) -> Result<Value, String> {
    let path = root.join(".reml/lsp.json");
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Value::Null),
        Err(error) => return Err(format!("LSP設定を読めませんでした {}（{error}）", path.display())),
    };
    let settings: serde_json::Map<String, Value> = serde_json::from_slice(&bytes)
        .map_err(|error| format!("LSP設定のJSONが不正です {}（{error}）", path.display()))?;
    Ok(json!({ "reml": settings }))
}

/// `Hover.contents` のバリエーションを文字列へ正規化する。
fn normalize_hover_contents(value: &Value) -> Option<String> {
    match value {
        Value::Null => None,
        Value::String(text) => Some(text.clone()),
        Value::Array(items) => {
            let joined = items
                .iter()
                .filter_map(normalize_hover_contents)
                .filter(|line| !line.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            if joined.is_empty() {
                None
            } else {
                Some(joined)
            }
        }
        Value::Object(map) => {
            if let Some(text) = map.get("value").and_then(Value::as_str) {
                return Some(text.to_string());
            }
            if let Some(text) = map.get("text").and_then(Value::as_str) {
                return Some(text.to_string());
            }
            None
        }
        _ => Some(value.to_string()),
    }
}

/// プロセス停止処理を実施し、停止できたかを返す。
fn terminate_child(child: &mut Child) -> Result<bool, String> {
    if child
        .try_wait()
        .map_err(|err| format!("LSP プロセス停止前の状態確認に失敗しました: {err}"))?
        .is_some()
    {
        return Ok(true);
    }

    child
        .kill()
        .map_err(|err| format!("LSP プロセスの kill に失敗しました: {err}"))?;
    let _status = child
        .wait()
        .map_err(|err| format!("LSP プロセスの終了待機に失敗しました: {err}"))?;
    Ok(true)
}

/// ワークスペースルートを検証して絶対パスへ正規化する。
fn validate_workspace_root(workspace_root: &str) -> Result<PathBuf, String> {
    let trimmed = workspace_root.trim();
    if trimmed.is_empty() {
        return Err("LSP 起動対象のワークスペースパスが空です。".to_string());
    }

    let candidate = PathBuf::from(trimmed);
    let metadata = std::fs::metadata(&candidate)
        .map_err(|err| format!("ワークスペースを参照できません: {trimmed} ({err})"))?;
    if !metadata.is_dir() {
        return Err(format!(
            "LSP 起動対象はディレクトリである必要があります: {trimmed}"
        ));
    }

    candidate
        .canonicalize()
        .map_err(|err| format!("ワークスペースパスの解決に失敗しました: {trimmed} ({err})"))
}

/// ドキュメントパスを検証して絶対パスへ正規化する。
fn validate_document_path(path: &str) -> Result<PathBuf, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("LSP 同期対象のファイルパスが空です。".to_string());
    }

    let candidate = PathBuf::from(trimmed);
    let metadata = std::fs::metadata(&candidate)
        .map_err(|err| format!("ファイルを参照できません: {trimmed} ({err})"))?;
    if !metadata.is_file() {
        return Err(format!(
            "LSP 同期対象はファイルである必要があります: {trimmed}"
        ));
    }

    candidate
        .canonicalize()
        .map_err(|err| format!("ファイルパスの解決に失敗しました: {trimmed} ({err})"))
}

/// 絶対パスを `file://` URI へ変換する。
fn to_file_uri(path: &Path) -> String {
    let normalized = path.to_string_lossy().replace('\\', "/");
    format!("file://{normalized}")
}

/// `PATH` から実行ファイルを解決する。
fn resolve_program_in_path(program: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    std::env::split_paths(&path_var)
        .map(|dir| dir.join(program))
        .find(|candidate| candidate.is_file())
}

fn resolve_toolchain_root() -> Option<PathBuf> {
    let value = std::env::var_os("REML_IDE_TOOLCHAIN_ROOT")?;
    let path = PathBuf::from(value);
    path.is_dir().then_some(path)
}

fn resolve_bundled_tool(program: &str) -> Option<PathBuf> {
    let toolchain_root = resolve_toolchain_root()?;
    let mut candidate = toolchain_root.join("bin").join(program);
    if cfg!(windows) {
        candidate.set_extension("exe");
    }
    candidate.is_file().then_some(candidate)
}

/// このリポジトリのルートを推定する。
fn resolve_repo_root() -> Option<PathBuf> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir.ancestors().find_map(|ancestor| {
        let root = ancestor.to_path_buf();
        let frontend_manifest = root.join("compiler/frontend/Cargo.toml");
        if frontend_manifest.is_file() {
            Some(root)
        } else {
            None
        }
    })
}

/// リポジトリ内フロントエンドの `Cargo.toml` を返す。
fn resolve_frontend_manifest_path() -> Option<PathBuf> {
    resolve_repo_root().map(|root| root.join("compiler/frontend/Cargo.toml"))
}

/// リポジトリ内のビルド済み `reml_frontend` を返す。
fn resolve_frontend_bin_path() -> Option<PathBuf> {
    let root = resolve_repo_root()?;
    let mut bin_path = root.join("compiler/frontend/target/debug/reml_frontend");
    if cfg!(windows) {
        bin_path.set_extension("exe");
    }
    bin_path.is_file().then_some(bin_path)
}

/// 環境変数または既定値から LSP 実行コマンドを決定する。
fn resolve_command_config() -> LspCommandConfig {
    if let Ok(program) = std::env::var("REML_IDE_LSP_BIN") {
        let trimmed = program.trim();
        if !trimmed.is_empty() && PathBuf::from(trimmed).is_file() {
            let args = std::env::var("REML_IDE_LSP_ARGS")
                .unwrap_or_default()
                .split_whitespace()
                .map(ToOwned::to_owned)
                .collect::<Vec<_>>();
            return LspCommandConfig {
                program: trimmed.to_string(),
                args,
            };
        }
    }

    if let Some(program_path) = resolve_bundled_tool("reml_frontend") {
        return LspCommandConfig {
            program: program_path.to_string_lossy().to_string(),
            args: vec!["--lsp".to_string(), "--stdio".to_string()],
        };
    }

    if let Some(program_path) = resolve_program_in_path("reml_frontend") {
        return LspCommandConfig {
            program: program_path.to_string_lossy().to_string(),
            args: vec!["--lsp".to_string(), "--stdio".to_string()],
        };
    }

    if let Some(program_path) = resolve_frontend_bin_path() {
        return LspCommandConfig {
            program: program_path.to_string_lossy().to_string(),
            args: vec!["--lsp".to_string(), "--stdio".to_string()],
        };
    }

    if let Some(manifest_path) = resolve_frontend_manifest_path() {
        return LspCommandConfig {
            program: "cargo".to_string(),
            args: vec![
                "run".to_string(),
                "--manifest-path".to_string(),
                manifest_path.to_string_lossy().to_string(),
                "--bin".to_string(),
                "reml_frontend".to_string(),
                "--".to_string(),
                "--lsp".to_string(),
                "--stdio".to_string(),
            ],
        };
    }

    LspCommandConfig {
        program: "reml_frontend".to_string(),
        args: vec!["--lsp".to_string(), "--stdio".to_string()],
    }
}

/// テスト用のワークスペースディレクトリを生成する。
#[cfg(test)]
fn create_test_workspace(base: &Path) -> PathBuf {
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system time before unix epoch")
        .as_nanos();
    let path = base.join(format!("reml-ide-lsp-test-{pid}-{nanos}"));
    std::fs::create_dir_all(&path).expect("failed to create test workspace");
    path
}

#[cfg(test)]
mod tests {
    use super::{
        create_test_workspace, extract_publish_diagnostics, extract_response,
        normalize_hover_contents, parse_completion_result, parse_definition_result,
        parse_hover_result, to_file_uri, LspCommandConfig, LspProcessManager,
    };
    use serde_json::json;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::thread;
    use std::time::{Duration, Instant};

    /// start/stop/restart が基本的に動作することを確認する。
    #[test]
    fn manages_process_lifecycle() {
        let workspace = create_test_workspace(&std::env::temp_dir());
        let mut manager = LspProcessManager::with_command(LspCommandConfig {
            program: "sleep".to_string(),
            args: vec!["60".to_string()],
        });

        let started = manager
            .start(workspace.to_string_lossy().as_ref())
            .expect("start should succeed");
        assert!(started.running);
        assert!(started.pid.is_some());

        let restarted = manager
            .restart(workspace.to_string_lossy().as_ref())
            .expect("restart should succeed");
        assert!(restarted.running);
        assert!(restarted.pid.is_some());

        let stopped = manager.stop().expect("stop should succeed");
        assert!(stopped.stopped);
    }

    /// didOpen/didChange/didSave/didClose でバージョンが管理されることを確認する。
    #[test]
    fn manages_document_sync_versions() {
        let workspace = create_test_workspace(&std::env::temp_dir());
        let file = workspace.join("main.reml");
        fs::write(&file, "let x = 1\n").expect("failed to write test file");

        let mut manager = LspProcessManager::with_command(LspCommandConfig {
            program: "sleep".to_string(),
            args: vec!["60".to_string()],
        });
        manager
            .start(workspace.to_string_lossy().as_ref())
            .expect("start should succeed");

        let opened = manager
            .notify_did_open(file.to_string_lossy().as_ref(), "let x = 1\n", "reml")
            .expect("didOpen should succeed");
        assert_eq!(opened.version, 1);

        let changed = manager
            .notify_did_change(file.to_string_lossy().as_ref(), "let x = 2\n")
            .expect("didChange should succeed");
        assert_eq!(changed.version, 2);

        let saved = manager
            .notify_did_save(file.to_string_lossy().as_ref(), Some("let x = 2\n"))
            .expect("didSave should succeed");
        assert_eq!(saved.version, 2);

        let closed = manager
            .notify_did_close(file.to_string_lossy().as_ref())
            .expect("didClose should succeed");
        assert_eq!(closed.version, 2);

        let reopened = manager
            .notify_did_open(file.to_string_lossy().as_ref(), "let x = 3\n", "reml")
            .expect("didOpen after close should succeed");
        assert_eq!(reopened.version, 1);

        let _ = manager.stop();
    }

    /// publishDiagnostics だけを抽出できることを確認する。
    #[test]
    fn extracts_publish_diagnostics() {
        let message = json!({
            "jsonrpc": "2.0",
            "method": "textDocument/publishDiagnostics",
            "params": {
                "uri": "file:///tmp/a.reml",
                "version": 2,
                "diagnostics": [
                    {
                        "range": {
                            "start": {"line": 0, "character": 0},
                            "end": {"line": 0, "character": 3}
                        },
                        "severity": 1,
                        "message": "syntax error"
                    }
                ]
            }
        });

        let event = extract_publish_diagnostics(&message).expect("should parse diagnostics");
        assert_eq!(event.uri, "file:///tmp/a.reml");
        assert_eq!(event.diagnostics.len(), 1);
        assert_eq!(event.version, Some(2));
    }

    #[test]
    fn real_lsp_publishes_diagnostics_with_full_file_uri_when_available() {
        let Some(lsp_bin) = find_frontend_lsp_binary() else {
            eprintln!("skipping real LSP regression: reml_frontend binary is not built");
            return;
        };

        let workspace = create_test_workspace(&std::env::temp_dir());
        let file = workspace.join("broken.reml");
        let content = "fn broken( =\n";
        fs::write(&file, content).expect("failed to write broken fixture");

        let mut manager = LspProcessManager::with_command(LspCommandConfig {
            program: lsp_bin.to_string_lossy().to_string(),
            args: vec!["--lsp".to_string(), "--stdio".to_string()],
        });
        manager
            .start(workspace.to_string_lossy().as_ref())
            .expect("real LSP should start");
        manager
            .notify_did_open(file.to_string_lossy().as_ref(), content, "reml")
            .expect("didOpen should reach real LSP");

        let expected_uri = to_file_uri(
            &file
                .canonicalize()
                .expect("broken fixture should canonicalize"),
        );
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut events = Vec::new();
        while Instant::now() < deadline {
            events.extend(manager.drain_diagnostics());
            if events
                .iter()
                .any(|event| event.uri == expected_uri && !event.diagnostics.is_empty())
            {
                let _ = manager.stop();
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }

        let _ = manager.stop();
        panic!("real LSP did not publish diagnostics for {expected_uri}; events={events:?}");
    }

    /// id 付き応答を抽出できることを確認する。
    #[test]
    fn extracts_jsonrpc_response() {
        let response = extract_response(json!({
            "jsonrpc": "2.0",
            "id": 7,
            "result": {"contents": "hover"}
        }))
        .expect("should extract response");
        assert_eq!(response.id, 7);
        assert!(response.result.is_some());
    }

    fn find_frontend_lsp_binary() -> Option<PathBuf> {
        let current = std::env::current_dir().ok()?;
        find_repo_root(&current)
            .map(|root| root.join("compiler/frontend/target/debug/reml_frontend"))
            .filter(|path| path.is_file())
    }

    fn find_repo_root(start: &Path) -> Option<PathBuf> {
        for ancestor in start.ancestors() {
            if ancestor.join("compiler/frontend/Cargo.toml").is_file() {
                return Some(ancestor.to_path_buf());
            }
        }
        None
    }

    /// hover contents の正規化を確認する。
    #[test]
    fn normalizes_hover_contents() {
        let text = normalize_hover_contents(&json!({"kind": "markdown", "value": "`Int`"}))
            .expect("normalized text");
        assert_eq!(text, "`Int`");

        let (contents, _range) = parse_hover_result(Some(json!({
            "contents": ["A", {"value": "B"}]
        })));
        assert_eq!(contents.expect("hover text"), "A\nB");
    }

    /// definition 結果の配列/LocationLink を正規化できることを確認する。
    #[test]
    fn parses_definition_locations() {
        let direct = parse_definition_result(Some(json!([
            {
                "uri": "file:///tmp/a.reml",
                "range": {
                    "start": {"line": 1, "character": 2},
                    "end": {"line": 1, "character": 6}
                }
            }
        ])));
        assert_eq!(direct.len(), 1);
        assert_eq!(direct[0].uri, "file:///tmp/a.reml");

        let link = parse_definition_result(Some(json!({
            "targetUri": "file:///tmp/b.reml",
            "targetRange": {
                "start": {"line": 3, "character": 1},
                "end": {"line": 3, "character": 5}
            }
        })));
        assert_eq!(link.len(), 1);
        assert_eq!(link[0].uri, "file:///tmp/b.reml");
    }

    /// completion 結果の CompletionList/配列を正規化できることを確認する。
    #[test]
    fn parses_completion_items() {
        let list = parse_completion_result(Some(json!({
            "isIncomplete": false,
            "items": [
                {"label": "let", "detail": "keyword", "insertText": "let "},
                {"label": "fn", "documentation": {"value": "function"}},
                {"label": "normalize", "sortText": "01", "filterText": "正規化",
                 "textEdit": {"range": {"start":{"line":2,"character":2},"end":{"line":2,"character":5}}, "newText":"Unicode.normalize"},
                 "additionalTextEdits": [{"range":{"start":{"line":1,"character":0},"end":{"line":1,"character":0}},"newText":"use builtin.std.text.unicode as Unicode\n"}]}
            ]
        })));
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].label, "let");
        assert_eq!(list[1].documentation.as_deref(), Some("function"));
        assert_eq!(list[2].filter_text.as_deref(), Some("正規化"));
        assert_eq!(list[2].sort_text.as_deref(), Some("01"));
        let edit = list[2].text_edit.as_ref().unwrap();
        assert_eq!(edit.range.start.line, 2);
        assert_eq!(edit.new_text, "Unicode.normalize");
        assert_eq!(list[2].additional_text_edits[0].range.start.line, 1);
        assert!(list[2].additional_text_edits[0].new_text.starts_with("use builtin."));

        let array = parse_completion_result(Some(json!([
            {"label": "match"},
            {"label": "module", "documentation": "module keyword"}
        ])));
        assert_eq!(array.len(), 2);
        assert_eq!(array[1].label, "module");
    }
}
