//! Engine availability projection for the public `std.parse` surface.
//!
//! The surface fixture matrix generated during production hardening is authoritative.
//! This view shares operation, engine, and evidence stage information across the CLI, LSP, and docs.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const MATRIX_SOURCE: &str = "libraries/std/parse/api/surface-fixture-matrix.csv";
const MATRIX: &str = include_str!("../../../libraries/std/parse/api/surface-fixture-matrix.csv");

pub const STD_PARSE_AVAILABILITY_SCHEMA: &str = "reml.std.parse.availability/1";
pub const MIR_VERIFIED_RUN: &str = "PH6-CLOSE-20260830T145000+0900";
pub const NATIVE_AOT_VERIFIED_RUN: &str = "PH6-CLOSE-20260830T145000+0900";
pub const LLVM_JIT_VERIFIED_RUN: &str = "PH7-S7.5-20260830T183000+0900";
pub const WASM_VERIFIED_RUN: &str = "PH7-S7.4-20260830T173000+0900";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StdParseAvailabilityStatus {
    Supported,
    Blocked,
    Unsupported,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct StdParseEngineAvailability {
    pub engine: String,
    pub status: StdParseAvailabilityStatus,
    pub evidence_stage: String,
    pub covered_operations: usize,
    pub total_operations: usize,
    pub reason_code: String,
    pub owner: String,
    pub tracking_item: String,
    pub reopen_condition: String,
    pub fallback_allowed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_verified_run: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct StdParseOperationAvailability {
    pub operation: String,
    pub contract_route: String,
    pub fixture_ids: Vec<String>,
    pub engines: Vec<StdParseEngineAvailability>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct StdParseAvailabilityProjection {
    pub schema: String,
    pub source: String,
    pub source_sha256: String,
    pub operation_count: usize,
    pub engines: Vec<StdParseEngineAvailability>,
    pub operations: Vec<StdParseOperationAvailability>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct MatrixRow {
    operation: String,
    contract_route: String,
    fixture_ids: Vec<String>,
    mir_pass: bool,
    native_aot_pass: bool,
}

fn matrix_rows() -> Result<Vec<MatrixRow>, String> {
    let mut rows = Vec::new();
    for line in MATRIX
        .lines()
        .skip(1)
        .filter(|line| !line.trim().is_empty())
    {
        let columns = line
            .split(',')
            .map(|column| column.trim_matches('"'))
            .collect::<Vec<_>>();
        if columns.len() != 7 {
            return Err(format!("std.parse availability matrix列数不正: {line}"));
        }
        rows.push(MatrixRow {
            operation: columns[1].into(),
            contract_route: columns[2].into(),
            fixture_ids: columns[3]
                .split(';')
                .filter(|fixture| !fixture.is_empty())
                .map(str::to_string)
                .collect(),
            mir_pass: columns[4] == "pass",
            native_aot_pass: columns[5] == "pass",
        });
    }
    Ok(rows)
}

fn evidenced_engine(engine: &str, covered: usize, total: usize) -> StdParseEngineAvailability {
    let (owner, run) = match engine {
        "mir" => ("compiler/interpreter", MIR_VERIFIED_RUN),
        "native_aot" => ("compiler/backend/llvm + runtime", NATIVE_AOT_VERIFIED_RUN),
        _ => unreachable!("supported std.parse engine is fixed"),
    };
    StdParseEngineAvailability {
        engine: engine.into(),
        status: if covered == total {
            StdParseAvailabilityStatus::Supported
        } else {
            StdParseAvailabilityStatus::Blocked
        },
        evidence_stage: "public_e2e".into(),
        covered_operations: covered,
        total_operations: total,
        reason_code: if covered == total {
            "std.parse.availability.public_e2e_verified"
        } else {
            "std.parse.availability.public_e2e_missing"
        }
        .into(),
        owner: owner.into(),
        tracking_item: "PH1-PH6".into(),
        reopen_condition: "matrixまたはowner実装のdigest変更時にpublic E2Eを再実行する".into(),
        fallback_allowed: false,
        last_verified_run: (covered == total).then(|| run.into()),
    }
}

fn supported_jit(total: usize) -> StdParseEngineAvailability {
    StdParseEngineAvailability {
        engine: "llvm_jit".into(),
        status: StdParseAvailabilityStatus::Supported,
        evidence_stage: "public_e2e".into(),
        covered_operations: total,
        total_operations: total,
        reason_code: "std.parse.availability.public_e2e_verified".into(),
        owner: "compiler/execution".into(),
        tracking_item: "PH7-J".into(),
        reopen_condition: "provider image、lowering ABI、surface matrixの変更時に再実行する".into(),
        fallback_allowed: false,
        last_verified_run: Some(LLVM_JIT_VERIFIED_RUN.into()),
    }
}

fn wasm_availability(covered: usize, total: usize) -> StdParseEngineAvailability {
    StdParseEngineAvailability {
        engine: "wasm".into(),
        status: if covered == total {
            StdParseAvailabilityStatus::Supported
        } else {
            StdParseAvailabilityStatus::Unsupported
        },
        evidence_stage: "public_e2e".into(),
        covered_operations: covered,
        total_operations: total,
        reason_code: if covered == total {
            "std.parse.availability.public_e2e_verified"
        } else {
            "target.wasm.partial_provider_coverage"
        }
        .into(),
        owner: "compiler/backend/wasm + runtime".into(),
        tracking_item: "PH7-W".into(),
        reopen_condition: "残る205 operationのportable providerとpublic E2Eを実装する".into(),
        fallback_allowed: false,
        last_verified_run: Some(WASM_VERIFIED_RUN.into()),
    }
}

fn wasm_operation_supported(operation: &str) -> bool {
    matches!(
        operation,
        "std.parse.identifier"
            | "std.parse.many"
            | "std.parse.run"
            | "std.parse.run_config.default"
    )
}

pub fn projection() -> Result<StdParseAvailabilityProjection, String> {
    let rows = matrix_rows()?;
    if rows.is_empty() {
        return Err("std.parse availability matrixが空です".into());
    }
    let total = rows.len();
    let mir_covered = rows.iter().filter(|row| row.mir_pass).count();
    let native_covered = rows.iter().filter(|row| row.native_aot_pass).count();
    let engines = vec![
        evidenced_engine("mir", mir_covered, total),
        evidenced_engine("native_aot", native_covered, total),
        supported_jit(total),
        wasm_availability(4, total),
    ];
    let operations = rows
        .into_iter()
        .map(|row| {
            let operation_engines = vec![
                evidenced_engine("mir", usize::from(row.mir_pass), 1),
                evidenced_engine("native_aot", usize::from(row.native_aot_pass), 1),
                supported_jit(1),
                wasm_availability(usize::from(wasm_operation_supported(&row.operation)), 1),
            ];
            StdParseOperationAvailability {
                operation: row.operation,
                contract_route: row.contract_route,
                fixture_ids: row.fixture_ids,
                engines: operation_engines,
            }
        })
        .collect();
    Ok(StdParseAvailabilityProjection {
        schema: STD_PARSE_AVAILABILITY_SCHEMA.into(),
        source: MATRIX_SOURCE.into(),
        source_sha256: format!("{:x}", Sha256::digest(MATRIX.as_bytes())),
        operation_count: total,
        engines,
        operations,
    })
}

pub fn operation(operation: &str) -> Result<Option<StdParseOperationAvailability>, String> {
    Ok(projection()?
        .operations
        .into_iter()
        .find(|entry| entry.operation == operation))
}

pub fn render_markdown_summary(projection: &StdParseAvailabilityProjection) -> String {
    let mut lines = vec![
        format!("schema: `{}`<br>", projection.schema),
        format!("source SHA-256: `{}`<br>", projection.source_sha256),
        format!("operation count: `{}`", projection.operation_count),
        String::new(),
        "| engine | status | evidence stage | coverage | reason code | tracking | fallback |"
            .into(),
        "| --- | --- | --- | ---: | --- | --- | --- |".into(),
    ];
    for engine in &projection.engines {
        let status = match engine.status {
            StdParseAvailabilityStatus::Supported => "supported",
            StdParseAvailabilityStatus::Blocked => "blocked",
            StdParseAvailabilityStatus::Unsupported => "unsupported",
        };
        lines.push(format!(
            "| `{}` | `{}` | `{}` | {} / {} | `{}` | `{}` | prohibited |",
            engine.engine,
            status,
            engine.evidence_stage,
            engine.covered_operations,
            engine.total_operations,
            engine.reason_code,
            engine.tracking_item,
        ));
    }
    lines.join("\n")
}

pub fn validate_projection(projection: &StdParseAvailabilityProjection) -> Result<(), String> {
    if projection.schema != STD_PARSE_AVAILABILITY_SCHEMA {
        return Err(format!(
            "std.parse availability schema不正: {}",
            projection.schema
        ));
    }
    if projection.operation_count != projection.operations.len() {
        return Err("std.parse availability operation count不一致".into());
    }
    let mut operations = std::collections::BTreeSet::new();
    for operation in &projection.operations {
        if !operations.insert(operation.operation.as_str()) {
            return Err(format!(
                "std.parse availability operation重複: {}",
                operation.operation
            ));
        }
        if operation.fixture_ids.is_empty() || operation.engines.len() != 4 {
            return Err(format!(
                "std.parse availability evidence不足: {}",
                operation.operation
            ));
        }
        for engine in &operation.engines {
            if engine.fallback_allowed {
                return Err(format!(
                    "std.parse availability fallback許可: {}",
                    operation.operation
                ));
            }
        }
    }
    for engine in &projection.engines {
        if engine.status == StdParseAvailabilityStatus::Supported
            && engine.covered_operations != projection.operation_count
        {
            return Err(format!(
                "supported engineのpublic E2E欠落: {}",
                engine.engine
            ));
        }
        if engine.reason_code.is_empty()
            || engine.owner.is_empty()
            || engine.tracking_item.is_empty()
            || engine.reopen_condition.is_empty()
        {
            return Err(format!("engine availability分類不備: {}", engine.engine));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projects_availability_for_all_engines_from_generated_matrix() {
        let projection = projection().expect("availability projection");
        validate_projection(&projection).expect("availability projection valid");
        assert_eq!(projection.operation_count, 209);
        assert_eq!(projection.engines.len(), 4);
        assert_eq!(projection.engines[0].covered_operations, 209);
        assert_eq!(projection.engines[1].covered_operations, 209);
        assert_eq!(projection.engines[2].covered_operations, 209);
        assert_eq!(
            projection.engines[2].status,
            StdParseAvailabilityStatus::Supported
        );
        assert_eq!(projection.engines[3].covered_operations, 4);
        assert_eq!(
            projection.engines[3].status,
            StdParseAvailabilityStatus::Unsupported
        );
    }

    #[test]
    fn operation_lookup_matches_the_matrix_projection() {
        let entry = operation("std.parse.run")
            .expect("availability projection")
            .expect("run availability");
        assert_eq!(entry.engines.len(), 4);
        assert!(entry.fixture_ids.iter().any(|fixture| !fixture.is_empty()));
        assert!(operation("std.parse.unknown")
            .expect("availability projection")
            .is_none());
    }

    #[test]
    fn generated_spec_and_guide_sections_match_the_projection() {
        let projection = projection().expect("availability projection");
        let expected = render_markdown_summary(&projection);
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for relative in [
            "libraries/std/parse/reference.md",
            "docs/guides/compiler/std-parse-practical-guide.md",
        ] {
            let document = std::fs::read_to_string(root.join(relative)).expect("availability doc");
            let actual = document
                .split_once("<!-- BEGIN GENERATED STD.PARSE AVAILABILITY -->\n")
                .and_then(|(_, tail)| {
                    tail.split_once("\n<!-- END GENERATED STD.PARSE AVAILABILITY -->")
                        .map(|(block, _)| block)
                })
                .expect("generated availability block");
            assert_eq!(actual, expected, "availability docs drift: {relative}");
        }
    }

    #[test]
    fn rejects_missing_evidence_and_allowed_fallback() {
        let mut missing = projection().expect("availability projection");
        missing.engines[0].covered_operations -= 1;
        assert!(validate_projection(&missing)
            .expect_err("supported missing evidence")
            .contains("public E2E欠落"));

        let mut fallback = projection().expect("availability projection");
        fallback.operations[0].engines[0].fallback_allowed = true;
        assert!(validate_projection(&fallback)
            .expect_err("fallback must fail")
            .contains("fallback許可"));
    }
}
