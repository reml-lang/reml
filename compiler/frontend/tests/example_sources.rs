//! Parses and type-checks every sample program, so that no sample silently goes stale.
//!
//! A new sample needs no test of its own here. Samples that must be rejected are listed with
//! the exact codes they report.
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

const ROOT: &str = "tests/examples";

/// Paths under `ROOT` and every code the sample reports.
const REJECTED: &[(&str, &[&str])] = &[
    (
        "practical/std_system_runtime/capability/stage_mismatch_regression.reml",
        &[
            "call.named_arg.indirect",
            "language.scope.unresolved_ident",
            "runtime.bridge.stage_mismatch",
        ],
    ),
    // The compiler does not accept named arguments for standard library functions yet.
    // Remove these two entries when it does.
    (
        "practical/std_tools_lsp/basic_diagnostics_ok.reml",
        &["call.named_arg.indirect"],
    ),
    (
        "runtime_smoke/std-canonical-tools-lsp-smoke.reml",
        &["call.named_arg.indirect"],
    ),
    (
        "runtime_smoke/authoring-collections-ref-get-unique-invalid.reml",
        &[
            "type.shareable.requires_owned_transfer",
            "typeclass.obligation.missing",
        ],
    ),
    (
        "runtime_smoke/authoring-io-dynamic-trait-scope-smoke.reml",
        &["ownership.scoped_io.borrow_escape"],
    ),
    // These operations are not public.
    (
        "runtime_smoke/authoring-system-fourth-operation-unsupported.reml",
        &["language.scope.unresolved_ident"],
    ),
    (
        "runtime_smoke/authoring-system-fifth-operation-unsupported.reml",
        &["language.scope.unresolved_ident"],
    ),
    // This sample needs a runtime stage that the default configuration does not grant.
    (
        "runtime_smoke/std-canonical-time-cancellable-wait.reml",
        &[
            "effects.contract.residual_leak",
            "effects.contract.stage_mismatch",
        ],
    ),
];

/// Skips packages: their modules are checked together by the package tests.
fn collect(directory: &Path, files: &mut Vec<PathBuf>) {
    if directory.join("reml.toml").exists() || directory.ends_with("examples/gui") {
        return;
    }
    for entry in std::fs::read_dir(directory).expect("sample directory") {
        let path = entry.expect("sample entry").path();
        if path.is_dir() {
            collect(&path, files);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "reml")
        {
            files.push(path);
        }
    }
}

/// Returns the codes that stop the sample from producing MIR. Warnings are ignored.
fn rejection_codes(source: &str) -> BTreeSet<String> {
    let parsed = ParserDriver::parse(source);
    let mut codes: BTreeSet<String> = parsed
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code.clone().unwrap_or_default())
        .collect();
    let config = TypecheckConfig::builder()
        .experimental_effects(true)
        .build();
    match &parsed.value {
        Some(module) => {
            let report = TypecheckDriver::infer_module(Some(module), &config);
            if !report.can_publish_mir() {
                codes.extend(report.violations.iter().map(|v| v.code.to_string()));
            }
        }
        None => {
            codes.insert("no module".to_string());
        }
    }
    codes
}

#[test]
fn every_sample_is_accepted_or_rejected_with_its_listed_codes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(ROOT);
    let mut files = Vec::new();
    collect(&root, &mut files);
    assert!(files.len() > 300, "only {} samples were found", files.len());

    let next = AtomicUsize::new(0);
    let rejected = Mutex::new(BTreeMap::new());
    let workers = std::thread::available_parallelism().map_or(1, |count| count.get().min(4));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            std::thread::Builder::new()
                .stack_size(32 << 20)
                .spawn_scoped(scope, || {
                    while let Some(path) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let source = std::fs::read_to_string(path).expect("sample source");
                        let codes = rejection_codes(&source);
                        if !codes.is_empty() {
                            let name = path.strip_prefix(&root).unwrap().display().to_string();
                            rejected.lock().unwrap().insert(name, codes);
                        }
                    }
                })
                .expect("sample worker");
        }
    });

    let expected: BTreeMap<String, BTreeSet<String>> = REJECTED
        .iter()
        .map(|(path, codes)| {
            (
                path.to_string(),
                codes.iter().map(|code| code.to_string()).collect(),
            )
        })
        .collect();
    let rejected = rejected.into_inner().unwrap();
    let differences: Vec<_> = rejected
        .keys()
        .chain(expected.keys())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|path| rejected.get(*path) != expected.get(*path))
        .map(|path| {
            format!(
                "{path}: actual {:?}, listed {:?}",
                rejected.get(path),
                expected.get(path)
            )
        })
        .collect();
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}
