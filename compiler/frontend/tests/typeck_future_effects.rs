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

#[test]
fn pure_construction_exports_the_future_body_effects() {
    let report = infer(
        r#"
@pure
fn build() -> Future<Int64> = async {
  println("body")
  42
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    let function = &report.typed_module.functions[0];
    assert!(function.effects.is_empty());
    let scheme = &report.typed_module.schemes[function.scheme_id.unwrap()];
    let signature = serde_json::to_value(&scheme.callable_type).unwrap();
    assert_eq!(signature["result"]["kind"], "future");
    assert_eq!(
        signature["result"]["latent_effects"]["effects"],
        serde_json::json!(["io"])
    );
}

#[test]
fn construction_checks_argument_evaluation_and_capture_storage() {
    let report = infer(
        r#"
fn input() -> Int64 { println("argument"); 42 }
async fn unused(value: Int64) -> Int64 = 42
async fn used(value: Int64) -> Int64 = value
fn saved(value: Int64) -> Future<Int64> !{mem} = async { value }
fn missing_io() -> Future<Int64> !{} = unused(input())
fn missing_mem(value: Int64) -> Future<Int64> !{} = async { value }
fn missing_async_fn_mem() -> Future<Int64> !{} = used(42)
"#,
    );
    let errors: Vec<_> = report
        .violations
        .iter()
        .map(|error| {
            (
                error.code,
                error.function.as_deref(),
                error.message.as_str(),
            )
        })
        .collect();
    assert_eq!(errors.len(), 3, "{errors:?}");
    for (function, effect) in [
        ("missing_io", "io"),
        ("missing_mem", "mem"),
        ("missing_async_fn_mem", "mem"),
    ] {
        assert!(
            errors.iter().any(|(code, caller, message)| {
                *code == "effects.contract.mismatch"
                    && *caller == Some(function)
                    && message.contains(&format!("超過 `{effect}`"))
            }),
            "{errors:?}"
        );
    }
}

#[test]
fn no_alloc_accounts_for_the_future_runtime_representation() {
    let report = infer("@no_alloc\nfn build() -> Future<Int64> = async { 42 }");
    assert!(
        report.violations.iter().any(|error| {
            error.code == "effects.contract.no_alloc" && error.function.as_deref() == Some("build")
        }),
        "{:?}",
        report.violations
    );
}

#[test]
fn await_and_spawn_substitute_the_future_argument_effects() {
    let definitions = r#"
fn build() -> Future<Int64> = async { println("body"); 42 }
fn forward(value: Future<Int64>) -> Future<Int64> = value
fn wait(value: Future<Int64>) -> Int64 = await value
fn start(value: Future<Int64>) -> Task<Int64> = spawn value
"#;
    for (expression, result) in [
        ("wait(forward(build()))", "Int64"),
        (
            "join (start(forward(build())))",
            "Result<Int64, AsyncError>",
        ),
    ] {
        let denied = infer(&format!(
            "{definitions}\nfn main() -> {result} !{{scheduler}} = {expression}"
        ));
        assert!(
            denied
                .violations
                .iter()
                .any(|error| error.code == "effects.contract.mismatch"),
            "{:?}",
            denied.violations
        );
        let allowed = infer(&format!(
            "{definitions}\nfn main() -> {result} !{{scheduler, io}} = {expression}"
        ));
        assert!(allowed.violations.is_empty(), "{:?}", allowed.violations);
    }
}

#[test]
fn nested_futures_keep_their_own_effects_when_returned_by_await() {
    let definitions = r#"
fn build() -> Future<Int64> = async { println("inner"); 42 }
async fn nest() -> Future<Int64> !{} = build()
fn extract(value: Future<Future<Int64>>) -> Future<Int64> = await value
fn forward<T>(value: T) -> T = value
fn outer_only() -> Future<Int64> !{scheduler} = await nest()
"#;
    let entry = "fn main() -> Int64 !{scheduler, io} = await forward(extract(nest()))";
    let accepted = infer(&format!("{definitions}\n{entry}"));
    assert!(accepted.violations.is_empty(), "{:?}", accepted.violations);

    let entry = entry.replace("scheduler, io", "scheduler");
    let rejected = infer(&format!("{definitions}\n{entry}"));
    assert_eq!(rejected.violations.len(), 1, "{:?}", rejected.violations);
    assert_eq!(rejected.violations[0].code, "effects.contract.mismatch");
    assert!(rejected.violations[0].message.contains("超過 `io`"));
}

#[test]
fn standard_task_start_accounts_for_scheduler_and_body_effects() {
    let source = r#"
use std.concurrency.task as Task
fn start(value: Future<Int64>) -> Task<Int64> = Task.spawn(value)
fn build() -> Future<Int64> = async { println("body"); 42 }
fn run() -> Task<Int64> !{scheduler, io} = start(build())
"#;
    let accepted = infer(source);
    assert!(accepted.violations.is_empty(), "{:?}", accepted.violations);

    for (allowed, missing) in [("scheduler", "io"), ("io", "scheduler")] {
        let denied = infer(&source.replace("scheduler, io", allowed));
        assert_eq!(denied.violations.len(), 1, "{:?}", denied.violations);
        assert_eq!(denied.violations[0].code, "effects.contract.mismatch");
        assert!(denied.violations[0]
            .message
            .contains(&format!("超過 `{missing}`")));
    }
}

#[test]
fn standard_future_constructors_separate_allocation_from_execution() {
    let definitions = r#"
use std.concurrency.task as Task
use std.time.duration as Duration
fn sleep() -> Future<()> !{mem} = Task.sleep_async(Duration.from_millis(1))
fn deadline() -> Future<Result<Int64, AsyncError>> !{mem} =
  Task.timeout(async { println("body"); 42 }, Duration.from_millis(10))
fn mapping(value: Future<Int64>, mapper: fn(Int64) -> Int64) -> Future<Int64> !{mem} =
  Task.future.map(value, mapper)
fn prepare() -> Future<Int64> !{mem} = mapping(async { 42 }, |v| { println("mapper"); v })
"#;
    let accepted = infer(&format!(
        "{definitions}\nfn wait() -> () !{{mem, scheduler, io.timer}} = await sleep()\n\
         fn start() -> Task<Result<Int64, AsyncError>> !{{mem, scheduler, io.timer, io}} = Task.spawn(deadline())\n\
         fn run() -> Int64 !{{mem, scheduler, io}} = await prepare()"
    ));
    assert!(accepted.violations.is_empty(), "{:?}", accepted.violations);

    let denied = infer(&format!(
        "{definitions}\nfn wait() -> () !{{mem, scheduler}} = await sleep()\n\
         fn start() -> Task<Result<Int64, AsyncError>> !{{mem, scheduler, io.timer}} = Task.spawn(deadline())\n\
         fn run() -> Int64 !{{mem, scheduler}} = await prepare()"
    ));
    assert_eq!(denied.violations.len(), 3, "{:?}", denied.violations);
    for (name, effect) in [("wait", "io.timer"), ("start", "io"), ("run", "io")] {
        assert!(
            denied.violations.iter().any(|violation| {
                violation.function.as_deref() == Some(name)
                    && violation.code == "effects.contract.mismatch"
                    && violation.message.contains(&format!("超過 `{effect}`"))
            }),
            "{name}: {:?}",
            denied.violations
        );
    }
}

#[test]
fn mapping_keeps_effects_of_futures_returned_by_mapper() {
    let source = r#"
use std.concurrency.task as Task
fn make() -> Future<Future<Int64>> !{mem} = Task.future.map(async { 42 }, |_| async { println("inner"); 42 })
fn outer_only() -> Future<Int64> !{mem, scheduler} = await make()
fn full() -> Int64 !{mem, scheduler, io} = await outer_only()
"#;
    let accepted = infer(source);
    assert!(accepted.violations.is_empty(), "{:?}", accepted.violations);
    let rejected = infer(&source.replace("scheduler, io", "scheduler"));
    assert_eq!(rejected.violations.len(), 1, "{:?}", rejected.violations);
    assert!(rejected.violations[0].message.contains("超過 `io`"));
}

#[test]
fn mapping_checks_effects_of_a_future_passed_to_the_mapper() {
    let definitions = r#"
use std.concurrency.task as Task
fn input() -> Future<Future<Int64>> = async { async { println("inner"); 42 } }
fn mapping(value: Future<Future<Int64>>, mapper: fn(Future<Int64>) -> Int64) -> Future<Int64> !{mem} =
  Task.future.map(value, mapper)
fn extract(value: Future<Int64>) -> Int64 = await value
"#;
    for mapper in ["extract", "|value| await value"] {
        let accepted = infer(&format!(
            "{definitions}\nfn main() -> Int64 !{{io, scheduler, mem}} = await mapping(input(), {mapper})"
        ));
        assert!(
            accepted.violations.is_empty(),
            "{mapper}: {:?}",
            accepted.violations
        );
        let denied = infer(&format!(
            "{definitions}\nfn main() -> Int64 !{{scheduler, mem}} = await mapping(input(), {mapper})"
        ));
        assert_eq!(
            denied.violations.len(),
            1,
            "{mapper}: {:?}",
            denied.violations
        );
        assert!(denied.violations[0].message.contains("超過 `io`"));
    }
}

#[test]
fn async_function_annotation_is_the_eventual_body_bound() {
    let source = r#"
async fn do_later() -> Int64 !{io} { println("body"); 42 }
@pure
fn build() -> Future<Int64> = do_later()
fn main() -> Int64 !{io, scheduler} = await build()
"#;
    let accepted = infer(source);
    assert!(accepted.violations.is_empty(), "{:?}", accepted.violations);
    let denied = infer(&source.replacen("!{io}", "!{}", 1));
    assert!(denied.violations.iter().any(|error| {
        error.code == "effects.contract.mismatch" && error.function.as_deref() == Some("do_later")
    }));
}

#[test]
fn join_charges_only_the_wait_and_async_free_sees_scheduler_use() {
    let report = infer(
        r#"
@async_free
fn build() -> Future<Int64> = async { println("body"); 42 }
fn collect(task: Task<Int64>) -> Result<Int64, AsyncError> !{scheduler} = join task
@async_free
fn wait(future: Future<Int64>) -> Int64 = await future
"#,
    );
    let sites: Vec<_> = report
        .violations
        .iter()
        .map(|error| (error.code, error.function.as_deref()))
        .collect();
    assert!(
        sites.contains(&("effects.contract.async_free", Some("wait"))),
        "{sites:?}"
    );
    assert!(
        sites.iter().all(|(_, function)| *function == Some("wait")),
        "{sites:?}"
    );
}

#[test]
fn future_effects_cross_source_signatures() {
    let provider = ParserDriver::parse(
        r#"
module sample.provider
pub fn build() -> Future<Int64> = async { println("body"); 42 }
pub fn forward<T>(value: T) -> T = value
pub fn wait(value: Future<Int64>) -> Int64 = await value
"#,
    );
    let consumer = ParserDriver::parse(
        r#"
module sample.consumer
use package.sample.provider as Provider
fn main() -> Int64 !{scheduler} = Provider.wait(Provider.forward(Provider.build()))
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
        .expect("Futureを返す関数と実行する関数をソース集合で検査する");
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
fn future_effects_survive_export_and_import() {
    use reml_contracts::trait_environment::{
        trait_artifact_sha256, PackageIdentity, PackageResolutionLock, ResolvedDependencyEdge,
        ResolvedPackageNode, TraitEnvironmentArtifact, PACKAGE_RESOLUTION_LOCK_SCHEMA,
    };
    use reml_frontend::typeck::{export_trait_environment, TraitArtifactFingerprints};

    let fingerprint = || TraitArtifactFingerprints {
        compiler: "frontend:test".into(),
        stdlib: "stdlib:test".into(),
        source: "future-effects:test".into(),
    };
    let identity = |name: &str, checksum: &str| PackageIdentity {
        name: name.into(),
        resolved_version: "1.0.0".into(),
        source_identity: format!("path:{name}"),
        checksum_sha256: checksum.repeat(64),
    };
    let source = r#"
use std.concurrency.task as Task
pub fn build() -> Future<Int64> = async { println("body"); 42 }
pub fn nest() -> Future<Future<Int64>> = async { build() }
pub fn extract(value: Future<Future<Int64>>) -> Future<Int64> = await value
pub fn forward<T>(value: T) -> T = value
pub fn schedule(value: Future<Int64>) -> Task<Int64> = spawn value
pub fn mapping(value: Future<Int64>, mapper: fn(Int64) -> Int64) -> Future<Int64> !{mem} =
  Task.future.map(value, mapper)
"#;
    let parsed = ParserDriver::parse(source);
    let report = infer(source);
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    let package = export_trait_environment(
        parsed.value.as_ref().unwrap(),
        &report.typed_module,
        identity("future-lib", "1"),
        "sample.provider",
        fingerprint(),
    )
    .unwrap();
    let json = serde_json::to_vec(&package).unwrap();
    let package = TraitEnvironmentArtifact::from_json(&json).unwrap();
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: identity("future-consumer", "2"),
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "FutureLib".into(),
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
use package(FutureLib).sample.provider as Provider
fn mapped() -> Future<Int64> !{mem} = Provider.mapping(async { 42 }, |v| { println("mapper"); v })
fn main() -> Result<Int64, AsyncError> !{scheduler, mem} = join (Provider.schedule(Provider.forward(Provider.extract(Provider.nest()))))
fn run() -> Int64 !{scheduler, mem} = await mapped()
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
            for name in ["main", "run"] {
                assert!(
                    consumer.report.violations.iter().any(|error| {
                        error.function.as_deref() == Some(name)
                            && error.code == "effects.contract.mismatch"
                            && error.message.contains("超過 `io`")
                    }),
                    "{:?}",
                    consumer.report.violations
                );
            }
        }
    }
}
