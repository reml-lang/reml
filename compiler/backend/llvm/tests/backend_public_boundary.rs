use reml_llvm_backend::unstable::native_unstable_enabled;
use reml_llvm_backend::{
    generate_snapshot_from_mir_json, DataLayoutSpec, FfiLowering, TargetMachineBuilder, Triple,
    TypeMappingContext,
};

#[test]
fn runtime_symbol_and_native_feature_contract_are_visible_at_public_boundary() {
    let symbols = vec![
        "reml_checked_numeric_v1".to_string(),
        "reml_diagnostics_handle_v1".to_string(),
    ];
    let lowering = FfiLowering::new(
        TypeMappingContext::new(DataLayoutSpec::system_v()),
        symbols.clone(),
        Triple::LinuxGNU,
        "sysv",
    );

    assert_eq!(lowering.runtime_symbol_list(), symbols);
    assert_eq!(native_unstable_enabled(), cfg!(feature = "native-unstable"));
}

#[test]
fn representative_literal_lowering_matches_checked_in_llvm_golden() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-phase5-literal-golden.json");
    let snapshot = generate_snapshot_from_mir_json(
        fixture,
        TargetMachineBuilder::new().build(),
        vec![],
        vec![],
        "phase5_golden",
    )
    .expect("representative MIR fixture must lower");
    let actual = &snapshot.functions[0].llvm_ir;

    let expected = include_str!("fixtures/llvm/phase5-literal.ll").trim();
    assert_eq!(
        normalize_line_endings(actual),
        normalize_line_endings(expected)
    );
}

fn normalize_line_endings(value: &str) -> String {
    value.replace("\r\n", "\n")
}

#[test]
fn golden_comparison_normalizes_only_line_endings() {
    assert_eq!(normalize_line_endings("a\r\nb\r\n"), "a\nb\n");
    assert_ne!(normalize_line_endings("a \r\n"), "a\n");
}

#[test]
fn existing_ir_paths_preserve_type_identity_and_rendering() {
    use reml_llvm_backend::codegen::{LlvmBlock, LlvmFunction, LlvmInstr, LlvmTerminator};

    fn root_generated(
        value: reml_llvm_backend::codegen::GeneratedFunction,
    ) -> reml_llvm_backend::GeneratedFunction {
        value
    }
    fn root_module(value: reml_llvm_backend::codegen::ModuleIr) -> reml_llvm_backend::ModuleIr {
        value
    }
    let _ = (root_generated, root_module);
    let function = LlvmFunction {
        name: "boundary".into(),
        params: vec!["ptr %out".into()],
        ret: "void".into(),
        attributes: vec!["nounwind".into()],
        blocks: vec![LlvmBlock {
            label: "0 bad-label".into(),
            instrs: vec![LlvmInstr::StoreAligned {
                ty: "i64".into(),
                ptr: "%out".into(),
                value: "7".into(),
                align: 8,
            }],
            terminator: LlvmTerminator::Ret(None),
        }],
    };
    assert_eq!(function.describe(), "define void @boundary(ptr %out) nounwind {\n_0_bad_label:\n  store i64 7, ptr %out, align 8\n  ret void\n}");
}
