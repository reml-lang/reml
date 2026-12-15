//! Reports reserved plugin flags and writes the audit queue to stderr, preserving call order and queue draining.
use reml_frontend::{output::cli::PLUGIN_INPUT_FLAG_RESERVED_CODE, pipeline::AuditEmitter};
use reml_runtime::runtime::plugin::take_plugin_audit_events;

pub(super) fn emit_reserved_plugin_flag_notice(legacy_module_path: bool) {
    if legacy_module_path {
        eprintln!(
            "[{PLUGIN_INPUT_FLAG_RESERVED_CODE}] --legacy-module-path は予約フラグです（Phase 1 で有効化予定）"
        );
    }
}

/// Writes plugin audit events to stderr.
pub(super) fn emit_plugin_audit_events() {
    let events = take_plugin_audit_events();
    if events.is_empty() {
        return;
    }
    let mut emitter = AuditEmitter::stderr(true);
    for event in events {
        if let Err(err) = emitter.emit_external_event(&event) {
            eprintln!("[AUDIT] plugin 監査イベントの書き出しに失敗しました: {err}");
        }
    }
}
