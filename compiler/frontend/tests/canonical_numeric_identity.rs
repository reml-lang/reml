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
fn int8_id(value: Int8) -> Int8 = value
fn int16_id(value: Int16) -> Int16 = value
fn int32_id(value: Int32) -> Int32 = value
fn int64_id(value: Int64) -> Int64 = value
fn uint8_id(value: UInt8) -> UInt8 = value
fn uint16_id(value: UInt16) -> UInt16 = value
fn uint32_id(value: UInt32) -> UInt32 = value
fn uint64_id(value: UInt64) -> UInt64 = value
fn float32_id(value: Float32) -> Float32 = value
fn float64_id(value: Float64) -> Float64 = value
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
fn canonical_numeric_aliases_share_one_identity() {
    let report = typecheck(
        r#"
fn int_alias(value: Int) -> Int64 = value
fn uint_alias(value: UInt) -> UInt64 = value
fn float_alias(value: Float) -> Float64 = value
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
        ("", "Int32", "Int32"),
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
fn signed_small() -> Int8 = 127
fn unsigned_small() -> UInt8 = 255
fn float_small() -> Float32 = 1.25
"#,
    );
    assert!(
        accepted.is_success(),
        "violations: {:?}",
        accepted.violations
    );

    for source in [
        "fn too_large() -> Int8 = 128",
        "fn negative_unsigned() -> UInt8 = -1",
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
fn needs_int8(value: Int8) -> Int8 = value
fn wrong(value: Int16) -> Int8 = needs_int8(value)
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
fn needs_int64(value: Int64) -> Int64 = value
fn accepted(value: Int) -> Int64 = needs_int64(value)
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
impl Echo<Int8> for Int8 { fn echo(value: Int8) -> Int8 = value }
impl Echo<Int16> for Int16 { fn echo(value: Int16) -> Int16 = value }
fn via_method(value: Int8) -> Int8 = value.echo()
fn via_associated(value: Int16) -> Int16 = Echo.echo(value)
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
impl Marker<Int> for Int {}
impl Marker<Int64> for Int64 {}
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
fn wrong(value: Int) -> MemorySize = needs_size(value)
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
fn convert(value: i32) -> Result<c_int, NumericConversionError> = std.math.convert.try_into(value)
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
        violation_codes(&diagnostics).iter().filter(|&&code| code == "type.mismatch").count() >= 2,
        "{:?}",
        diagnostics.violations
    );
}

#[test]
fn memory_layout_associated_values_return_memory_size() {
    let report = typecheck(
        r#"
fn size() -> MemorySize = type(MemoryLayout<Int>).size
fn alignment() -> MemorySize = type ( MemoryLayout< RawPointer > ) . alignment
fn stride() -> MemorySize = type(MemoryLayout<Float32>) /* keep */ .stride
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

fn into_size(value: Int) -> Result<MemorySize, NumericConversionError> = std.math.convert.try_into(value)
fn into_offset(value: Int) -> Result<MemoryOffset, NumericConversionError> = std.math.convert.try_into(value)
fn into_address(value: UInt) -> Result<MemoryAddress, NumericConversionError> = std.math.convert.try_into(value)
fn into_c_size(value: UInt) -> Result<size_t, NumericConversionError> = std.math.convert.try_into(value)
fn into_c_ptrdiff(value: Int) -> Result<ptrdiff_t, NumericConversionError> = std.math.convert.try_into(value)
fn size_to_int(value: MemorySize) -> Result<Int, NumericConversionError> = std.math.convert.try_into(value)
"#,
    );
    assert!(report.is_success(), "violations: {:?}", report.violations);
    assert!(report.can_publish_mir());

    let implicit = typecheck("fn wrong(value: Int) -> MemorySize = value");
    assert!(violation_codes(&implicit).contains(&"type.mismatch"));
    assert!(!implicit.can_publish_mir());
}
