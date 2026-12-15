use reml_mir::{NativeIntegerSignedness, NativeOperandType, NativeWritebackMode};
use reml_frontend::parser::ParserDriver;
use reml_frontend::semantics::mir::{MirExprKind, MirModule};
use reml_frontend::typeck::{
    RuntimeCapability, StageContext, StageId, StageRequirement, TypecheckConfig, TypecheckDriver,
};

fn native_mir(source: &str) -> MirModule {
    let parsed = ParserDriver::parse(source);
    assert!(
        parsed.diagnostics.is_empty(),
        "parser diagnostics: {:?}",
        parsed.diagnostics
    );
    let module = parsed.value.expect("native fixture should parse");
    let config = TypecheckConfig::builder()
        .effect_context(StageContext {
            runtime: StageRequirement::AtLeast(StageId::experimental()),
            capability: StageRequirement::AtLeast(StageId::experimental()),
            stage_trace: Vec::new(),
        })
        .runtime_capabilities(vec![
            RuntimeCapability::new("native.inline_asm", StageId::experimental()),
            RuntimeCapability::new("native.llvm_ir", StageId::experimental()),
        ])
        .build();
    let report = TypecheckDriver::infer_module(Some(&module), &config);
    assert!(
        report.violations.is_empty(),
        "typecheck violations: {:?}",
        report
            .violations
            .iter()
            .map(|entry| entry.code)
            .collect::<Vec<_>>()
    );
    MirModule::from_typed_module(&report.typed_module)
}

#[test]
fn native_escape_hatches_are_lowered_exactly_once() {
    let mir = native_mir(
        r#"
module NativeOnce

@cfg(target_arch: "x86_64")
@unstable("inline_asm")
unsafe fn asm_once() -> Unit !{native, unsafe}
{
  unsafe {
    inline_asm("nop", options("volatile"))
  }
}

@cfg(target_arch: "x86_64")
@unstable("inline_asm")
unsafe fn asm_output_once() -> Int64 !{native, unsafe}
{
  unsafe {
    var output: Int64 = 0
    inline_asm("", outputs("=r": output), options("volatile"))
    output
  }
}

@cfg(target_arch: "x86_64")
@unstable("inline_asm")
unsafe fn asm_branch_once(flag: Bool) -> Unit !{native, unsafe}
{
  unsafe {
    if flag then {
      inline_asm("nop", options("volatile"))
    } else {
      inline_asm("nop", options("volatile"))
    }
  }
}

@cfg(target_arch: "x86_64")
@unstable("llvm_ir")
unsafe fn add_once(a: Int, b: Int) -> Int !{native, unsafe}
{
  unsafe {
    llvm_ir!(Int) {
      "%0 = add i64 $0, $1",
      inputs(a, b)
    }
  }
}
"#,
    );

    let asm = mir
        .functions
        .iter()
        .find(|function| function.name == "asm_once")
        .expect("asm_once MIR");
    let asm_count = asm
        .exprs
        .iter()
        .filter(|expr| matches!(expr.kind, MirExprKind::InlineAsm { .. }))
        .count();
    assert_eq!(
        asm_count, 1,
        "single source inline_asm must have one MIR node"
    );

    let asm_output = mir
        .functions
        .iter()
        .find(|function| function.name == "asm_output_once")
        .expect("asm_output_once MIR");
    let output_contract = asm_output.exprs.iter().find_map(|expr| match &expr.kind {
        MirExprKind::InlineAsm { outputs, .. } => outputs.first(),
        _ => None,
    });
    let output_contract = output_contract.expect("inline asm output contract");
    assert_eq!(output_contract.writeback, NativeWritebackMode::Scalar);
    assert_eq!(
        output_contract.operand_type,
        NativeOperandType::Integer {
            bits: 64,
            signedness: NativeIntegerSignedness::Signed,
        }
    );

    let asm_branch = mir
        .functions
        .iter()
        .find(|function| function.name == "asm_branch_once")
        .expect("asm_branch_once MIR");
    let branch_asm_ids = asm_branch
        .exprs
        .iter()
        .filter_map(|expr| matches!(expr.kind, MirExprKind::InlineAsm { .. }).then_some(expr.id))
        .collect::<Vec<_>>();
    assert_eq!(
        branch_asm_ids.len(),
        2,
        "each branch source expression must have one distinct MIR node"
    );
    assert_ne!(branch_asm_ids[0], branch_asm_ids[1]);

    let llvm = mir
        .functions
        .iter()
        .find(|function| function.name == "add_once")
        .expect("add_once MIR");
    let llvm_count = llvm
        .exprs
        .iter()
        .filter(|expr| matches!(expr.kind, MirExprKind::LlvmIr { .. }))
        .count();
    assert_eq!(
        llvm_count, 1,
        "single source llvm_ir must have one MIR node"
    );
    let typed_contract = llvm.exprs.iter().find_map(|expr| match &expr.kind {
        MirExprKind::LlvmIr {
            result_abi,
            input_types,
            ..
        } => Some((result_abi, input_types)),
        _ => None,
    });
    let (result_abi, input_types) = typed_contract.expect("LLVM IR typed ABI contract");
    let i64_type = NativeOperandType::Integer {
        bits: 64,
        signedness: NativeIntegerSignedness::Signed,
    };
    assert_eq!(result_abi, &i64_type);
    assert_eq!(input_types, &vec![i64_type.clone(), i64_type]);
}
