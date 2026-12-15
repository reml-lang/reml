//! Projects parse diagnostics to the shared diagnostic format.
//! The entry point owns the generated map, and each projection borrows only the fields and map it needs.
//! Preserve precedence: built-in fields, missing custom fields, DSL overrides, then embedding metadata.
use super::{
    apply_dsl_metadata, DiagnosticNote, DiagnosticSeverity, EmbeddedDiagnosticMetadata,
    EmbeddedDslGraph, GuardDiagnostic, InputPosition, ParseError, ParseFixIt, RecoverMeta, Span,
};
use serde_json::{Map, Value};

pub(super) fn from_error(error: &ParseError) -> GuardDiagnostic {
    let mut extensions = Map::new();
    let mut audit_metadata = Map::new();
    insert_position(error.position, &mut extensions);
    insert_expected_tokens(&error.expected_tokens, &mut extensions, &mut audit_metadata);
    insert_recovery(error.recover.as_ref(), &mut extensions);
    insert_fixits(&error.fixits, &mut extensions, &mut audit_metadata);
    append_custom_extensions(&error.extensions, &mut extensions);
    let mut diagnostic = build_diagnostic(
        error.code,
        &error.message,
        &error.notes,
        !error.expected_tokens.is_empty(),
        extensions,
        audit_metadata,
    );
    attach_source_dsl(
        &mut diagnostic,
        error.source_dsl.as_deref(),
        error.embedded_metadata.as_ref(),
        error.position,
    );
    attach_embedding(&mut diagnostic, error.embedded_metadata.as_ref());
    diagnostic
}

fn insert_position(position: InputPosition, extensions: &mut Map<String, Value>) {
    extensions.insert(
        "parser.position".into(),
        Value::Object({
            let mut obj = Map::new();
            obj.insert("byte".into(), Value::from(position.byte as u64));
            obj.insert("line".into(), Value::from(position.line as u64));
            obj.insert("column".into(), Value::from(position.column as u64));
            obj
        }),
    );
}

fn insert_expected_tokens(
    tokens: &[String],
    extensions: &mut Map<String, Value>,
    audit_metadata: &mut Map<String, Value>,
) {
    if !tokens.is_empty() {
        extensions.insert(
            "parser.syntax.expected_tokens".into(),
            Value::Array(tokens.iter().cloned().map(Value::from).collect()),
        );
        audit_metadata.insert(
            "parser.syntax.expected_tokens.count".into(),
            Value::from(tokens.len() as u64),
        );
    }
}

fn insert_recovery(recover: Option<&RecoverMeta>, extensions: &mut Map<String, Value>) {
    if let Some(recover) = recover {
        let mut recover_payload = Map::new();
        if let Some(mode) = recover.mode.as_ref() {
            recover_payload.insert("mode".into(), Value::String(mode.clone()));
        }
        if let Some(action) = recover.action.as_ref() {
            recover_payload.insert("action".into(), Value::String(action.as_str().into()));
        }
        if let Some(sync) = recover.sync.as_ref() {
            recover_payload.insert("sync".into(), Value::String(sync.clone()));
        }
        if let Some(inserted) = recover.inserted.as_ref() {
            recover_payload.insert("inserted".into(), Value::String(inserted.clone()));
        }
        if let Some(context) = recover.context.as_ref() {
            recover_payload.insert("context".into(), Value::String(context.clone()));
        }
        if !recover_payload.is_empty() {
            extensions.insert("recover".into(), Value::Object(recover_payload));
        }
    }
}

fn insert_fixits(
    fixits: &[ParseFixIt],
    extensions: &mut Map<String, Value>,
    audit_metadata: &mut Map<String, Value>,
) {
    if !fixits.is_empty() {
        extensions.insert(
            "fixits".into(),
            Value::Array(fixits.iter().map(ParseFixIt::to_json).collect()),
        );
        audit_metadata.insert(
            "parser.fixits.count".into(),
            Value::from(fixits.len() as u64),
        );
    }
}

fn append_custom_extensions(custom: &Map<String, Value>, extensions: &mut Map<String, Value>) {
    for (key, value) in custom {
        if !extensions.contains_key(key) {
            extensions.insert(key.clone(), value.clone());
        }
    }
}

fn build_diagnostic(
    code: Option<&'static str>,
    message: &str,
    notes: &[String],
    has_expected_tokens: bool,
    extensions: Map<String, Value>,
    audit_metadata: Map<String, Value>,
) -> GuardDiagnostic {
    GuardDiagnostic {
        code: code.unwrap_or(if !has_expected_tokens {
            "parser.syntax.error"
        } else {
            "parser.syntax.expected_tokens"
        }),
        domain: "parser",
        severity: DiagnosticSeverity::Error,
        message: message.to_owned(),
        notes: notes.iter().cloned().map(DiagnosticNote::plain).collect(),
        extensions,
        audit_metadata,
    }
}

fn attach_source_dsl(
    diagnostic: &mut GuardDiagnostic,
    source_dsl: Option<&str>,
    metadata: Option<&EmbeddedDiagnosticMetadata>,
    position: InputPosition,
) {
    if let Some(source_dsl) = source_dsl {
        let embedded_span = metadata
            .as_ref()
            .map(|metadata| metadata.span.clone())
            .unwrap_or_else(|| Span::new(position, position));
        apply_dsl_metadata(
            diagnostic,
            source_dsl,
            metadata
                .as_ref()
                .and_then(|metadata| metadata.parent_id.as_deref()),
            &metadata
                .as_ref()
                .map(|metadata| metadata.graph.clone())
                .unwrap_or_else(|| EmbeddedDslGraph::from_parent_path(&[], source_dsl)),
            embedded_span,
        );
    }
}

fn attach_embedding(
    diagnostic: &mut GuardDiagnostic,
    metadata: Option<&EmbeddedDiagnosticMetadata>,
) {
    if let Some(metadata) = metadata {
        diagnostic.audit_metadata.insert(
            "dsl.embedding.mode".into(),
            Value::String(metadata.mode.clone()),
        );
        diagnostic.audit_metadata.insert(
            "dsl.embedding.start".into(),
            Value::String(metadata.start.clone()),
        );
        diagnostic.audit_metadata.insert(
            "dsl.embedding.end".into(),
            Value::String(metadata.end.clone()),
        );
        if let Some(Value::Object(dsl_extension)) = diagnostic.extensions.get_mut("dsl") {
            dsl_extension.insert(
                "embedding_mode".into(),
                Value::String(metadata.mode.clone()),
            );
            dsl_extension.insert(
                "embedding_start".into(),
                Value::String(metadata.start.clone()),
            );
            dsl_extension.insert("embedding_end".into(), Value::String(metadata.end.clone()));
        }
    }
}

#[cfg(test)]
#[path = "guard_projection_tests.rs"]
mod tests;
