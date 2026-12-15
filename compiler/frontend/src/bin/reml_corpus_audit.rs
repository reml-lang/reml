//! Audits parser roles and path provenance in the official RCLP-5 corpus.

use reml_frontend::canonical_profile::{CanonicalProfileAdapter, CanonicalProfileConsumer};
use reml_frontend::parser::{
    path_syntax::{PathSyntaxNode, PathSyntaxProvenance},
    ParserDriver,
};
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

const SCHEMA: &str = "reml.canonical-corpus-parser-audit/1";

#[derive(Debug)]
struct SourceUnit {
    id: String,
    path: String,
    scope: String,
    line_offset: usize,
    source: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AuditOccurrence {
    alias_id: String,
    role: String,
    spelling: String,
    line: usize,
    column: usize,
    start: u32,
    end: u32,
    fixit_safe: bool,
    canonical_replacement: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AuditedSource {
    id: String,
    path: String,
    scope: String,
    sha256: String,
    bytes: usize,
    parse_complete: bool,
    diagnostic_count: usize,
    compatibility_occurrences: Vec<AuditOccurrence>,
    semantic_call_candidates: Vec<SemanticCallCandidate>,
    path_role_counts: BTreeMap<String, usize>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SemanticCallCandidate {
    migration_kind: String,
    spelling: String,
    line: usize,
    column: usize,
    start: u32,
    end: u32,
    qualified_kind: String,
    owner: Option<String>,
    name: Option<String>,
    item_kind: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AuditSummary {
    sources: usize,
    parse_complete_sources: usize,
    sources_with_compatibility: usize,
    compatibility_occurrences: usize,
    fixit_safe_occurrences: usize,
    semantic_call_candidates: usize,
    by_semantic_call_kind: BTreeMap<String, usize>,
    by_path_role: BTreeMap<String, usize>,
    by_alias: BTreeMap<String, usize>,
    by_scope: BTreeMap<String, ScopeSummary>,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct ScopeSummary {
    sources: usize,
    parse_complete_sources: usize,
    sources_with_compatibility: usize,
    compatibility_occurrences: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AuditReport {
    schema: &'static str,
    profile_id: &'static str,
    profile_version: u32,
    semantic_audit_enabled: bool,
    corpus_sha256: String,
    summary: AuditSummary,
    files: Vec<AuditedSource>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let mut output = None;
    let mut semantic_calls = false;
    let mut roots = Vec::new();
    while let Some(arg) = args.next() {
        if arg == "--output" {
            output = Some(PathBuf::from(
                args.next().ok_or("--output requires a path")?,
            ));
        } else if arg == "--semantic-calls" {
            semantic_calls = true;
        } else if arg.starts_with('-') {
            return Err(format!("unknown option: {arg}").into());
        } else {
            roots.push(PathBuf::from(arg));
        }
    }
    if roots.is_empty() {
        return Err("at least one corpus root is required".into());
    }

    let mut units = Vec::new();
    for root in roots {
        let include_markdown = display_path(&root).starts_with("docs/");
        collect_sources(&root, include_markdown, &mut units)?;
    }
    units.sort_by(|left, right| left.id.cmp(&right.id));

    let worker_count = std::thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(1)
        .clamp(1, 8)
        .min(units.len().max(1));
    let mut buckets = (0..worker_count).map(|_| Vec::new()).collect::<Vec<_>>();
    for (index, unit) in units.into_iter().enumerate() {
        buckets[index % worker_count].push(unit);
    }
    let mut files = std::thread::scope(|scope| {
        let handles = buckets
            .into_iter()
            .enumerate()
            .map(|(index, bucket)| {
                std::thread::Builder::new()
                    .name(format!("reml-corpus-audit-{index}"))
                    .stack_size(32 * 1024 * 1024)
                    .spawn_scoped(scope, move || {
                        bucket
                            .into_iter()
                            .map(|unit| audit_source(unit, semantic_calls))
                            .collect::<Vec<_>>()
                    })
                    .expect("failed to spawn corpus audit worker")
            })
            .collect::<Vec<_>>();
        handles
            .into_iter()
            .flat_map(|handle| handle.join().expect("corpus audit worker panicked"))
            .collect::<Vec<_>>()
    });
    files.sort_by(|left, right| left.id.cmp(&right.id));
    let corpus_sha256 = corpus_sha256(semantic_calls, &files)?;
    let report = AuditReport {
        schema: SCHEMA,
        profile_id: "reml.canonical",
        profile_version: CanonicalProfileAdapter::for_consumer(CanonicalProfileConsumer::Parser)
            .profile()
            .version,
        semantic_audit_enabled: semantic_calls,
        corpus_sha256,
        summary: summarize(&files),
        files,
    };
    let json = serde_json::to_string_pretty(&report)? + "\n";
    if let Some(path) = output {
        fs::write(path, json)?;
    } else {
        print!("{json}");
    }
    Ok(())
}

fn corpus_sha256(
    semantic_calls: bool,
    files: &[AuditedSource],
) -> Result<String, serde_json::Error> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct CorpusManifest<'a> {
        schema: &'static str,
        profile_id: &'static str,
        profile_version: u32,
        semantic_audit_enabled: bool,
        files: &'a [AuditedSource],
    }

    let manifest = CorpusManifest {
        schema: SCHEMA,
        profile_id: "reml.canonical",
        profile_version: CanonicalProfileAdapter::for_consumer(CanonicalProfileConsumer::Parser)
            .profile()
            .version,
        semantic_audit_enabled: semantic_calls,
        files,
    };
    let encoded = serde_json::to_vec(&manifest)?;
    Ok(format!("{:x}", Sha256::digest(encoded)))
}

fn collect_sources(
    path: &Path,
    include_markdown: bool,
    units: &mut Vec<SourceUnit>,
) -> std::io::Result<()> {
    if path.is_dir() {
        let mut entries = fs::read_dir(path)?.collect::<Result<Vec<_>, _>>()?;
        entries.sort_by_key(|entry| entry.path());
        for entry in entries {
            collect_sources(&entry.path(), include_markdown, units)?;
        }
        return Ok(());
    }

    match path.extension().and_then(|extension| extension.to_str()) {
        Some("reml") => {
            let source = fs::read_to_string(path)?;
            let display = display_path(path);
            units.push(SourceUnit {
                id: display.clone(),
                path: display,
                scope: scope_for(path),
                line_offset: 0,
                source,
            });
        }
        Some("md")
            if include_markdown
                || matches!(scope_for(path).as_str(), "normative_spec" | "reference") =>
        {
            collect_markdown_fences(path, units)?
        }
        _ => {}
    }
    Ok(())
}

fn collect_markdown_fences(path: &Path, units: &mut Vec<SourceUnit>) -> std::io::Result<()> {
    let text = fs::read_to_string(path)?;
    let display = display_path(path);
    let mut fence_index = 0usize;
    let mut current = None::<(usize, String)>;
    for (index, line) in text.split_inclusive('\n').enumerate() {
        let trimmed = line.trim();
        if current.is_none() && (trimmed == "```reml" || trimmed == "```remli") {
            current = Some((index + 1, String::new()));
            continue;
        }
        let closing = current.is_some() && trimmed == "```";
        if closing {
            let (line_offset, source) = current.take().expect("checked above");
            fence_index += 1;
            units.push(SourceUnit {
                id: format!("{display}#reml-fence-{fence_index}"),
                path: display.clone(),
                scope: scope_for(path),
                line_offset,
                source,
            });
        } else if let Some((_, source)) = current.as_mut() {
            source.push_str(line);
        }
    }
    Ok(())
}

fn audit_source(unit: SourceUnit, semantic_calls: bool) -> AuditedSource {
    let parsed = ParserDriver::parse(&unit.source);
    let parse_complete = parsed.value.is_some() && parsed.diagnostics.is_empty();
    let semantic_call_candidates = if semantic_calls {
        parsed
            .value
            .as_ref()
            .map(|module| {
                let report =
                    TypecheckDriver::infer_module(Some(module), &TypecheckConfig::default());
                let typed = serde_json::to_value(&report.typed_module).unwrap_or(Value::Null);
                collect_semantic_call_candidates(&typed, &unit.source, unit.line_offset)
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let mut occurrences = parsed
        .compatibility_syntax
        .iter()
        .map(|occurrence| {
            let (line, column) = line_column(&unit.source, occurrence.span.start as usize);
            AuditOccurrence {
                alias_id: occurrence.compatibility_entry_id.clone(),
                role: format!("{:?}", occurrence.role),
                spelling: occurrence.spelling.clone(),
                line: line + unit.line_offset,
                column,
                start: occurrence.span.start,
                end: occurrence.span.end,
                fixit_safe: occurrence.fixit_safe,
                canonical_replacement: occurrence.canonical_replacement.clone(),
            }
        })
        .collect::<Vec<_>>();
    let mut path_role_counts = BTreeMap::new();
    for node in &parsed.path_syntax {
        let (provenance, span, role) = match node {
            PathSyntaxNode::ModulePath(path) => {
                (&path.provenance, path.compatibility_span(), "module_path")
            }
            PathSyntaxNode::StaticSelect(selection) => (
                &selection.provenance,
                selection.separator_span,
                "static_selection",
            ),
            PathSyntaxNode::ValueMember(selection) => {
                (&selection.provenance, selection.span, "value_member")
            }
            PathSyntaxNode::TypeOwner(selection) => (
                &selection.provenance,
                selection.separator_span,
                "type_owner",
            ),
            PathSyntaxNode::WitnessOwner(selection) => {
                (&selection.provenance, selection.span, "witness_owner")
            }
            PathSyntaxNode::EffectOperation(selection) => {
                (&selection.provenance, selection.span, "effect_operation")
            }
        };
        *path_role_counts.entry(role.to_string()).or_default() += 1;
        let PathSyntaxProvenance::Compatibility {
            compatibility_entry_id,
            ..
        } = provenance
        else {
            continue;
        };
        let (line, column) = line_column(&unit.source, span.start as usize);
        occurrences.push(AuditOccurrence {
            alias_id: compatibility_entry_id.clone(),
            role: role.into(),
            spelling: unit
                .source
                .get(span.start as usize..span.end as usize)
                .unwrap_or_default()
                .into(),
            line: line + unit.line_offset,
            column,
            start: span.start,
            end: span.end,
            fixit_safe: false,
            canonical_replacement: None,
        });
    }
    occurrences.sort_by_key(|occurrence| (occurrence.start, occurrence.alias_id.clone()));
    occurrences.dedup_by(|left, right| {
        left.start == right.start && left.end == right.end && left.alias_id == right.alias_id
    });

    AuditedSource {
        id: unit.id,
        path: unit.path,
        scope: unit.scope,
        sha256: format!("{:x}", Sha256::digest(unit.source.as_bytes())),
        bytes: unit.source.len(),
        parse_complete,
        diagnostic_count: parsed.diagnostics.len(),
        compatibility_occurrences: occurrences,
        semantic_call_candidates,
        path_role_counts,
    }
}

fn collect_semantic_call_candidates(
    value: &Value,
    source: &str,
    line_offset: usize,
) -> Vec<SemanticCallCandidate> {
    let mut candidates = Vec::new();
    visit_typed_json(value, source, line_offset, &mut candidates);
    candidates.sort_by_key(|candidate| (candidate.start, candidate.end));
    candidates.dedup_by(|left, right| left.start == right.start && left.end == right.end);
    candidates
}

fn visit_typed_json(
    value: &Value,
    source: &str,
    line_offset: usize,
    candidates: &mut Vec<SemanticCallCandidate>,
) {
    match value {
        Value::Array(values) => {
            for value in values {
                visit_typed_json(value, source, line_offset, candidates);
            }
        }
        Value::Object(object) => {
            if object.get("kind").and_then(Value::as_str) == Some("call") {
                if let (Some(callee), Some(qualified)) = (
                    object.get("callee").and_then(Value::as_object),
                    object.get("qualified").and_then(Value::as_object),
                ) {
                    if let Some(candidate) =
                        semantic_call_candidate(callee, qualified, source, line_offset)
                    {
                        candidates.push(candidate);
                    }
                }
            }
            for value in object.values() {
                visit_typed_json(value, source, line_offset, candidates);
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
    }
}

fn semantic_call_candidate(
    callee: &serde_json::Map<String, Value>,
    qualified: &serde_json::Map<String, Value>,
    source: &str,
    line_offset: usize,
) -> Option<SemanticCallCandidate> {
    let span = callee.get("span")?.as_object()?;
    let start = u32::try_from(span.get("start")?.as_u64()?).ok()?;
    let end = u32::try_from(span.get("end")?.as_u64()?).ok()?;
    let spelling = source.get(start as usize..end as usize)?.to_string();
    if !spelling.contains('.') || spelling.contains("::") {
        return None;
    }
    let qualified_kind = qualified.get("kind")?.as_str()?.to_string();
    let owner = qualified
        .get("owner")
        .and_then(Value::as_str)
        .map(str::to_string);
    let name = qualified
        .get("name")
        .and_then(Value::as_str)
        .map(str::to_string);
    let item_kind = qualified
        .get("identity")
        .and_then(Value::as_object)
        .and_then(|identity| identity.get("item_kind"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let prefix = spelling.rsplit_once('.')?.0;
    let migration_kind = match (qualified_kind.as_str(), owner.as_deref()) {
        ("type_assoc", _) => "static_separator",
        ("type_method" | "trait_method", Some(owner)) if prefix == owner => "unbound_receiver",
        ("trait_method", _) => "trait_receiver",
        ("type_method", _) => "canonical_receiver",
        _ => "unresolved",
    };
    let (line, column) = line_column(source, start as usize);
    Some(SemanticCallCandidate {
        migration_kind: migration_kind.into(),
        spelling,
        line: line + line_offset,
        column,
        start,
        end,
        qualified_kind,
        owner,
        name,
        item_kind,
    })
}

fn summarize(files: &[AuditedSource]) -> AuditSummary {
    let mut by_alias = BTreeMap::new();
    let mut by_path_role = BTreeMap::new();
    let mut by_scope = BTreeMap::<String, ScopeSummary>::new();
    let mut parse_complete_sources = 0usize;
    let mut sources_with_compatibility = 0usize;
    let mut compatibility_occurrences = 0usize;
    let mut fixit_safe_occurrences = 0usize;
    let mut semantic_call_candidates = 0usize;
    let mut by_semantic_call_kind = BTreeMap::new();
    for file in files {
        parse_complete_sources += usize::from(file.parse_complete);
        sources_with_compatibility += usize::from(!file.compatibility_occurrences.is_empty());
        compatibility_occurrences += file.compatibility_occurrences.len();
        fixit_safe_occurrences += file
            .compatibility_occurrences
            .iter()
            .filter(|occurrence| occurrence.fixit_safe)
            .count();
        semantic_call_candidates += file.semantic_call_candidates.len();
        for candidate in &file.semantic_call_candidates {
            *by_semantic_call_kind
                .entry(candidate.migration_kind.clone())
                .or_default() += 1;
        }
        for (role, count) in &file.path_role_counts {
            *by_path_role.entry(role.clone()).or_default() += count;
        }
        let scope = by_scope.entry(file.scope.clone()).or_default();
        scope.sources += 1;
        scope.parse_complete_sources += usize::from(file.parse_complete);
        scope.sources_with_compatibility += usize::from(!file.compatibility_occurrences.is_empty());
        scope.compatibility_occurrences += file.compatibility_occurrences.len();
        for occurrence in &file.compatibility_occurrences {
            *by_alias.entry(occurrence.alias_id.clone()).or_default() += 1;
        }
    }
    AuditSummary {
        sources: files.len(),
        parse_complete_sources,
        sources_with_compatibility,
        compatibility_occurrences,
        fixit_safe_occurrences,
        semantic_call_candidates,
        by_semantic_call_kind,
        by_path_role,
        by_alias,
        by_scope,
    }
}

fn line_column(source: &str, byte: usize) -> (usize, usize) {
    let prefix = source.get(..byte).unwrap_or_default();
    let line = prefix.bytes().filter(|byte| *byte == b'\n').count() + 1;
    let column = prefix
        .rsplit_once('\n')
        .map_or(prefix, |(_, tail)| tail)
        .chars()
        .count()
        + 1;
    (line, column)
}

fn display_path(path: &Path) -> String {
    path.strip_prefix(env::current_dir().unwrap_or_default())
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn reference_sources() -> &'static BTreeSet<String> {
    static SOURCES: OnceLock<BTreeSet<String>> = OnceLock::new();
    SOURCES.get_or_init(|| {
        fs::read_to_string("docs/reference/pages.json")
            .ok()
            .and_then(|text| serde_json::from_str::<BTreeMap<String, String>>(&text).ok())
            .unwrap_or_default()
            .into_values()
            .collect()
    })
}

fn scope_for(path: &Path) -> String {
    let path = display_path(path);
    if path.starts_with("spec/") && path.contains("/cases/") {
        "spec_example"
    } else if path.starts_with("spec/") && !path.contains("/decisions/") {
        "normative_spec"
    } else if path.starts_with("docs/reference/") || reference_sources().contains(&path) {
        "reference"
    } else if path.starts_with("docs/guides/") {
        "guide"
    } else if path.starts_with("tests/examples/practical/") {
        "practical"
    } else if path.starts_with("docs/books/programming/examples/") {
        "book"
    } else if path.starts_with("tests/examples/runtime_smoke/") {
        "runtime_smoke"
    } else if path.starts_with("tests/conformance/documents/spec/")
        || path.starts_with("tests/compatibility/documents/")
        || path.starts_with("compiler/frontend/tests/regression/documents/")
    {
        "spec_example"
    } else if path.starts_with("tests/conformance/documents/guides/") {
        "guide_example"
    } else {
        "other"
    }
    .into()
}
