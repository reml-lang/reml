use std::collections::{HashMap, HashSet};

use reml_frontend::diagnostic::DiagnosticSeverity;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn typecheck(source: &str) -> TypecheckReport {
    let parsed = ParserDriver::parse(source);
    assert!(
        parsed
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.severity != Some(DiagnosticSeverity::Error)),
        "parser errors: {:?}",
        parsed.diagnostics
    );
    TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default())
}

fn violation_codes(report: &TypecheckReport) -> Vec<&'static str> {
    report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect()
}

#[test]
fn fixed_width_types_keep_distinct_typed_identities() {
    let report = typecheck(
        r#"
fn int8_id(value: i8) -> i8 = value
fn int16_id(value: i16) -> i16 = value
fn int32_id(value: i32) -> i32 = value
fn int64_id(value: i64) -> i64 = value
fn uint8_id(value: u8) -> u8 = value
fn uint16_id(value: u16) -> u16 = value
fn uint32_id(value: u32) -> u32 = value
fn uint64_id(value: u64) -> u64 = value
fn float32_id(value: f32) -> f32 = value
fn float64_id(value: f64) -> f64 = value
"#,
    );
    assert!(report.is_success(), "violations: {:?}", report.violations);

    let identities = report
        .typed_module
        .functions
        .iter()
        .map(|function| {
            assert_eq!(function.params.len(), 1);
            assert_eq!(function.params[0].ty, function.return_type);
            function.return_type.as_str()
        })
        .collect::<HashSet<_>>();
    assert_eq!(
        identities,
        HashSet::from([
            "Int8", "Int16", "Int32", "Int", "UInt8", "UInt16", "UInt32", "UInt", "Float32",
            "Float",
        ])
    );

    let expected_mir = HashMap::from([
        ("int8_id", "i8"),
        ("int16_id", "i16"),
        ("int32_id", "i32"),
        ("int64_id", "i64"),
        ("uint8_id", "u8"),
        ("uint16_id", "u16"),
        ("uint32_id", "u32"),
        ("uint64_id", "u64"),
        ("float32_id", "f32"),
        ("float64_id", "f64"),
    ]);
    for function in &report.mir.functions {
        let expected = expected_mir[function.name.as_str()];
        assert_eq!(function.params[0].ty, expected);
        assert_eq!(function.return_type, expected);
        assert!(
            function.exprs.iter().all(|expr| expr.ty == expected),
            "{} must preserve {expected} through MIR: {:?}",
            function.name,
            function
                .exprs
                .iter()
                .map(|expr| &expr.ty)
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn arithmetic_and_ordering_reject_types_without_the_operator() {
    let declarations = "struct V { x: float }\ntype alias A = V\ntype R = { x: float }\n";
    for (parameter, operators) in [
        ("V", &["+", "-", "*", "/", "%", "<", ">="][..]),
        ("A", &["+", "<"]),
        ("R", &["+", "<"]),
        ("(int, int)", &["+", "<"]),
        ("[float; 2]", &["+", "<"]),
        ("bool", &["+", "<"]),
        ("char", &["+"]),
        ("string", &["-", "*"]),
    ] {
        for operator in operators {
            let report = typecheck(&format!(
                "{declarations}fn main(a: {parameter}, b: {parameter}) -> () {{\n  let _ = a {operator} b\n  ()\n}}\n"
            ));
            assert_eq!(
                violation_codes(&report),
                ["type.mismatch"],
                "{parameter} {operator}: {:?}",
                report.violations
            );
            assert!(
                report.violations[0]
                    .message
                    .contains(&format!("演算子 `{operator}`")),
                "{:?}",
                report.violations
            );
        }
    }

    // The operand types of this lambda are known only after its body is inferred.
    let report = typecheck(&format!(
        "{declarations}fn main(v: V, w: V) -> () {{\n  let _ = ((a, b) => a + b)(v, w)\n  ()\n}}\n"
    ));
    assert_eq!(
        violation_codes(&report),
        ["type.mismatch"],
        "{:?}",
        report.violations
    );
}

const OPERATOR_IMPLS: &str = r#"struct V { x: float }
struct W { x: float }
impl Mul<float> for V {
  type Output = V
  fn mul(self, other: float) -> V = V { x: self.x * other }
}
impl Mul<V> for V {
  type Output = float
  fn mul(self, other: V) -> float = self.x * other.x
}
impl Neg for V {
  type Output = V
  fn neg(self) -> V = V { x: -self.x }
}
"#;

#[test]
fn user_operators_select_implementations_by_both_operands() {
    for (expression, ty) in [
        ("v * 2.0", "V"),
        ("v * v", "float"),
        ("-v * 2.0", "V"),
        ("-(v * v)", "float"),
        ("(if v.x > 0.0 then v else -v) * v", "float"),
    ] {
        let source = |ty: &str| {
            format!(
                "{OPERATOR_IMPLS}fn main(v: V) -> () {{\n  let _: {ty} = {expression}\n  ()\n}}\n"
            )
        };
        let report = typecheck(&source(ty));
        assert!(report.is_success(), "{expression}: {:?}", report.violations);
        assert_eq!(violation_codes(&typecheck(&source("W"))), ["type.mismatch"]);
    }
}

#[test]
fn user_operators_report_what_is_missing() {
    for (expression, code, message, note) in [
        (
            "v * true",
            "type.mismatch",
            "`V` と `bool`",
            "使える組み合わせ: `V * V`、`V * float`",
        ),
        (
            "2.0 * v",
            "type.mismatch",
            "`float` と `V`",
            "`impl Mul<V> for float`",
        ),
        (
            "v + v",
            "type.mismatch",
            "`+` は `V`",
            "`impl Add<V> for V`",
        ),
        (
            "v * w",
            "type.mismatch",
            "`V` と `W`",
            "`impl Mul<W> for V`",
        ),
        ("-w", "type.mismatch", "`-` は `W`", "`impl Neg for W`"),
        (
            "(k => v * k)",
            "typeclass.impl.ambiguous",
            "型注釈",
            "`V * float`",
        ),
        (
            "((a, b) => a * b)(v, v)",
            "type.mismatch",
            "決まっていません",
            "型注釈",
        ),
    ] {
        let report = typecheck(&format!(
            "{OPERATOR_IMPLS}fn main(v: V, w: W) -> () {{\n  let _ = {expression}\n  ()\n}}\n"
        ));
        assert_eq!(
            violation_codes(&report),
            [code],
            "{expression}: {:?}",
            report.violations
        );
        let violation = &report.violations[0];
        assert!(
            violation.message.contains(message),
            "{expression}: {violation:?}"
        );
        assert!(
            format!("{:?}", violation.notes).contains(note),
            "{expression}: {violation:?}"
        );
    }
}

#[test]
fn operators_ignore_a_local_trait_with_the_same_name() {
    let local = "trait Add<Rhs> { fn plus(self, other: Rhs) -> int }\nstruct V { x: int }\nimpl Add<V> for V { fn plus(self, other: V) -> int = self.x + other.x }\n";
    let body = "fn main(v: V) -> int = (v + v).x + v.plus(v)\n";
    let report = typecheck(&format!("{local}{body}"));
    assert_eq!(
        violation_codes(&report),
        ["type.mismatch"],
        "{:?}",
        report.violations
    );
    assert!(
        format!("{:?}", report.violations[0].notes).contains("impl std.prelude.Add<V> for V"),
        "{:?}",
        report.violations
    );
    let standard = "impl std.prelude.Add<V> for V {\n  type Output = V\n  fn add(self, other: V) -> V = V { x: self.x + other.x }\n}\n";
    let report = typecheck(&format!("{local}{standard}{body}"));
    assert!(report.is_success(), "{:?}", report.violations);
}

#[test]
fn builtin_operators_cannot_be_redefined() {
    let report = typecheck("impl Add<int> for int {\n  type Output = int\n  fn add(self, other: int) -> int = self\n}\n");
    assert_eq!(
        violation_codes(&report),
        ["typeclass.impl.orphan"],
        "{:?}",
        report.violations
    );
}

#[test]
fn arithmetic_and_ordering_accept_builtin_operands() {
    for (parameter, operators) in [
        ("int", &["+", "-", "*", "/", "%", "<"][..]),
        ("u8", &["+", "-", "*", "/", "%", "<"]),
        ("f32", &["+", "-", "*", "/", "<"]),
        ("float", &["+", "-", "*", "/", "<"]),
        ("string", &["+", "<"]),
        ("char", &["<"]),
    ] {
        for operator in operators {
            let report = typecheck(&format!(
                "type alias A = {parameter}\nfn main(a: A, b: {parameter}) -> () {{\n  let _ = a {operator} b\n  ()\n}}\n"
            ));
            assert!(
                report.is_success(),
                "{parameter} {operator}: {:?}",
                report.violations
            );
        }
    }
    // The message has a standard library type name that differs from `string` only in spelling.
    let report = typecheck(
        "fn main(error: IoError) -> string = match error.operation with\n  | Some(name) -> \"{name}: \" + error.message\n  | _ -> \"\" + error.message\n",
    );
    assert!(report.is_success(), "violations: {:?}", report.violations);
}

#[test]
fn generic_operators_need_a_bound() {
    for (function, message, note) in [
        (
            "fn f<T>(a: T, b: T) -> T = a + b",
            "`+` を型パラメータ `T`",
            "where T: Add`",
        ),
        (
            "fn f<T>(a: T) -> T = -a",
            "`-` を型パラメータ `T`",
            "where T: Neg`",
        ),
        (
            "fn f<T>(a: T, k: float) -> T = a * k",
            "`T` と `float`",
            "where T: Mul<float>`",
        ),
        (
            "fn f<T>(k: float, a: T) -> T = k * a",
            "`float` と `T`",
            "where float: Mul<T>`",
        ),
        (
            "fn f<T>(a: T, b: T) -> T where T: Add = a - b",
            "`-` を型パラメータ `T`",
            "where T: Sub`",
        ),
        (
            "fn f<T>(a: T, b: T) -> T where T: Mul<float> = a * b",
            "`*` を型パラメータ `T`",
            "where T: Mul`",
        ),
        (
            "fn f<T, U>(a: T, b: T) -> T where U: Add = a + b",
            "`+` を型パラメータ `T`",
            "where T: Add`",
        ),
        ("fn f(a, b) = a + b", "型が決まりません", "型注釈"),
        ("let f = (a, b) => a + b", "型が決まりません", "型注釈"),
        (
            "fn f() -> () { let g = (a, b) => a + b }",
            "型が決まりません",
            "型注釈",
        ),
    ] {
        let report = typecheck(&format!("{function}\n"));
        assert_eq!(
            violation_codes(&report),
            ["type.mismatch"],
            "{function}: {:?}",
            report.violations
        );
        let violation = &report.violations[0];
        assert!(
            violation.message.contains(message),
            "{function}: {violation:?}"
        );
        assert!(
            format!("{:?}", violation.notes).contains(note),
            "{function}: {violation:?}"
        );
    }
}

#[test]
fn operator_bounds_keep_the_operand_type() {
    let functions = format!(
        "{OPERATOR_IMPLS}fn double<T>(a: T) -> T where T: Add = a + a\nfn square<T>(a: T) -> T where T: Mul = a * a\nfn scale<T>(a: T, k: float) -> T where T: Mul<float> = a * k\nfn flip<T>(a: T) -> T where T: Neg = -a\n"
    );
    for (expression, ty) in [
        ("double(1)", "int"),
        ("double(1.5)", "float"),
        ("double(\"a\")", "string"),
        ("scale(v, 2.0)", "V"),
        ("v * 2", "V"),
        (
            "{ let f = (a, b) => a * b; let _ = f(1.5, 2.0); f(1, 2) }",
            "float",
        ),
        ("scale(1.5, 2.0)", "float"),
        ("flip(v)", "V"),
        ("{ let f = (a, b) => a * b; f(1.5, 2.0) }", "float"),
    ] {
        let report = typecheck(&format!(
            "{functions}fn main(v: V) -> () {{\n  let _: {ty} = {expression}\n  ()\n}}\n"
        ));
        assert!(report.is_success(), "{expression}: {:?}", report.violations);
    }
    for (expression, code) in [
        // The dot product returns `float`, so `V` cannot stand for the result.
        ("square(v)", "type.mismatch"),
        ("square(\"a\")", "typeclass.obligation.missing"),
        ("double(v)", "typeclass.obligation.missing"),
        ("double(true)", "typeclass.obligation.missing"),
        ("scale(1, 2.0)", "typeclass.obligation.missing"),
        // A closure without annotations has one operand type.
        (
            "{ let f = (a, b) => a * b; let _ = f(1.5, 2.0); let n = 1; f(n, n) }",
            "type.mismatch",
        ),
    ] {
        let report = typecheck(&format!(
            "{functions}fn main(v: V) -> () {{\n  let _ = {expression}\n  ()\n}}\n"
        ));
        assert!(
            violation_codes(&report).contains(&code),
            "{expression}: {:?}",
            report.violations
        );
    }
}

#[test]
fn borrowed_struct_fields_keep_their_declared_type() {
    for body in ["self.x", "self.x * self.x"] {
        let report = typecheck(&format!(
            "struct V {{ x: float }}\nimpl V {{\n  fn get(&self) -> string {{ {body} }}\n}}\n"
        ));
        assert_eq!(
            violation_codes(&report),
            ["type.mismatch"],
            "{body}: {:?}",
            report.violations
        );
    }
}

#[test]
fn math_functions_reject_types_outside_their_contract() {
    for (function, ty) in [
        ("sin(a)", "f32"),
        ("cos(a)", "f32"),
        ("tan(a)", "f32"),
        ("exp(a)", "f32"),
        ("sqrt(a)", "f32"),
        ("abs(a)", "f32"),
        ("sign(a)", "f32"),
        ("min(a, a)", "f32"),
        ("max(a, a)", "i32"),
        ("pow(a, a)", "f32"),
    ] {
        let source = |ty: &str| {
            format!("use std.math as Math\nfn main(a: {ty}) -> () {{\n  let _ = Math.{function}\n  ()\n}}\n")
        };
        let report = typecheck(&source(ty));
        assert_eq!(
            violation_codes(&report),
            ["type.mismatch"],
            "{function}: {:?}",
            report.violations
        );
        let report = typecheck(&source("float"));
        assert!(report.is_success(), "{function}: {:?}", report.violations);
    }
}

#[test]
fn canonical_numeric_aliases_share_one_identity() {
    let report = typecheck(
        r#"
fn int_alias(value: int) -> i64 = value
fn uint_alias(value: uint) -> u64 = value
fn float_alias(value: float) -> f64 = value
"#,
    );
    assert!(report.is_success(), "violations: {:?}", report.violations);
    for function in &report.typed_module.functions {
        assert_eq!(
            function.params[0].ty, function.return_type,
            "{} must use one structured identity",
            function.name
        );
    }
}

#[test]
fn lowercase_primitive_annotations_and_casts_keep_existing_mir_types() {
    let report = typecheck(
        r#"
fn sized(value: i64) -> i32 = value as i32
fn unsigned(value: u64) -> u8 = value as u8
fn real(value: f64) -> f32 = value as f32
fn aliases(value: uint) -> int = value as int
fn flag(value: int) -> bool = value as bool
fn letter(value: int) -> char = value as char
fn label(value: string) -> string = value
fn octets(value: bytes) -> bytes = value
"#,
    );
    assert!(report.can_publish_mir(), "{:?}", report.violations);
    let expected = HashMap::from([
        ("sized", "i32"),
        ("unsigned", "u8"),
        ("real", "f32"),
        ("aliases", "i64"),
        ("flag", "Bool"),
        ("letter", "Char"),
        ("label", "Str"),
        ("octets", "Bytes"),
    ]);
    for function in &report.mir.functions {
        assert_eq!(function.return_type, expected[function.name.as_str()]);
    }
}

#[test]
fn primitive_spelling_uses_the_local_type_alias_in_annotations_and_casts() {
    let report = typecheck("type alias i32 = u8\nfn narrow(value: int) -> i32 = value as i32");
    assert!(report.can_publish_mir(), "{:?}", report.violations);
    assert_eq!(report.mir.functions[0].return_type, "u8");
}

#[test]
fn primitive_spelling_uses_the_generic_parameter_at_cast_sites() {
    let report = typecheck("fn keep<i32>(value: i32) -> i32 = value");
    assert!(report.can_publish_mir(), "{:?}", report.violations);

    let report = typecheck("fn narrow<i32>(value: int) -> i32 = value as i32");
    assert!(violation_codes(&report).contains(&"language.cast.invalid_target"));
    assert!(!report.can_publish_mir());
}

#[test]
fn extern_primitive_labels_follow_resolution_and_keep_abi_tokens() {
    for (scope, source_type, abi_type) in [
        ("", "i32", "Int32"),
        ("type alias i32 = u8\n", "i32", "UInt8"),
    ] {
        let source = format!(
            "{scope}extern \"C\" {{\n  @link_name(\"reml_test_scalar\")\n  fn foreign(value: {source_type}) -> {source_type};\n}}"
        );
        let report = typecheck(&source);
        assert!(report.can_publish_mir(), "{:?}", report.violations);
        let signature = &report.mir.externs[0];
        assert_eq!(signature.params[0].ty, abi_type);
        assert_eq!(signature.return_type, abi_type);
    }
}

#[test]
fn literals_specialize_only_when_the_value_fits() {
    let accepted = typecheck(
        r#"
fn signed_small() -> i8 = 127
fn unsigned_small() -> u8 = 255
fn float_small() -> f32 = 1.25
"#,
    );
    assert!(
        accepted.is_success(),
        "violations: {:?}",
        accepted.violations
    );

    for source in [
        "fn too_large() -> i8 = 128",
        "fn negative_unsigned() -> u8 = -1",
    ] {
        let rejected = typecheck(source);
        assert!(
            violation_codes(&rejected).contains(&"language.literal.integer_out_of_range"),
            "{source}: {:?}",
            rejected.violations
        );
        assert!(!rejected.can_publish_mir());
    }
}

#[test]
fn mixed_width_calls_are_rejected_without_implicit_promotion() {
    let report = typecheck(
        r#"
fn needs_int8(value: i8) -> i8 = value
fn wrong(value: i16) -> i8 = needs_int8(value)
"#,
    );
    assert!(
        violation_codes(&report).contains(&"type.mismatch"),
        "violations: {:?}",
        report.violations
    );
    assert!(!report.can_publish_mir());

    let alias_report = typecheck(
        r#"
fn needs_int64(value: i64) -> i64 = value
fn accepted(value: int) -> i64 = needs_int64(value)
"#,
    );
    assert!(
        alias_report.is_success(),
        "violations: {:?}",
        alias_report.violations
    );
}

#[test]
fn trait_selection_and_method_lookup_distinguish_widths() {
    let report = typecheck(
        r#"
trait Echo<T> { fn echo(value: T) -> T; }
impl Echo<i8> for i8 { fn echo(value: i8) -> i8 = value }
impl Echo<i16> for i16 { fn echo(value: i16) -> i16 = value }
fn via_method(value: i8) -> i8 = value.echo()
fn via_associated(value: i16) -> i16 = Echo.echo(value)
"#,
    );
    assert!(report.is_success(), "violations: {:?}", report.violations);
    assert!(report.can_publish_mir());
    let mir = serde_json::to_string(&report.mir).expect("serialize MIR");
    assert!(mir.contains("impl__Int8__echo"));
    assert!(mir.contains("impl__Int16__echo"));
}

#[test]
fn transparent_alias_impl_heads_are_duplicates() {
    let report = typecheck(
        r#"
trait Marker<T> {}
impl Marker<int> for int {}
impl Marker<i64> for i64 {}
"#,
    );
    assert!(
        violation_codes(&report).contains(&"typeclass.impl.duplicate"),
        "violations: {:?}",
        report.violations
    );
    assert!(!report.can_publish_mir());
}

#[test]
fn memory_and_c_abi_roles_are_distinct_nominal_identities() {
    let report = typecheck(
        r#"
use std.interop.c.types.{size_t, ptrdiff_t}

fn memory_size(value: MemorySize) -> MemorySize = value
fn memory_offset(value: MemoryOffset) -> MemoryOffset = value
fn memory_address(value: MemoryAddress) -> MemoryAddress = value
fn c_size(value: size_t) -> size_t = value
fn c_ptr_diff(value: ptrdiff_t) -> ptrdiff_t = value
"#,
    );
    assert!(report.is_success(), "violations: {:?}", report.violations);
    let identities = report
        .typed_module
        .functions
        .iter()
        .map(|function| function.return_type.as_str())
        .collect::<HashSet<_>>();
    assert_eq!(
        identities,
        HashSet::from([
            "MemorySize",
            "MemoryOffset",
            "MemoryAddress",
            "std.interop.c.types.size_t",
            "std.interop.c.types.ptrdiff_t",
        ])
    );
    for function in &report.mir.functions {
        assert_eq!(function.params[0].ty, function.return_type);
        assert_eq!(function.exprs[0].ty, function.return_type);
    }

    let rejected = typecheck(
        r#"
fn needs_size(value: MemorySize) -> MemorySize = value
fn wrong(value: int) -> MemorySize = needs_size(value)
"#,
    );
    assert!(violation_codes(&rejected).contains(&"type.mismatch"));
    assert!(!rejected.can_publish_mir());
}

#[test]
fn c_abi_size_types_require_import_and_reject_obsolete_builtin_names() {
    for name in ["size_t", "ptrdiff_t", "CSize", "CPtrDiff"] {
        let source = format!("fn id(value: {name}) -> {name} = value");
        assert!(violation_codes(&typecheck(&source)).contains(&"type.unresolved_ident"));
    }

    let user_types = typecheck(
        r#"
type alias CSize = u8
type alias CPtrDiff = i8
fn byte(value: CSize) -> u8 = value
fn signed_byte(value: CPtrDiff) -> i8 = value
"#,
    );
    assert!(user_types.is_success(), "{:?}", user_types.violations);
}

#[test]
fn c_fundamental_integers_keep_their_nominal_identity() {
    let source = r#"
use std.interop.c.types.{c_char, c_int, c_long, c_longlong, c_schar}
fn c_long_value(value: c_long) -> c_long = value
fn c_ll_value(value: c_longlong) -> c_longlong = value
fn c_char_value(value: c_char) -> c_char = value
fn c_schar_value(value: c_schar) -> c_schar = value
fn convert(value: i32) -> Result<c_int, NumericConversionError> = base.intrinsics.convert.try_into(value)
"#;
    let report = typecheck(source);
    assert!(report.can_publish_mir(), "{:?}", report.violations);
    assert_eq!(
        report.mir.functions[0].return_type,
        "std.interop.c.types.c_long"
    );
    assert_eq!(
        report.mir.functions[1].return_type,
        "std.interop.c.types.c_longlong"
    );
    let implicit = format!(
        "{source}\nfn wrong_char(value: c_char) -> c_schar = value\nfn wrong_int(value: i32) -> c_int = value",
    );
    let diagnostics = typecheck(&implicit);
    assert!(
        violation_codes(&diagnostics)
            .iter()
            .filter(|&&code| code == "type.mismatch")
            .count()
            >= 2,
        "{:?}",
        diagnostics.violations
    );
}

#[test]
fn memory_layout_associated_values_return_memory_size() {
    let report = typecheck(
        r#"
fn size() -> MemorySize = type(MemoryLayout<int>).size
fn alignment() -> MemorySize = type ( MemoryLayout< RawPointer > ) . alignment
fn stride() -> MemorySize = type(MemoryLayout<f32>) /* keep */ .stride
"#,
    );
    assert!(report.is_success(), "violations: {:?}", report.violations);
    assert!(report
        .typed_module
        .functions
        .iter()
        .all(|function| function.return_type.as_str() == "MemorySize"));
}

#[test]
fn platform_role_conversions_require_the_checked_try_from_boundary() {
    let report = typecheck(
        r#"
use std.interop.c.types.{size_t, ptrdiff_t}

fn into_size(value: int) -> Result<MemorySize, NumericConversionError> = base.intrinsics.convert.try_into(value)
fn into_offset(value: int) -> Result<MemoryOffset, NumericConversionError> = base.intrinsics.convert.try_into(value)
fn into_address(value: uint) -> Result<MemoryAddress, NumericConversionError> = base.intrinsics.convert.try_into(value)
fn into_c_size(value: uint) -> Result<size_t, NumericConversionError> = base.intrinsics.convert.try_into(value)
fn into_c_ptrdiff(value: int) -> Result<ptrdiff_t, NumericConversionError> = base.intrinsics.convert.try_into(value)
fn size_to_int(value: MemorySize) -> Result<int, NumericConversionError> = base.intrinsics.convert.try_into(value)
"#,
    );
    assert!(report.is_success(), "violations: {:?}", report.violations);
    assert!(report.can_publish_mir());

    let implicit = typecheck("fn wrong(value: int) -> MemorySize = value");
    assert!(violation_codes(&implicit).contains(&"type.mismatch"));
    assert!(!implicit.can_publish_mir());
}
