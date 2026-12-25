use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{
    NativeTargetContext, RuntimeCapability, SourceModuleInput, StageContext, StageId,
    StageRequirement, TypecheckConfig, TypecheckDriver, TypecheckReport,
};
use serde_json::Value;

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

fn typecheck_with_config(source: &str, config: TypecheckConfig) -> TypecheckReport {
    let module = parse_module(source);
    TypecheckDriver::infer_module(Some(&module), &config)
}

fn typecheck_source(source: &str) -> TypecheckReport {
    typecheck_with_config(source, TypecheckConfig::default())
}

#[test]
fn source_modules_resolve_alias_and_static_import_independent_of_input_order() {
    let helper = parse_module("module helper\npub fn answer() -> int { 42 }");
    for main_source in [
        "module main\nuse package.helper as helper\nfn main() -> int { helper.answer() - 42 }",
        "module main\nuse package.helper.answer\nfn main() -> int { answer() - 42 }",
    ] {
        let main = parse_module(main_source);
        let modules = [
            SourceModuleInput {
                module_path: "main",
                module: &main,
                source: Some(main_source),
            },
            SourceModuleInput {
                module_path: "helper",
                module: &helper,
                source: None,
            },
        ];
        let report =
            TypecheckDriver::infer_source_modules(&modules, 0, &TypecheckConfig::default())
                .expect("source module set must be valid");
        assert!(report.is_success(), "{:?}", report.violations);
        assert!(report
            .mir
            .functions
            .iter()
            .any(|function| function.name == "main"));
        assert!(report
            .mir
            .functions
            .iter()
            .any(|function| function.name == "root.helper.answer"));
    }
}

#[test]
fn unresolved_source_module_member_is_rejected_before_codegen() {
    for source in [
        r#"
module Reliability.UppercaseMissingAlias
use package.missing as Missing
fn main() -> int { Missing.answer() }
"#,
        r#"
module main
use package.helper as helper
fn main() -> int { helper.answer() }
"#,
    ] {
        let report = typecheck_source(source);
        assert!(
            report
                .violations
                .iter()
                .any(|entry| entry.code == "language.module.item_unresolved"),
            "source module member must fail closed: {:?}",
            report
                .violations
                .iter()
                .map(|entry| (&entry.code, &entry.message))
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn condition_violation_is_reported_as_json() {
    let report = typecheck_source("fn condition_violation() = if 42 then 1 else 0");
    let violation = report
        .violations
        .iter()
        .find(|entry| entry.code == "E7006")
        .expect("Bool 条件で E7006 が出るはず");
    assert!(
        violation.message.contains("Bool"),
        "メッセージに Bool が含まれる"
    );

    let serialized = serde_json::to_value(&report).expect("シリアライズ可能");
    let violations_array = serialized
        .get("violations")
        .and_then(Value::as_array)
        .expect("violations は配列");
    assert!(
        violations_array.iter().any(|item| {
            item.get("code")
                .and_then(Value::as_str)
                .map(|code| code == "E7006")
                .unwrap_or(false)
        }),
        "JSON にもコードが含まれる"
    );
}

#[test]
fn effect_stage_mismatch_is_serialized() {
    let config = TypecheckConfig::builder()
        .experimental_effects(true)
        .build();
    let report = typecheck_with_config(r#"fn log() = perform Console.log("hello")"#, config);
    assert!(
        report
            .violations
            .iter()
            .any(|entry| entry.code == "effects.contract.stage_mismatch"),
        "効果呼び出しでステージ不一致が記録される"
    );

    let serialized = serde_json::to_value(&report).expect("シリアライズ可能");
    let violations_array = serialized
        .get("violations")
        .and_then(Value::as_array)
        .expect("violations は配列");
    assert!(
        violations_array.iter().any(|item| {
            item.get("code")
                .and_then(Value::as_str)
                .map(|code| code == "effects.contract.stage_mismatch")
                .unwrap_or(false)
        }),
        "JSON にステージ診断が含まれる"
    );
}

#[test]
fn intrinsic_missing_effect_is_reported() {
    let report = typecheck_source(r#"@intrinsic("llvm.ctpop.i64") fn pop(x: int) = x"#);
    assert!(
        report
            .violations
            .iter()
            .any(|entry| entry.code == "native.intrinsic.missing_effect"),
        "native.intrinsic.missing_effect が報告される"
    );
}

#[test]
fn intrinsic_invalid_type_is_reported() {
    let report =
        typecheck_source(r#"@intrinsic("llvm.ctpop.i64") fn pop(x: string) !{native} = x"#);
    assert!(
        report
            .violations
            .iter()
            .any(|entry| entry.code == "native.intrinsic.invalid_type"),
        "native.intrinsic.invalid_type が報告される"
    );
}

#[test]
fn inline_asm_missing_effect_is_reported() {
    let report = typecheck_source(r#"fn read() = unsafe { inline_asm("rdtsc") }"#);
    assert!(
        report
            .violations
            .iter()
            .any(|entry| entry.code == "native.inline_asm.missing_effect"),
        "native.inline_asm.missing_effect が報告される"
    );
}

#[test]
fn inline_asm_missing_cfg_is_reported() {
    let report = typecheck_source(r#"fn read() !{native} = unsafe { inline_asm("rdtsc") }"#);
    assert!(
        report
            .violations
            .iter()
            .any(|entry| entry.code == "native.inline_asm.missing_cfg"),
        "native.inline_asm.missing_cfg が報告される"
    );
}

#[test]
fn inline_asm_missing_unstable_annotation_is_reported() {
    let report = typecheck_source(
        r#"
@cfg(target_arch: "x86_64")
fn read() !{native} = unsafe { inline_asm("rdtsc") }
"#,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|entry| { entry.code == "native.inline_asm.unstable_annotation_missing" }),
        "native.inline_asm.unstable_annotation_missing が報告される"
    );
}

#[test]
fn inline_asm_wrong_unstable_kind_is_not_a_matching_gate() {
    let report = typecheck_source(
        r#"
@cfg(target_arch: "x86_64")
@unstable("llvm_ir")
fn read() !{native} = unsafe { inline_asm("rdtsc") }
"#,
    );
    assert!(report
        .violations
        .iter()
        .any(|entry| entry.code == "native.inline_asm.unstable_annotation_missing"));
}

#[test]
fn native_unstable_typo_and_duplicate_are_rejected() {
    let typo = ParserDriver::parse(
        r#"
@cfg(target_arch: "x86_64")
@unstable("inline_asn")
fn read() !{native} = unsafe { inline_asm("rdtsc") }
"#,
    );
    assert!(typo.diagnostics.iter().any(|diagnostic| {
        diagnostic.code.as_deref() == Some("language.attribute.invalid_arguments")
            && diagnostic
                .codes
                .iter()
                .any(|code| code == "language.attribute.argument.type_mismatch")
    }));

    let duplicate = typecheck_source(
        r#"
@cfg(target_arch: "x86_64")
@unstable("inline_asm")
@unstable("inline_asm")
fn read() !{native} = unsafe { inline_asm("rdtsc") }
"#,
    );
    assert!(
        duplicate
            .violations
            .iter()
            .any(|entry| entry.code == "native.unstable.annotation_invalid"),
        "duplicate annotation must be rejected: {:?}",
        duplicate
            .violations
            .iter()
            .map(|entry| entry.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn inline_asm_unrelated_cfg_is_not_a_target_gate() {
    let report = typecheck_source(
        r#"
@cfg(feature: "native")
@unstable("inline_asm")
fn read() !{native} = unsafe { inline_asm("rdtsc") }
"#,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|entry| entry.code == "native.target_cfg.invalid"),
        "native.target_cfg.invalid が報告される"
    );
}

#[test]
fn inline_asm_matching_native_gates_are_accepted() {
    let report = typecheck_source(
        r#"
@cfg(target_arch: "x86_64")
@unstable("inline_asm")
fn read() !{native} = unsafe { inline_asm("rdtsc") }
"#,
    );
    assert!(
        report.violations.iter().all(|entry| {
            entry.code != "native.inline_asm.missing_cfg"
                && entry.code != "native.inline_asm.unstable_annotation_missing"
                && entry.code != "native.target_cfg.invalid"
        }),
        "matching gate に native escape hatch 診断が出ない: {:?}",
        report
            .violations
            .iter()
            .map(|entry| (entry.code, entry.capability.as_deref()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn inline_asm_target_cfg_mismatch_is_rejected() {
    let config = TypecheckConfig::builder()
        .native_target(NativeTargetContext {
            triple: Some("aarch64-apple-darwin".to_string()),
            os: "macos".to_string(),
            family: "unix".to_string(),
            arch: "aarch64".to_string(),
        })
        .build();
    let report = typecheck_with_config(
        r#"
@cfg(target_arch: "x86_64")
@unstable("inline_asm")
fn read() !{native} = unsafe { inline_asm("rdtsc") }
"#,
        config,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|entry| entry.code == "native.target_cfg.unsupported"),
        "native.target_cfg.unsupported が報告される"
    );
}

#[test]
fn inline_asm_invalid_type_is_reported() {
    let report = typecheck_source(
        r#"
@cfg(target_arch: "x86_64")
fn read(s: Str) !{native} = unsafe { inline_asm("nop", inputs("r": s)) }
"#,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|entry| entry.code == "native.inline_asm.invalid_type"),
        "native.inline_asm.invalid_type が報告される"
    );
}

#[test]
fn inline_asm_output_requires_a_mutable_place() {
    let literal = typecheck_source(
        r#"
@cfg(target_arch: "x86_64")
@unstable("inline_asm")
fn bad() !{native} = unsafe { inline_asm("", outputs("=r": 1)) }
"#,
    );
    assert!(literal
        .violations
        .iter()
        .any(|entry| entry.code == "native.inline_asm.output_invalid"));

    let immutable = typecheck_source(
        r#"
@cfg(target_arch: "x86_64")
@unstable("inline_asm")
fn bad() !{native} {
  let output: Int64 = 0
  unsafe { inline_asm("", outputs("=r": output)) }
}
"#,
    );
    assert!(immutable
        .violations
        .iter()
        .any(|entry| entry.code == "language.binding.immutable_assignment"));
}

#[test]
fn llvm_ir_missing_effect_is_reported() {
    let report = typecheck_source(
        r#"fn add(a: int, b: int) = unsafe { llvm_ir!(int) { "%0 = add i32 $0, $1", inputs(a, b) } }"#,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|entry| entry.code == "native.llvm_ir.missing_effect"),
        "native.llvm_ir.missing_effect が報告される"
    );
}

#[test]
fn llvm_ir_missing_cfg_is_reported() {
    let report = typecheck_source(
        r#"fn add(a: int, b: int) !{native} = unsafe { llvm_ir!(int) { "%0 = add i32 $0, $1", inputs(a, b) } }"#,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|entry| entry.code == "native.llvm_ir.missing_cfg"),
        "native.llvm_ir.missing_cfg が報告される"
    );
}

#[test]
fn llvm_ir_missing_unstable_annotation_is_reported() {
    let report = typecheck_source(
        r#"
@cfg(target_os: "linux")
fn add(a: Int, b: Int) !{native} = unsafe {
  llvm_ir!(Int) { "%0 = add i64 $0, $1", inputs(a, b) }
}
"#,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|entry| entry.code == "native.llvm_ir.unstable_annotation_missing"),
        "native.llvm_ir.unstable_annotation_missing が報告される"
    );
}

#[test]
fn llvm_ir_matching_native_gates_are_accepted() {
    let report = typecheck_source(
        r#"
@cfg(target_family: "unix")
@unstable("llvm_ir")
fn add(a: int, b: int) !{native} = unsafe {
  llvm_ir!(int) { "%0 = add i64 $0, $1", inputs(a, b) }
}
"#,
    );
    assert!(
        report.violations.iter().all(|entry| {
            entry.code != "native.llvm_ir.missing_cfg"
                && entry.code != "native.llvm_ir.unstable_annotation_missing"
                && entry.code != "native.target_cfg.invalid"
        }),
        "matching gate に native escape hatch 診断が出ない: {:?}",
        report
            .violations
            .iter()
            .map(|entry| entry.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn llvm_ir_target_cfg_match_is_accepted() {
    let config = TypecheckConfig::builder()
        .native_target(NativeTargetContext {
            triple: Some("x86_64-unknown-linux-gnu".to_string()),
            os: "linux".to_string(),
            family: "unix".to_string(),
            arch: "x86_64".to_string(),
        })
        .build();
    let report = typecheck_with_config(
        r#"
@cfg(target_os: "linux")
@cfg(target_family: "unix")
@unstable("llvm_ir")
fn add(a: Int, b: Int) !{native} = unsafe {
  llvm_ir!(Int) { "%0 = add i64 $0, $1", inputs(a, b) }
}
"#,
        config,
    );
    assert!(
        report
            .violations
            .iter()
            .all(|entry| entry.code != "native.target_cfg.unsupported"),
        "一致する target cfg は受理される"
    );
}

#[test]
fn native_construct_without_capability_is_denied() {
    let config = TypecheckConfig::builder()
        .effect_context(StageContext {
            runtime: StageRequirement::AtLeast(StageId::experimental()),
            capability: StageRequirement::AtLeast(StageId::experimental()),
            stage_trace: Vec::new(),
        })
        .build();
    let report = typecheck_with_config(
        r#"
@cfg(target_arch: "x86_64")
@unstable("inline_asm")
fn read() !{native} = unsafe { inline_asm("nop") }
"#,
        config,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|entry| entry.code == "native.capability.denied"),
        "native構文からCapability不足が検出される: {:?}",
        report
            .violations
            .iter()
            .map(|entry| (entry.code, entry.capability.as_deref()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn native_construct_with_insufficient_capability_stage_is_denied() {
    let config = TypecheckConfig::builder()
        .effect_context(StageContext {
            runtime: StageRequirement::AtLeast(StageId::experimental()),
            capability: StageRequirement::AtLeast(StageId::experimental()),
            stage_trace: Vec::new(),
        })
        .runtime_capabilities(vec![RuntimeCapability::new(
            "native.inline_asm",
            StageId::stable(),
        )])
        .build();
    let report = typecheck_with_config(
        r#"
@cfg(target_arch: "x86_64")
@unstable("inline_asm")
fn read() !{native} = unsafe { inline_asm("nop") }
"#,
        config,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|entry| entry.code == "effects.contract.stage_mismatch"),
        "native Capabilityが指定されている場合はStage不足を報告する"
    );
}

#[test]
fn native_construct_with_capability_is_accepted() {
    let config = TypecheckConfig::builder()
        .effect_context(StageContext {
            runtime: StageRequirement::AtLeast(StageId::experimental()),
            capability: StageRequirement::AtLeast(StageId::experimental()),
            stage_trace: Vec::new(),
        })
        .runtime_capabilities(vec![RuntimeCapability::new(
            "native.llvm_ir",
            StageId::experimental(),
        )])
        .build();
    let report = typecheck_with_config(
        r#"
@cfg(target_family: "unix")
@unstable("llvm_ir")
fn add(a: int, b: int) !{native} = unsafe {
  llvm_ir!(int) { "%0 = add i64 $0, $1", inputs(a, b) }
}
"#,
        config,
    );
    assert!(
        report
            .violations
            .iter()
            .all(|entry| entry.code != "native.capability.denied"),
        "grant済みnative Capabilityは受理される"
    );
}

#[test]
fn llvm_ir_invalid_type_is_reported() {
    let report = typecheck_source(
        r#"
@cfg(target_arch: "x86_64")
fn add(s: Str) !{native} = unsafe { llvm_ir!(Str) { "%0 = add i32 $0, $1", inputs(s) } }
"#,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|entry| entry.code == "native.llvm_ir.invalid_type"),
        "native.llvm_ir.invalid_type が報告される"
    );
}

#[test]
fn resume_in_return_handler_is_reported() {
    let config = TypecheckConfig::builder()
        .experimental_effects(true)
        .build();
    let report = typecheck_with_config(
        r#"
effect State : state {
  operation get : Unit -> int
}

fn bad(x: int) -> int =
  handle x with handler State {
    operation get(resume) {
      resume(1)
    }
    return value {
      resume(value)
    }
  }
"#,
        config,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|entry| entry.code == "effects.handler.resume_in_return"),
        "effects.handler.resume_in_return が報告される"
    );
}

#[test]
fn extern_c_resolves_default_and_explicit_symbols_in_both_forms() {
    let report = typecheck_source(
        r#"
extern "C" fn read_single(x: i32) -> i32;

extern "C" {
  fn read_block(x: i32) -> i32;
  @link_name("some_c_name")
  fn read_renamed(x: i32) -> i32;
}
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    let bindings: Vec<_> = report
        .mir
        .externs
        .iter()
        .map(|binding| (binding.name.as_str(), binding.symbol.as_str()))
        .collect();
    assert_eq!(
        bindings,
        [
            ("read_single", "read_single"),
            ("read_block", "read_block"),
            ("read_renamed", "some_c_name"),
        ]
    );
}

#[test]
fn extern_c_import_alias_keeps_the_declared_c_symbol() {
    let library = parse_module("module Foreign\nextern \"C\" { pub fn abs(value: i32) -> i32; }");
    let consumer = parse_module(
        "module Main\nuse package.Foreign.abs as absolute\n\
         fn checked() -> i32 !{ffi, unsafe} { unsafe { absolute(-42) } }",
    );
    let modules = [
        SourceModuleInput {
            module_path: "Main",
            module: &consumer,
            source: None,
        },
        SourceModuleInput {
            module_path: "Foreign",
            module: &library,
            source: None,
        },
    ];
    let report = TypecheckDriver::infer_source_modules(&modules, 0, &TypecheckConfig::default())
        .expect("外部宣言を含むモジュールの解決");
    assert!(report.is_success(), "{:?}", report.violations);
    assert_eq!(report.mir.externs[0].name, "Foreign.abs");
    assert_eq!(report.mir.externs[0].symbol, "abs");
    assert!(report
        .mir
        .functions
        .iter()
        .flat_map(|function| &function.exprs)
        .any(|expr| {
            matches!(
                &expr.kind,
                reml_frontend::semantics::mir::MirExprKind::Call {
                    extern_binding: Some(binding), ..
                } if binding == "Foreign.abs"
            )
        }));
}

#[test]
fn extern_requires_explicit_symbol_outside_default_c_names() {
    let report = typecheck_source(
        r#"
extern "system" fn system_name(x: i32) -> i32;
extern "C" fn 連携(x: i32) -> i32;

extern "C" {
  @link_name("read_value")
  fn 値(x: i32) -> i32;
}
"#,
    );
    let rejected: Vec<_> = report
        .violations
        .iter()
        .filter(|entry| entry.code == "ffi.contract.symbol_missing")
        .filter_map(|entry| entry.function.as_deref())
        .collect();
    assert_eq!(rejected, ["system_name", "連携"]);
    assert!(report
        .mir
        .externs
        .iter()
        .any(|binding| binding.name == "値" && binding.symbol == "read_value"));
}

#[test]
fn extern_invalid_explicit_link_name_does_not_default() {
    for invalid in [r#"@link_name("")"#, r#"@link_name(" ")"#, "@link_name(1)"] {
        let source = format!("extern \"C\" {{ {invalid} fn read_value() -> i32; }}");
        let parsed = ParserDriver::parse(&source);
        if parsed.diagnostics.is_empty() {
            let report =
                TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
            assert!(report
                .violations
                .iter()
                .any(|entry| entry.code == "ffi.contract.symbol_missing"));
        } else {
            assert!(parsed.diagnostics.iter().any(|diagnostic| {
                diagnostic.code.as_deref() == Some("language.attribute.invalid_arguments")
            }));
        }
    }
}

#[test]
fn extern_c_fixed_width_aliases_use_the_standard_type_identity() {
    use reml_mir::c_scalar::CScalarType;

    let report = typecheck_source(
        r#"
use std.interop.c.types.{uint32_t, c_float}
use std.interop.c.types as CTypes

type alias UInt32 = u8
type alias Float32 = u8

fn unwrap_id(id: uint32_t) -> u32 = id
fn unwrap_float(value: c_float) -> f32 = value
fn unwrap_double(value: CTypes.c_double) -> f64 = value

extern "C" {
  fn read_id(id: uint32_t) -> uint32_t;
  fn scale_float(value: c_float) -> c_float;
  fn scale_double(value: CTypes.c_double) -> CTypes.c_double;
}
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    for (name, expected) in [
        ("read_id", "u32"),
        ("scale_float", "f32"),
        ("scale_double", "f64"),
    ] {
        let function = report
            .mir
            .externs
            .iter()
            .find(|function| function.name == name)
            .unwrap();
        let expected = CScalarType::from_type_token(expected).unwrap();
        assert_eq!(
            CScalarType::from_type_token(&function.params[0].ty),
            Some(expected)
        );
        assert_eq!(
            CScalarType::from_type_token(&function.return_type),
            Some(expected)
        );
    }

    let unimported = typecheck_source("fn id(value: uint32_t) -> uint32_t = value");
    assert!(unimported
        .violations
        .iter()
        .any(|entry| entry.code == "type.unresolved_ident"));
}

#[test]
fn ffi_contract_unsupported_abi_is_reported() {
    let report = typecheck_source(
        r#"
extern "Rust" {
  @link_name("puts")
  fn puts(x: int) -> int;
}
"#,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|entry| entry.code == "ffi.contract.unsupported_abi"),
        "ffi.contract.unsupported_abi が報告される"
    );
}

#[test]
fn extern_c_requires_a_physical_layout_for_reml_sequences() {
    let report = typecheck_source(
        r#"
type Packet = [u8; 4]

extern "C" {
  @link_name("fixture_fixed")
  fn fixed(values: [u8; 4]) -> i32;
  @link_name("fixture_slice")
  fn borrowed(values: &[u8]) -> i32;
  @link_name("fixture_mutable_slice")
  fn writable(values: &write [u8]) -> i32;
  @link_name("fixture_fixed_result")
  fn fixed_result() -> Packet;
  @link_name("fixture_raw")
  @ownership(parameter: "p", mode: "borrowed", lifetime: "call")
  fn raw(p: Ptr<u8>, len: u64) -> i32;
}
"#,
    );
    assert_eq!(report.violations.len(), 4, "{:?}", report.violations);
    assert!(
        report
            .violations
            .iter()
            .all(|violation| { violation.code == "ffi.contract.sequence_layout_required" }),
        "{:?}",
        report.violations
    );
}

#[test]
fn unsafe_in_pure_context_is_reported() {
    let report = typecheck_source(
        r#"
@pure
fn pure_unsafe() = unsafe { 1 }
"#,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|entry| entry.code == "effects.unsafe.pure_violation"),
        "effects.unsafe.pure_violation が報告される"
    );
}

#[test]
fn an_unannotated_unsafe_block_infers_its_effect() {
    let report = typecheck_source("fn read_ptr() = unsafe { 1 }");
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    let function = &report.mir.functions[0];
    assert!(!function.is_unsafe);
    assert_eq!(function.call_effects.as_ref().unwrap().effects, ["unsafe"]);
}

#[test]
fn unsafe_fn_with_an_explicit_boundary_is_accepted() {
    let report = typecheck_source(
        r#"
unsafe fn read_ptr() = unsafe { 1 }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn perform_without_experimental_effects_reports_feature_gate() {
    let report = typecheck_source(r#"fn emit() = perform Audit("event")"#);
    assert!(
        report
            .violations
            .iter()
            .any(|entry| entry.code == "effects.syntax.experimental_feature_required"),
        "experimental_effects 未有効時は feature gate 診断が報告される"
    );
}

#[test]
fn effect_annotation_is_accepted_without_experimental_effects() {
    let report = typecheck_source(r#"fn emit() -> int !{audit} = 1"#);
    assert!(
        !report
            .violations
            .iter()
            .any(|entry| entry.code == "effects.syntax.experimental_feature_required"),
        "`!{{effects}}` だけでは feature gate 診断は不要"
    );
}

#[test]
fn effect_declaration_without_experimental_effects_reports_feature_gate() {
    let report = typecheck_source(
        r#"
effect State : state {
  operation get : Unit -> int
}
"#,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|entry| entry.code == "effects.syntax.experimental_feature_required"),
        "`effect` 宣言は experimental_effects 未有効時に拒否される"
    );
}

#[test]
fn effect_declaration_metadata_is_preserved_into_typed_and_mir() {
    let config = TypecheckConfig::builder()
        .experimental_effects(true)
        .build();
    let report = typecheck_with_config(
        r#"
@effect_stage("experimental")
@effect_realm("local")
effect State : state {
  operation get : Unit -> int
}
"#,
        config,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    let typed = &report.typed_module.effect_declarations;
    assert!(typed.iter().any(|effect| effect.realm == "local"));
    let mir = &report.mir.effect_declarations;
    assert!(mir.iter().any(|effect| effect.stage == "experimental"));
}

#[test]
fn effect_declaration_rejects_invalid_stage() {
    let parsed = ParserDriver::parse(
        r#"
@effect_stage("preview")
@effect_realm("local")
effect State : state {
  operation get : Unit -> int
}
"#,
    );
    let diagnostic = parsed
        .diagnostics
        .iter()
        .find(|diagnostic| {
            diagnostic.code.as_deref() == Some("language.attribute.invalid_arguments")
        })
        .expect("attribute schema diagnostic");
    assert!(diagnostic
        .codes
        .iter()
        .any(|code| code == "language.attribute.argument.type_mismatch"));
    assert_eq!(
        diagnostic.extensions["attribute"]["expected"],
        "string_enum(experimental|beta|stable)"
    );
}

#[test]
fn explicit_runtime_effect_requires_declared_capability() {
    let config = TypecheckConfig::builder()
        .effect_context(StageContext {
            runtime: StageRequirement::AtLeast(StageId::beta()),
            capability: StageRequirement::AtLeast(StageId::beta()),
            stage_trace: Vec::new(),
        })
        .experimental_effects(true)
        .build();
    let report = typecheck_with_config(
        r#"
@effect_stage("beta")
@effect_realm("runtime.console")
effect Console : io {
  operation log : string -> Unit
}

fn emit() -> Unit {
  perform Console.log("V05")
}
"#,
        config,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|entry| entry.code == "effects.contract.residual_leak"),
        "{:?}",
        report.violations
    );
}

#[test]
fn audit_perform_with_audit_effect_is_accepted() {
    let config = TypecheckConfig::builder()
        .effect_context(StageContext {
            runtime: StageRequirement::AtLeast(StageId::beta()),
            capability: StageRequirement::AtLeast(StageId::beta()),
            stage_trace: Vec::new(),
        })
        .experimental_effects(true)
        .runtime_capabilities(vec![RuntimeCapability::new("audit", StageId::beta())])
        .build();
    let report = typecheck_with_config(r#"fn emit() !{audit} = perform Audit("event")"#, config);
    assert!(
        !report
            .violations
            .iter()
            .any(|entry| entry.code == "effects.audit.missing_effect"),
        "effect {{audit}} 付きでは effects.audit.missing_effect が出ない"
    );
}

#[test]
fn audit_effect_without_runtime_capability_reports_residual_leak() {
    let config = TypecheckConfig::builder()
        .effect_context(StageContext {
            runtime: StageRequirement::AtLeast(StageId::beta()),
            capability: StageRequirement::AtLeast(StageId::beta()),
            stage_trace: Vec::new(),
        })
        .experimental_effects(true)
        .build();
    let report = typecheck_with_config(r#"fn emit() = perform Audit("event")"#, config);
    let violation_codes = report
        .violations
        .iter()
        .map(|entry| entry.code)
        .collect::<Vec<_>>();
    assert!(
        report
            .violations
            .iter()
            .any(|entry| entry.code == "effects.contract.residual_leak"),
        "audit capability 未提供時は effects.contract.residual_leak が報告される: {:?}",
        violation_codes
    );
}

#[test]
fn audit_effect_with_runtime_capability_is_accepted() {
    let config = TypecheckConfig::builder()
        .effect_context(StageContext {
            runtime: StageRequirement::AtLeast(StageId::beta()),
            capability: StageRequirement::AtLeast(StageId::beta()),
            stage_trace: Vec::new(),
        })
        .experimental_effects(true)
        .runtime_capabilities(vec![RuntimeCapability::new("audit", StageId::beta())])
        .build();
    let report = typecheck_with_config(r#"fn emit() = perform Audit("event")"#, config);
    assert!(
        !report
            .violations
            .iter()
            .any(|entry| entry.code == "effects.contract.residual_leak"),
        "audit capability 提供時は residual leak が解消される"
    );
}

#[test]
fn std_io_call_without_io_effect_is_reported() {
    let report = typecheck_source(
        r#"
fn read_file(path: Path) = std.io.open(path)
"#,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|entry| entry.code == "effects.io.missing_effect"),
        "std.io 呼び出し時に effects.io.missing_effect が報告される"
    );
}

#[test]
fn std_io_blocking_call_without_io_blocking_effect_is_reported() {
    let report = typecheck_source(
        r#"
fn sync(file: File) !{io} = std.io.sync_all(file)
"#,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|entry| entry.code == "effects.io.blocking.missing_effect"),
        "同期 std.io 呼び出し時に effects.io.blocking.missing_effect が報告される"
    );
}

#[test]
fn std_io_blocking_call_with_io_and_io_blocking_effect_is_accepted() {
    let report = typecheck_source(
        r#"
fn sync(file: File) !{io, io_blocking} = std.io.sync_all(file)
"#,
    );
    assert!(
        !report
            .violations
            .iter()
            .any(|entry| entry.code == "effects.io.missing_effect"),
        "effect {{io, io.blocking}} 付きでは effects.io.missing_effect が出ない"
    );
    assert!(
        !report
            .violations
            .iter()
            .any(|entry| entry.code == "effects.io.blocking.missing_effect"),
        "effect {{io, io.blocking}} 付きでは effects.io.blocking.missing_effect が出ない"
    );
}

#[test]
fn rec_accepts_the_enclosing_function_and_rejects_unknown_names() {
    let accepted = typecheck_with_config(
        "fn count(n: int) -> int = if n == 0 then 0 else (rec count)(n - 1)",
        TypecheckConfig::default(),
    );
    assert!(accepted.violations.is_empty(), "{:?}", accepted.violations);
    let rejected = typecheck_with_config("fn f() -> int = rec missing", TypecheckConfig::default());
    assert!(!rejected.can_publish_mir());
    assert!(
        rejected
            .violations
            .iter()
            .any(|v| v.message.contains("rec")),
        "{:?}",
        rejected.violations
    );
}
