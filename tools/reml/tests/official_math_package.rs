use reml_contracts::trait_environment::{
    trait_artifact_sha256, PackageIdentity, PackageResolutionLock, ResolvedDependencyEdge,
    ResolvedPackageNode, TraitEnvironmentArtifact, PACKAGE_RESOLUTION_LOCK_SCHEMA,
};
use std::process::Command;

#[test]
fn official_math_reaches_native_aot_and_wasm_fails_closed() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    let frontend = std::env::var_os("REML_FRONTEND")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            repository
                .join("compiler/frontend/target/debug")
                .join(format!("reml_frontend{}", std::env::consts::EXE_SUFFIX))
        });
    assert!(
        frontend.is_file(),
        "missing frontend: {}",
        frontend.display()
    );

    let temp = tempfile::tempdir().expect("official math package workspace");
    let package_source = temp.path().join("reml-official-math.reml");
    let identity_path = temp.path().join("reml-official-math.identity.json");
    let artifact_path = temp.path().join("reml-official-math.traits.json");
    std::fs::write(&package_source, "module Official.Math\n").expect("write package source");
    let identity = PackageIdentity {
        name: "reml-official-math".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:packages/reml-official-math".into(),
        checksum_sha256: "2".repeat(64),
    };
    std::fs::write(&identity_path, serde_json::to_vec(&identity).unwrap()).expect("write identity");
    let export = Command::new(&frontend)
        .args([
            "--emit-trait-artifact",
            artifact_path.to_str().unwrap(),
            "--package-identity",
            identity_path.to_str().unwrap(),
            package_source.to_str().unwrap(),
        ])
        .output()
        .expect("export official math artifact");
    assert_eq!(
        export.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&export.stderr)
    );
    let artifact = TraitEnvironmentArtifact::from_json(
        &std::fs::read(&artifact_path).expect("read package artifact"),
    )
    .expect("validate package artifact");
    let lock_path = temp.path().join("reml.package-resolution.json");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "OfficialMath".into(),
            package_id: identity.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity,
            artifact_sha256: trait_artifact_sha256(&artifact).expect("artifact hash"),
            dependencies: Vec::new(),
            reexported_packages: Vec::new(),
        }],
    };
    std::fs::write(&lock_path, serde_json::to_vec(&lock).unwrap()).expect("write lock");

    let consumer = temp.path().join("consumer.reml");
    std::fs::write(
        &consumer,
        r#"module Packages.Consumer
use package(OfficialMath).official.math as Math
use package(OfficialMath).official.math.{array as ArrayMath, mean as average}
use std.collections.list as List

fn twice(value: Float) -> Float = value * 2.0
fn add(accumulator: Float, value: Float) -> Result<Float, StatsError> = Ok(accumulator + value)
fn shape3() -> List<UInt> = List.push_back(List.empty(), 3 as UInt)
fn values3(first: Float, second: Float, third: Float) -> List<Float> =
  List.push_back(List.push_back(List.push_back(List.empty(), first), second), third)

fn array1(first: Float) -> Array<Float> {
  { shape: List.singleton(1 as UInt), values: List.singleton(first) }
}

fn array2(first: Float, second: Float) -> Array<Float> {
  { shape: List.singleton(2 as UInt), values: List.push_back(List.singleton(first), second) }
}

fn statistics_boundaries() -> Int {
  let first = array1(4.0)
  let values = array2(1.0, 3.0)
  let recovering: Array<Float> = {
    shape: List.singleton(4 as UInt),
    values: List.push_back(values3(-1.35e154, 1.35e154, 0.0), 0.0)
  }
  let nan = 0.0 / 0.0
  let infinity = 1.0 / 0.0
  let ignore: StatsOptions = { ignore_nan: true, min_count: 1 as UInt }
  let require_two: StatsOptions = { ignore_nan: true, min_count: 2 as UInt }
  let strict: StatsOptions = { ignore_nan: false, min_count: 1 as UInt }
  let population: VarianceOptions = { ignore_nan: false, min_count: 1 as UInt, delta_degrees: 0 as UInt }
  let sample: VarianceOptions = { ignore_nan: false, min_count: 1 as UInt, delta_degrees: 1 as UInt }
  match (Math.variance(first, population), Math.variance(values, population), Math.variance(values, sample)) with
    | (Ok(single), Ok(pop), Ok(samp)) ->
      if single != 0.0 || pop != 1.0 || samp != 2.0 then 31
      else {
        match (Math.variance(first, sample), Math.variance(array2(-1e308, 1e308), population), Math.mean(array2(nan, 3.0), ignore), Math.mean(array2(nan, 3.0), strict)) with
          | (Err(StatsError.InsufficientData), Err(StatsError.NumericalInstability), Ok(ignored), Err(StatsError.NonFiniteInput)) ->
            if ignored != 3.0 then 32
            else {
              match (Math.correlation(first, first, strict), Math.correlation(first, values, strict), Math.correlation(array2(nan, 2.0), array2(infinity, 3.0), ignore), Math.correlation(array2(2.0, 2.0), values, strict)) with
                | (Err(StatsError.InsufficientData), Err(StatsError.LengthMismatch), Err(StatsError.NonFiniteInput), Err(StatsError.ZeroVariance)) ->
                  match (Math.quantile(array2(-1e308, 1e308), 0.5, QuantileMethod.Linear), Math.quantile(values, 1.1, QuantileMethod.Linear), Math.mean(array2(nan, 3.0), require_two), Math.variance(array2(-1e154, 1e154), population), Math.variance(recovering, population)) with
                    | (Ok(median), Err(StatsError.InvalidProbability), Err(StatsError.InsufficientData), Ok(spread), Ok(recovered)) ->
                      if median == 0.0 && spread > 9e307 && spread < 1.1e308 && recovered > 9e307 && recovered < 9.2e307 then 0 else 33
                    | _ -> 34
                | _ -> 35
            }
          | _ -> 36
      }
    | _ -> 37
}

fn main() -> Int {
  let values: Array<Float> = { shape: shape3(), values: values3(1.0, 2.0, 3.0) }
  let other: Array<Float> = { shape: shape3(), values: values3(2.0, 4.0, 6.0) }
  let stats: StatsOptions = { ignore_nan: false, min_count: 1 as UInt }
  let variance_options: VarianceOptions = { ignore_nan: false, min_count: 1 as UInt, delta_degrees: 1 as UInt }
  let reducer: Reducer<Float, Float> = { initial: 0.0, step: add }
  let _ = ArrayMath.broadcast(values, other)
  let _ = Math.map(values, twice)
  let _ = average(values, stats)
  let _ = Math.variance(values, variance_options)
  let _ = Math.correlation(values, other, stats)
  let median = Math.quantile(values, 0.5, QuantileMethod.Linear)
  let _ = Math.reduce(values, reducer)
  match median with
  | Ok(value) -> if value == 2.0 then statistics_boundaries() else 21
  | Err(_) -> 22
}
"#,
    )
    .expect("write consumer");

    let mir_path = temp.path().join("official-math.mir.json");
    let lower = Command::new(&frontend)
        .args([
            "--output",
            "json",
            "--emit-mir",
            mir_path.to_str().unwrap(),
            "--trait-lock",
            lock_path.to_str().unwrap(),
            "--trait-artifact",
            artifact_path.to_str().unwrap(),
            consumer.to_str().unwrap(),
        ])
        .output()
        .expect("lower official math consumer");
    assert_eq!(
        lower.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&lower.stdout)
    );
    assert!(mir_path.is_file(), "official math MIR was not emitted");

    let aot = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--trait-lock",
            lock_path.to_str().unwrap(),
            "--trait-artifact",
            artifact_path.to_str().unwrap(),
            consumer.to_str().unwrap(),
        ])
        .output()
        .expect("run official math consumer");
    assert_eq!(
        aot.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&aot.stdout),
        String::from_utf8_lossy(&aot.stderr)
    );

    let wasm = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--target",
            "wasm32-wasip2",
            "--entry",
            "reactor",
            "--trait-lock",
            lock_path.to_str().unwrap(),
            "--trait-artifact",
            artifact_path.to_str().unwrap(),
            consumer.to_str().unwrap(),
        ])
        .output()
        .expect("reject official math Wasm consumer");
    assert_ne!(wasm.status.code(), Some(0));
    let diagnostic = String::from_utf8_lossy(&wasm.stderr);
    assert!(
        diagnostic.contains("target.wasm.native_ffi_unsupported"),
        "{diagnostic}"
    );
}
