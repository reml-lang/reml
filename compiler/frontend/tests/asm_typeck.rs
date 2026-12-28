//! `asm` 式の型検査と、番号付きの命令文への変換を確かめる。

use reml_frontend::parser::ParserDriver;
use reml_frontend::semantics::mir::{MirExprKind, MirModule};
use reml_frontend::typeck::{
    NativeTargetContext, RuntimeCapability, StageId, TypecheckConfig, TypecheckDriver,
    TypecheckReport,
};

fn check(arch: &str, source: &str) -> TypecheckReport {
    let parsed = ParserDriver::parse(source);
    assert!(
        parsed.diagnostics.is_empty(),
        "{source}\n{:?}",
        parsed.diagnostics
    );
    let config = TypecheckConfig::builder()
        .native_target(NativeTargetContext {
            triple: None,
            os: "linux".into(),
            family: "unix".into(),
            arch: arch.into(),
        })
        .runtime_capabilities(vec![RuntimeCapability::new(
            "native.asm",
            StageId::experimental(),
        )])
        .build();
    TypecheckDriver::infer_module(parsed.value.as_ref(), &config)
}

/// 本体の診断のうち、`asm` の書き方に関わるもの。
fn codes(arch: &str, signature: &str, body: &str) -> Vec<&'static str> {
    let source = format!(
        "@cfg(target_arch: \"{arch}\")\n@unstable(\"asm\")\nfn f{signature} !{{native, unsafe}} {{\n  {body}\n}}\n"
    );
    check(arch, &source)
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect()
}

#[test]
fn names_become_numbered_operands() {
    let source = r#"
@cfg(target_arch: "aarch64")
@unstable("asm")
fn f(x: u8, p: f32) -> (i64, u32) !{native, unsafe} {
  var total: i64 = 0
  unsafe asm(n: x in x3, var total, k: const 1 + 2) -> (a: i64, b: u32 in x3)
    scratch(t: simd) options(nomem, alignstack) clobbers(x9) {
    "$a ${a:w} $b $n $total $k $p $t.8b ${t:s} $$ {x}"
  }
}
"#;
    let report = check("aarch64", source);
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    let mir = MirModule::from_typed_module(&report.typed_module);
    let asm = mir
        .functions
        .iter()
        .flat_map(|function| &function.exprs)
        .find_map(|expr| match &expr.kind {
            MirExprKind::Asm {
                template,
                outputs,
                inputs,
                clobbers,
                options,
            } => Some((template, outputs, inputs, clobbers, options)),
            _ => None,
        })
        .expect("命令文が MIR に残る");
    let (template, outputs, inputs, clobbers, options) = asm;
    assert_eq!(
        template,
        "${1} ${1:w} ${2:w} ${4:w} ${0} 3 ${5:s} ${3}.8b ${3:s} $$ {x}"
    );
    let outputs: Vec<_> = outputs.iter().map(|output| &output.constraint).collect();
    assert_eq!(outputs, ["+&r", "=&r", "={w3}", "=&w"]);
    let inputs: Vec<_> = inputs.iter().map(|input| &input.constraint).collect();
    assert_eq!(inputs, ["{w3}", "w"]);
    assert_eq!(clobbers, &["x9", "cc"]);
    assert_eq!(options, &["volatile", "alignstack"]);
}

/// 診断のコードと、診断が指すソースの部分。
fn located(arch: &str, signature: &str, body: &str) -> Vec<(&'static str, String)> {
    let source = format!(
        "@cfg(target_arch: \"{arch}\")\n@unstable(\"asm\")\nfn f{signature} !{{native, unsafe}} {{\n  {body}\n}}\n"
    );
    check(arch, &source)
        .violations
        .iter()
        .filter(|violation| violation.code.starts_with("native.asm."))
        .map(|violation| {
            let span = violation.span.expect("位置がある");
            let text = &source[span.start as usize..span.end as usize];
            (&violation.code["native.asm.".len()..], text.to_string())
        })
        .collect()
}

#[test]
fn rejects_operands_that_do_not_fit() {
    for (signature, body, code, text) in [
        (
            "(x: i64) -> i64",
            r#"unsafe asm(k: const x) -> (y: i64) { "mov $y, #$k" }"#,
            "const_operand",
            "x",
        ),
        (
            "(x: i64) -> i64",
            r#"unsafe asm(k: x, k: x) -> (y: i64) { "add $y, $k, $k" }"#,
            "duplicate_name",
            "k",
        ),
        (
            "(x: f64) -> f64",
            r#"unsafe asm -> (y: f64) { "fmov ${y:w}, $x" }"#,
            "modifier",
            "${y:w}",
        ),
        (
            "(x: i64) -> i64",
            r#"unsafe asm(k: const 1) -> (y: i64) { "add $y, $x, ${k:w}" }"#,
            "modifier",
            "${k:w}",
        ),
        (
            "(x: i64) -> i64",
            r#"unsafe asm -> (y: i64) { "add $0, $x, #1" }"#,
            "reference",
            "$0",
        ),
        (
            "(x: i64) -> ()",
            r#"unsafe asm(x) options(pure) { "cmp $x, #0" }"#,
            "pure_without_result",
            "pure",
        ),
        (
            "(x: i64, z: i64) -> i64",
            r#"unsafe asm(x in x1, z in w1) -> (y: i64) { "mov $y, x1" }"#,
            "register_conflict",
            "w1",
        ),
        (
            "(x: i64) -> i64",
            r#"unsafe asm(x in x1) -> (y: i64) scratch(t: i64 in x1) { "mov $y, x1" }"#,
            "register_conflict",
            "x1",
        ),
        (
            "(x: i64) -> i64",
            r#"unsafe asm -> (x: i64) { "mov $x, #1" }"#,
            "result_shadows",
            "x",
        ),
        (
            "(x: i64) -> i64",
            r#"unsafe asm -> (y: i64) scratch(x: i64) { "mov $y, $x" }"#,
            "result_shadows",
            "x",
        ),
        (
            "(p: (f64, f64)) -> f64",
            r#"unsafe asm -> (y: f64) { "fmov $y, $p" }"#,
            "operand_type",
            "$p",
        ),
        (
            "(x: bool) -> i64",
            r#"unsafe asm -> (y: i64) { "mov $y, $x" }"#,
            "operand_type",
            "$x",
        ),
        (
            "(x: f64) -> f64",
            r#"unsafe asm(x in x1) -> (y: f64) { "fmov $y, $x" }"#,
            "operand_type",
            "x1",
        ),
        (
            "(x: i64) -> string",
            r#"unsafe asm -> (y: string) { "mov $y, $x" }"#,
            "operand_type",
            "string",
        ),
        (
            "(x: i64) -> i64",
            r#"unsafe asm -> (y: i64) { "add $y, $z, #1" }"#,
            "unknown_name",
            "$z",
        ),
        (
            "(x: i64) -> i64",
            r#"unsafe asm -> (y: i64) { "add $y, $f, #1" }"#,
            "unknown_name",
            "$f",
        ),
        (
            "(x: i64) -> i64",
            r#"unsafe asm -> (y: i64) options(volatle) { "mov $y, $x" }"#,
            "option",
            "volatle",
        ),
        (
            "(x: i64) -> i64",
            r#"unsafe asm(k: x) -> (y: i64) { "mov $y, #1" }"#,
            "unused_operand",
            "k",
        ),
        (
            "() -> ()",
            "var t = (0, 0)\n  unsafe asm(x: var t.0) { \"mov $x, #1\" }",
            "place",
            "t.0",
        ),
        (
            "() -> ()",
            "var g = [[0, 0], [0, 0]]\n  unsafe asm(x: var g[0][1]) { \"mov $x, #1\" }",
            "place",
            "g[0][1]",
        ),
        (
            "(s: string) -> ()",
            r#"unsafe asm(s) { "nop // $s" }"#,
            "operand_type",
            "s",
        ),
        (
            "(x: i64) -> ()",
            r#"unsafe asm(m: mem x + 1) { "ldr x0, $m" }"#,
            "place",
            "x + 1",
        ),
        (
            "() -> ()",
            r#"unsafe asm { "nop\nloop: b loop" }"#,
            "named_label",
            "loop",
        ),
        (
            "(xs: &write [i64]) -> i64",
            r#"unsafe asm(m: var mem xs[0]) -> (y: i64) options(pure) { "ldr $y, $m" }"#,
            "pure_memory_write",
            "pure",
        ),
        (
            "(x: i64) -> ()",
            r#"unsafe asm(x in x1) clobbers(x1, x1) { "nop" }"#,
            "register_conflict",
            "x1",
        ),
        (
            "(x: i64) -> ()",
            r#"unsafe asm(var x in x1) clobbers(x1) { "nop" }"#,
            "register_conflict",
            "x1",
        ),
        (
            "() -> ()",
            r#"unsafe asm { "nop; a: nop" }"#,
            "named_label",
            "a",
        ),
    ] {
        assert_eq!(
            located("aarch64", signature, body),
            [(code, text.to_string())],
            "{body}"
        );
    }
}

/// 文字列の書き方によらず、命令文の中の参照を正しく指す。
#[test]
fn positions_follow_every_kind_of_string() {
    for template in [
        r#""\tあ\u{3042}\n$bad, ${x:q}""#,
        "\"\"\"\n    あ\n    $bad, ${x:q}\n  \"\"\"",
        "r\"\\n $bad, ${x:q}\"",
        "r##\"\"# $bad, ${x:q}\"##",
        r#""\\\"$bad, ${x:q}""#,
    ] {
        let body = format!("unsafe asm {{ {template} }}");
        assert_eq!(
            located("aarch64", "(x: i64) -> ()", &body),
            [("unknown_name", "$bad".to_string())],
            "{template}"
        );
        let body = body.replace("$bad, ", "");
        assert_eq!(
            located("aarch64", "(x: i64) -> ()", &body),
            [("modifier", "${x:q}".to_string())],
            "{template}"
        );
    }
}

#[test]
fn an_input_register_may_be_destroyed() {
    let source = r#"
@cfg(target_arch: "aarch64")
@unstable("asm")
fn f(x: i32, p: f64, xs: &[u8]) -> i64 !{native, unsafe, panic} =
  unsafe asm(x in x1, p in d2, 4 in x16, m: mem xs[0]) -> (y: i64 in x0)
    clobbers(w1, v2, x9) options(pure) { "ldrb w0, $m" }
"#;
    let report = check("aarch64", source);
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    let mir = MirModule::from_typed_module(&report.typed_module);
    let (outputs, inputs, clobbers) = mir
        .functions
        .iter()
        .flat_map(|function| &function.exprs)
        .find_map(|expr| match &expr.kind {
            MirExprKind::Asm {
                outputs,
                inputs,
                clobbers,
                ..
            } => Some((outputs, inputs, clobbers)),
            _ => None,
        })
        .expect("命令文が MIR に残る");
    let outputs: Vec<_> = outputs.iter().map(|output| &output.constraint).collect();
    assert_eq!(outputs, ["=&{x0}", "={x1}", "={v2}"]);
    let inputs: Vec<_> = inputs.iter().map(|input| &input.constraint).collect();
    assert_eq!(inputs, ["{w1}", "{v2}", "{x16}", "*Q"]);
    assert_eq!(clobbers, &["x9", "cc"]);
}

#[test]
fn a_written_place_counts_as_a_result() {
    let body = r#"var y = x
  unsafe asm(var y) options(pure) { "add $y, $y, #1" }"#;
    assert_eq!(located("aarch64", "(x: i64) -> ()", body), []);
}

#[test]
fn an_immutable_place_is_not_written() {
    for body in [
        r#"unsafe asm(var x) { "add $x, $x, #1" }"#,
        "let xs = [1, 2]\n  unsafe asm(m: var mem xs[0]) { \"str xzr, $m\" }",
    ] {
        assert!(
            !codes("aarch64", "(x: i64) -> ()", body).is_empty(),
            "{body}"
        );
    }
}

#[test]
fn needs_an_unsafe_context() {
    let codes = codes(
        "aarch64",
        "(x: i64) -> i64",
        r#"asm -> (y: i64) { "mov $y, $x" }"#,
    );
    assert!(codes.contains(&"native.unsafe_required"), "{codes:?}");
}

#[test]
fn other_targets_take_fixed_registers_only() {
    let fixed = r#"unsafe asm -> (lo: u32 in eax, hi: u32 in edx) { "rdtsc" }"#;
    assert_eq!(codes("x86_64", "() -> (u32, u32)", fixed), [""; 0]);
    let named = r#"unsafe asm -> (y: i64) { "mov $y, 1" }"#;
    assert_eq!(
        located("x86_64", "() -> i64", named),
        [("target_unsupported", "$y".to_string())]
    );
}
