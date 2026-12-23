use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};
use std::fs;

fn parse_module(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(
        result.diagnostics.is_empty(),
        "パーサでエラーが発生しました: {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| &diag.message)
            .collect::<Vec<_>>()
    );
    result.value.expect("AST を取得できるはず")
}

fn typecheck_source(source: &str) -> TypecheckReport {
    let module = parse_module(source);
    TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default())
}

// runtime-bridge surface bindings
#[test]
fn std_system_config_compatibility_profile_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.system.config as Config

fn main() -> int {
  let profile: Result<ConfigCompatibility, Diagnostic> =
    Config.compatibility_profile("strict-json")
  let _ = profile
  0
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.system.config compatibility_profile binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_system_config_compatibility_constructor_paths_are_typechecked() {
    let report = typecheck_source(
        r#"
fn canonical(format: ConfigFormat) -> ConfigCompatibility {
  let _ = std.system.config.config_compatibility.default()
  std.system.config.config_compatibility.stable(format)
}

fn legacy(format: ConfigFormat) -> ConfigCompatibility {
  let _ = std.system.config.ConfigCompatibility.default()
  std.system.config.ConfigCompatibility.stable(format)
}
"#,
    );
    let codes = report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect::<Vec<_>>();
    assert_eq!(
        codes,
        ["api.deprecated_alias", "api.deprecated_alias"],
        "{:?}",
        report.violations,
    );
}

#[test]
fn std_system_config_manifest_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.encode.manifest as Manifest
use std.system.config as Config

fn manifest_flow(
  path: Path,
  manifest: Manifest,
  signature: DslExportSignature<Json>
) -> Result<Set<EffectTag>, Diagnostic> {
  let loaded: Manifest = try Manifest.load_manifest(path)
  let _ = try Manifest.validate_manifest(loaded)
  let effects: Set<EffectTag> = try Manifest.declared_effects(manifest, "sample")
  let updated: Manifest = Manifest.update_dsl_signature(manifest, "sample", signature)
  let _ = Manifest.iter_dsl(updated)
  Ok(effects)
}

fn manifest_namespace(path: Path) -> Result<Manifest, Diagnostic> {
  Manifest.load_manifest(path)
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.system.config manifest binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_encode_manifest_runtime_smoke_sample_is_typechecked() {
    let source = fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-encode-manifest-load-validate-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.encode.manifest runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_encode_manifest_dsl_fixed_smoke_sample_is_typechecked() {
    let source = fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-encode-manifest-dsl-fixed-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.encode.manifest dsl fixed smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_system_config_run_config_bridge_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.system.config as Config

fn bridge_flow(
  cfg: RunConfig,
  compat: ConfigCompatibility,
  format: ConfigFormat,
  stage: Stage,
  options: ResolveCompatOptions
) -> int {
  let profiled: ConfigCompatibility =
    Config.compatibility_profile_for_stage(format, stage)
  let merged: RunConfig = Config.with_compat(cfg, compat)
  let resolved: ResolvedConfigCompatibility = Config.resolve_compat(options)
  let _ = profiled
  let _ = merged
  let _ = resolved
  0
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.system.config RunConfig 連携 binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_system_config_parse_yaml_stream_minimal_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.io as IO
use std.errors.result as Errors
use std.encode.schema as Schema
use std.system.config as Config

pub type AppConfig

fn app_schema() -> Schema<AppConfig> {
  Schema.schema("AppConfig", |_builder| ())
}

fn parse_stream(reader: Reader) -> Result<Result<AppConfig, Diagnostic>, IoError> !{io, io_blocking, write, config} {
  let buffered_reader: BufferedReader<Reader> = try Errors.map_error(IO.buffered(reader, 4096), |failure| failure.cause)
  Ok(Config.parse_yaml_stream(buffered_reader, app_schema()))
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.system.config parse_yaml_stream 最小 binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_system_config_parse_yaml_stream_practical_entrypoint_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.io as IO
use std.errors.result as Errors
use std.path as Path
use std.encode.schema as Schema
use std.system.config as Config

pub type AppConfig

fn app_schema() -> Schema<AppConfig> {
  Schema.schema("AppConfig", |_builder| ())
}

fn open_buffered_reader(path: Path) -> Result<BufferedReader<Reader>, IoError> !{io, io_blocking, write} {
  let reader = try IO.reader_open(Path.to_string(path))
  Errors.map_error(IO.buffered(reader, 64 * 1024), |failure| failure.cause)
}

fn run_config_load(path: Path) -> Result<Result<AppConfig, Diagnostic>, IoError> !{io, io_blocking, write, config} {
  let buffered_reader = try open_buffered_reader(path)
  Ok(Config.parse_yaml_stream(buffered_reader, app_schema()))
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.system.config parse_yaml_stream practical entrypoint で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_system_config_runtime_api_binding_bundle_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.encode.schema as Schema
use std.path as Path
use std.system.config as Config

type alias List<T> = [T]

type Option<T> =
  | Some(T)
  | None

type alias Service = {
  port: int,
  name: string,
  host: string,
  enabled: bool,
  tags: List<string>,
  timeout_seconds: Option<float>,
  notes: Option<string>,
}

type alias ConfigSchemaHints = {
  manifest_path: Option<string>,
  compatibility: string,
  feature_guard: List<string>,
  diff: List<string>,
}

type alias AppConfig = {
  service: Service,
  schema: ConfigSchemaHints,
}

fn app_schema() -> Schema<AppConfig> =
  Schema.schema("AppConfig", |_builder| ())

fn desired_config() -> AppConfig =
  {
    service: {
      port: 8080,
      name: "std-system-config-runtime-api",
      host: "127.0.0.1",
      enabled: false,
      tags: ["edge", "canary"],
      timeout_seconds: Some(2.0),
      notes: Some("patched by apply_diff"),
    },
    schema: {
      manifest_path: None,
      compatibility: "yaml-stream-current",
      feature_guard: ["config.parse.yaml-stream"],
      diff: [],
    },
  }

fn run_runtime_config(path: Path) -> Result<AppConfig, Diagnostic> !{io, config} {
  let schema = app_schema()
  let loaded = try Config.load(path, schema)
  let _ = try Config.validate(loaded, schema)
  let comparison = try Config.compare(loaded, desired_config(), schema)
  match comparison with
  | ConfigComparison.Unchanged -> Ok(loaded)
  | ConfigComparison.Changed(patch) -> Config.apply_diff(loaded, patch, schema)
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.system.config runtime API surface owner binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

// representative sample owners
#[test]
fn std_system_config_practical_config_load_sample_is_typechecked() {
    let source =
        fs::read_to_string("../../tests/examples/practical/std_system_config/config_load/canonical.reml")
            .expect("sample file should exist");
    let report = typecheck_source(&source);

    assert!(
        report.violations.is_empty(),
        "config_load 最小入口 representative sample で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_system_config_invalid_decode_smoke_sample_is_typechecked() {
    let source = fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-config-load-invalid-smoke.reml",
    )
    .expect("invalid smoke sample should exist");
    let report = typecheck_source(&source);

    assert!(
        report.violations.is_empty(),
        "config_load invalid decode smoke sample で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_system_config_runtime_api_practical_sample_is_typechecked() {
    let source =
        fs::read_to_string("../../tests/examples/practical/std_system_config/runtime_api/canonical.reml")
            .expect("runtime api sample file should exist");
    let report = typecheck_source(&source);

    assert!(
        report.violations.is_empty(),
        "runtime_api representative owner sample で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}
