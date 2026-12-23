use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

fn typecheck(source: &str) -> Vec<String> {
    let parsed = ParserDriver::parse(source);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse diagnostics: {:?}",
        parsed.diagnostics
    );
    let module = parsed.value.expect("module");
    TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default())
        .violations
        .into_iter()
        .map(|violation| format!("{}:{}", violation.code, violation.message))
        .collect()
}

#[test]
fn eight_actor_resource_apis_accept_canonical_signatures() {
    let violations = typecheck(
        r#"
use std.concurrency.actor as Actor
use std.concurrency.resource.cpu_quota as CpuQuotaApi
use std.concurrency.resource.memory_limit as MemoryLimitApi

fn actor_ops(
  system: ActorSystem,
  metrics: ChannelMetricsHandle,
  target: ActorRef<string>,
) {
  let _: fn(ActorSystem, fn() -> int, fn(string, int, ActorContext) -> Future<Unit>) -> Result<ActorRef<string>, AsyncError> = Actor.spawn_actor
  let _: Result<(), AsyncError> = Actor.tell(target, "hello")
  let _: Result<ChannelMetricsSample, AsyncError> = Actor.snapshot_channel_metrics(metrics)
}

fn resource_ops(quota: CpuQuota) {
  let _: Result<CpuQuota, ResourceLimitError> = CpuQuotaApi.cores(2)
  let _: Result<CpuQuota, ResourceLimitError> = CpuQuotaApi.fraction(0.5)
  let _: Result<CpuQuota, ResourceLimitError> = CpuQuotaApi.milli_cores(500)
  let _: Result<CpuQuotaNormalized, ResourceLimitError> = CpuQuotaApi.normalize(quota, 8, 4)
  let _: Result<MemoryLimit, ResourceLimitError> = MemoryLimitApi.hard(1048576)
}
"#,
    );
    assert!(violations.is_empty(), "violations: {violations:?}");
}

#[test]
fn cpu_quota_normalize_requires_a_target_quota() {
    let violations = typecheck(
        r#"
use std.concurrency.resource.cpu_quota as CpuQuotaApi

fn wrong() -> Result<CpuQuotaNormalized, ResourceLimitError> {
  CpuQuotaApi.normalize(8, 4)
}
"#,
    );
    assert!(!violations.is_empty());
}

#[test]
fn positive_resource_constructors_keep_fallible_types() {
    let violations = typecheck(
        r#"
use std.concurrency.resource.memory_limit as MemoryLimitApi

fn wrong() -> MemoryLimit {
  MemoryLimitApi.hard(1024)
}
"#,
    );
    assert!(!violations.is_empty());
}
