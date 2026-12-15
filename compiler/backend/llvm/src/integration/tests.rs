//! Tests each part of MIR integration.
use super::effect_preflight::validate_effect_handler_envelopes;
use super::function_preflight::validate_function_envelopes;
use super::metadata_preflight::validate_metadata_envelopes;
use super::native_preflight::validate_extern_native_envelopes;
use super::pattern_preflight::validate_pattern_match_envelopes;
use super::wire_preflight::{validate_pilot_subset_variants, validate_residual_wire_payloads};
use super::{
    generate_snapshot_from_mir_json, load_mir_functions_from_json, parse_reml_type,
    parse_reml_type_with_diagnostics, BackendDiffSnapshot, BackendFunctionRecord,
    LoweringDiagnostic, MirExprKindJson, MirModuleSpec, MirSnapshotError,
};
use crate::codegen::{MirExprKind, MirSourceSpan};
use crate::target_machine::{
    CodeModel, DataLayoutSpec, OptimizationLevel, RelocModel, TargetMachineBuilder, Triple,
    WindowsToolchainConfig,
};
use crate::type_mapping::RemlType;
use reml_mir::{
    mir_function_allocation_body_sha256, MirPilotSubsetError, MIR_DEBUG_SCHEMA_VERSION,
};
use serde_json::Value;
use std::{env, fs, io};

/// Builds a `TargetMachine` for tests.
fn test_target_machine() -> crate::target_machine::TargetMachine {
    TargetMachineBuilder::new()
        .with_triple(Triple::LinuxGNU)
        .with_relocation_model(RelocModel::Static)
        .with_code_model(CodeModel::Small)
        .with_optimization_level(OptimizationLevel::O1)
        .with_data_layout(DataLayoutSpec::new("e-m:e-p:64:64-f64:64:64-a:0:64"))
        .build()
}

#[test]
fn mlir_accepts_f64_result_and_checks_conversion() {
    let input =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mir/mlir_float.json");
    for triple in [Triple::AppleDarwinArm64, Triple::LinuxGNU] {
        let target = TargetMachineBuilder::new().with_triple(triple).build();
        let mlir = super::mlir::emit_module(&input, &target).unwrap();
        assert!(mlir.contains("func.return %") && mlir.contains(" -> f64"));
        assert!(mlir.contains("arith.constant 0x4045400000000000 : f64"));
        assert!(mlir.contains("llvm.call @reml_cast_float_to_int_propagating"));
    }
}

/// Checks the diagnostic message for a fixed-length array.
fn assert_fixed_array_diagnostic(diagnostics: &[String], reason: &str) {
    let reason_token = format!("reason={reason}");
    assert!(
        diagnostics.iter().any(|entry| {
            entry.contains("Backend.backend.todo.fixed_array_type")
                || entry.contains("internal.backend.todo.fixed_array_type")
                    && entry.contains(&reason_token)
        }),
        "diagnostic に {reason_token} を含むこと (got: {diagnostics:?})"
    );
}

/// Asserts that strings occur in the expected order.
fn assert_ordered_occurrences(llvm_ir: &str, labels: &[&str], note: &str) {
    let mut last = None;
    for label in labels {
        let pos = llvm_ir
            .find(label)
            .unwrap_or_else(|| panic!("{note}: {label} が見つかりません"));
        if let Some(prev) = last {
            assert!(prev < pos, "{note}: {label} が想定より前に出現しています");
        }
        last = Some(pos);
    }
}

#[test]
fn native_scalar_read_branches_to_cleanup_without_generation_calls() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/checked_scalar_read.json");
    let snapshot = generate_snapshot_from_mir_json(
        &path,
        test_target_machine(),
        vec![],
        vec![],
        "checked_scalar_read",
    )
    .expect("配列と借用スライスの読み取りを変換できる");
    for name in ["array_read", "slice_read"] {
        let ir = &snapshot
            .functions
            .iter()
            .find(|f| f.name == name)
            .unwrap()
            .llvm_ir;
        assert!(ir.contains("icmp ult i64"), "{ir}");
        assert!(ir.contains("br i1 %fixed_index_in_bounds"), "{ir}");
        assert!(ir.contains("call void @reml_panic_raise("), "{ir}");
        assert!(!ir.contains("@reml_panic_generation"), "{ir}");
        assert_ordered_occurrences(
            ir,
            &[".index_valid:", "getelementptr inbounds", "load i64"],
            name,
        );
    }
}

#[test]
fn mlir_preserves_linux_x64_target_and_layout() {
    let target = TargetMachineBuilder::new()
        .with_triple(Triple::LinuxGNU)
        .build();
    let input = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mlir_checked_integer.json");
    let mlir = super::mlir::emit_module(&input, &target).expect("Linux 向け MLIR を生成できる");
    let header = mlir.lines().next().unwrap();
    assert!(header.contains(r#"llvm.target_triple = "x86_64-unknown-linux-gnu""#));
    assert!(header.contains(&format!(
        r#"llvm.data_layout = "{}""#,
        target.data_layout.description
    )));
}

#[test]
fn mlir_lowers_checked_integer_arithmetic_to_llvm_dialect() {
    let target = TargetMachineBuilder::new()
        .with_triple(Triple::AppleDarwinArm64)
        .build();
    let input = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mlir_checked_integer.json");
    let mlir = super::mlir::emit_module(&input, &target).expect("整数演算の MLIR を生成できる");
    for expected in [
        "llvm.intr.sadd.with.overflow",
        "llvm.intr.uadd.with.overflow",
        "llvm.intr.ssub.with.overflow",
        "llvm.intr.usub.with.overflow",
        "llvm.intr.smul.with.overflow",
        "llvm.intr.umul.with.overflow",
        "llvm.sdiv",
        "llvm.udiv",
        "arith.andi",
        "arith.ori",
        "llvm.select",
        "arith.select",
        "!llvm.struct<(i8, i1)>",
        "llvm.func @reml_panic_finish()",
        "llvm.call @reml_panic_raise(",
    ] {
        assert!(
            mlir.contains(expected),
            "MLIR に {expected} が必要です\n{mlir}"
        );
    }
    assert_eq!(mlir.matches("llvm.srem").count(), 2, "{mlir}");
    assert_eq!(mlir.matches("llvm.urem").count(), 2, "{mlir}");
    assert!(!mlir.contains("reml_fixed_int_propagating"), "{mlir}");
    assert!(!mlir.contains("reml_panic_generation"), "{mlir}");
}

mod diagnostics;
mod preflight;
mod reader;
mod snapshot;
mod types;

mod errors;
