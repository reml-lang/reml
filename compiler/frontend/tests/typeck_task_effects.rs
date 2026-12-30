use std::collections::BTreeSet;

use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{SourceModuleInput, TypecheckConfig, TypecheckDriver, TypecheckReport};

fn infer(source: &str) -> TypecheckReport {
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    TypecheckDriver::infer_module(
        parsed.value.as_ref(),
        &TypecheckConfig::builder()
            .experimental_effects(true)
            .build(),
    )
}

/// 効果の上限を超えた関数と、超えた効果。
fn excess(report: &TypecheckReport) -> Vec<(String, String)> {
    let mut found: Vec<_> = report
        .violations
        .iter()
        .map(|error| {
            assert_eq!(error.code, "effects.contract.mismatch", "{error:?}");
            let effect = error.message.split("超過 `").nth(1).unwrap();
            (
                error.function.clone().unwrap(),
                effect.split('`').next().unwrap().to_string(),
            )
        })
        .collect();
    found.sort();
    found
}

/// `!{io, …}` から `io` を除くと、残る注釈では足りない。
fn requires_io(source: &str, function: &str) {
    let accepted = infer(source);
    assert!(accepted.violations.is_empty(), "{:?}", accepted.violations);
    let report = infer(&source.replace("!{io, ", "!{"));
    assert_eq!(
        excess(&report),
        [(function.to_string(), "io".to_string())],
        "{source}"
    );
}

#[test]
fn starting_a_task_accounts_for_its_body() {
    for expression in [
        "scope { join (spawn body()) }",
        "scope { join (spawn { let n = body(); n }) }",
        "scope { let t = spawn body(); let _ = Task.result(t); 42 }",
        "scope { let t = try spawn load(); Ok(join t) }",
        "race { | body() | 1 }",
        "scope jobs { join (jobs.spawn(() => body())) }",
        "scope jobs { join (jobs.spawn(body)) }",
    ] {
        let result = if expression.contains("try ") {
            "Result<i64, string>"
        } else {
            "i64"
        };
        requires_io(
            &format!(
                "use std.concurrency.task as Task\n\
                 fn body() -> i64 {{ let _ = println(\"body\"); 42 }}\n\
                 fn load() -> Result<i64, string> = Ok(body())\n\
                 fn main() -> {result} !{{io, scheduler, mem}} = {expression}"
            ),
            "main",
        );
    }
}

#[test]
fn standard_functions_account_for_the_work_they_start() {
    for (result, expression) in [
        ("Option<i64>", "Task.race([body, () => 1])"),
        ("Option<i64>", "Task.race([() => 1, () => { let n = body(); n }])"),
        ("Result<i64, List<string>>", "Task.first_ok([() => Ok(1), () => Ok(body())])"),
        ("Result<i64, AsyncError>", "Task.timeout(Duration.from_millis(10), body)"),
        ("Result<i64, AsyncError>", "Task.timeout(Duration.from_millis(10), () => body())"),
    ] {
        requires_io(
            &format!(
                "use std.concurrency.task as Task\nuse std.time.duration as Duration\n\
                 fn body() -> i64 {{ let _ = println(\"body\"); 42 }}\n\
                 fn main() -> {result} !{{io, scheduler, mem, io.timer}} = {expression}"
            ),
            "main",
        );
    }
}

#[test]
fn waiting_accounts_for_the_scheduler_and_the_timer() {
    let source = r#"
use std.concurrency.task as Task
use std.time.duration as Duration
fn collect(task: Task<i64>) -> i64 !{scheduler} = join task
fn outcome(task: Task<i64>) -> Result<i64, AsyncError> !{scheduler, mem} = Task.result(task)
fn sleep() -> () !{scheduler, io.timer} = Task.sleep(Duration.from_millis(1))
fn deadline() -> Result<i64, AsyncError> !{scheduler, io.timer, mem} = Task.timeout(Duration.from_millis(1), () => 1)
"#;
    let accepted = infer(source);
    assert!(accepted.violations.is_empty(), "{:?}", accepted.violations);
    let report = infer(&source.replace("!{scheduler, io.timer", "!{scheduler"));
    let timer = |name: &str| (name.to_string(), "io.timer".to_string());
    assert_eq!(excess(&report), [timer("deadline"), timer("sleep")]);
}

#[test]
fn async_free_rejects_starting_and_waiting() {
    let report = infer(
        r#"
@async_free
fn build() -> (() -> i64) = () => { let _ = println("body"); 42 }
@async_free
fn start() -> i64 = scope { join (spawn 1) }
@async_free
fn choose() -> i64 = race { | 1 | 2 }
@async_free
fn wait(task: Task<i64>) -> i64 = join task
"#,
    );
    let functions: BTreeSet<_> = report
        .violations
        .iter()
        .map(|error| {
            assert_eq!(error.code, "effects.contract.async_free", "{error:?}");
            error.function.as_deref().unwrap()
        })
        .collect();
    assert_eq!(functions, BTreeSet::from(["choose", "start", "wait"]));
}

#[test]
fn task_effects_cross_source_signatures() {
    let provider = ParserDriver::parse(
        r#"
module sample.provider
pub fn body() -> i64 { let _ = println("body"); 42 }
pub fn wait() -> i64 = scope { join (spawn body()) }
"#,
    );
    let consumer = ParserDriver::parse(
        r#"
module sample.consumer
use package.sample.provider as Provider
fn main() -> i64 !{scheduler, io} = Provider.wait()
fn denied() -> i64 !{scheduler} = scope { join (spawn Provider.body()) }
"#,
    );
    assert!(
        provider.diagnostics.is_empty(),
        "{:?}",
        provider.diagnostics
    );
    assert!(
        consumer.diagnostics.is_empty(),
        "{:?}",
        consumer.diagnostics
    );
    let sources = [
        SourceModuleInput {
            module_path: "sample.provider",
            module: provider.value.as_ref().unwrap(),
            source: None,
        },
        SourceModuleInput {
            module_path: "sample.consumer",
            module: consumer.value.as_ref().unwrap(),
            source: None,
        },
    ];
    let report = TypecheckDriver::infer_source_modules(&sources, 1, &TypecheckConfig::default())
        .expect("起動する関数をソース集合で検査する");
    let mismatches: Vec<_> = report
        .violations
        .iter()
        .filter(|v| v.code == "effects.contract.mismatch")
        .collect();
    assert_eq!(mismatches.len(), 1, "{:?}", report.violations);
    assert!(
        mismatches[0].message.contains("超過 `io`"),
        "{mismatches:?}"
    );
}

#[test]
fn task_effects_survive_export_and_import() {
    use reml_contracts::trait_environment::{
        trait_artifact_sha256, PackageIdentity, PackageResolutionLock, ResolvedDependencyEdge,
        ResolvedPackageNode, TraitEnvironmentArtifact, PACKAGE_RESOLUTION_LOCK_SCHEMA,
    };
    use reml_frontend::typeck::{export_trait_environment, TraitArtifactFingerprints};

    let fingerprint = || TraitArtifactFingerprints {
        compiler: "frontend:test".into(),
        stdlib: "stdlib:test".into(),
        source: "task-effects:test".into(),
    };
    let identity = |name: &str, checksum: &str| PackageIdentity {
        name: name.into(),
        resolved_version: "1.0.0".into(),
        source_identity: format!("path:{name}"),
        checksum_sha256: checksum.repeat(64),
    };
    let source = r#"
use std.concurrency.task as Task
pub fn body() -> i64 { let _ = println("body"); 42 }
pub fn first() -> Option<i64> = Task.race([body, () => 1])
pub fn schedule(jobs: TaskScope) -> Task<i64> = jobs.spawn(body)
pub fn collect(task: Task<i64>) -> i64 = join task
"#;
    let parsed = ParserDriver::parse(source);
    let report = infer(source);
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    let package = export_trait_environment(
        parsed.value.as_ref().unwrap(),
        &report.typed_module,
        identity("task-lib", "1"),
        "sample.provider",
        fingerprint(),
    )
    .unwrap();
    let json = serde_json::to_vec(&package).unwrap();
    let package = TraitEnvironmentArtifact::from_json(&json).unwrap();
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: identity("task-consumer", "2"),
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "TaskLib".into(),
            package_id: package.package.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity: package.package.clone(),
            artifact_sha256: trait_artifact_sha256(&package).unwrap(),
            dependencies: vec![],
            reexported_packages: vec![],
        }],
    };
    let input = r#"
use package(TaskLib).sample.provider as Provider
fn main() -> i64 !{scheduler, mem} = scope jobs { Provider.collect(Provider.schedule(jobs)) }
fn run() -> Option<i64> !{scheduler, mem} = Provider.first()
fn wait(task: Task<i64>) -> i64 !{scheduler} = Provider.collect(task)
"#;
    for (source, expected) in [
        (input.to_owned(), false),
        (
            input.replace("!{scheduler, mem}", "!{scheduler, mem, io}"),
            true,
        ),
    ] {
        let parsed = ParserDriver::parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let consumer = TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
            parsed.value.as_ref(),
            &TypecheckConfig::default(),
            &lock,
            "sample.consumer",
            fingerprint(),
            std::slice::from_ref(&package),
            &parsed.path_syntax,
        )
        .unwrap();
        if expected {
            assert!(
                consumer.report.violations.is_empty(),
                "{:?}",
                consumer.report.violations
            );
        } else {
            let excess = excess(&consumer.report);
            assert_eq!(
                excess,
                [("main".into(), "io".into()), ("run".into(), "io".into())]
            );
        }
    }
}
