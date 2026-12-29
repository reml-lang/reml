//! `std.interop` values, routes, and ABI for the safe facade, DSL, and raw operations.

use super::interop_platform_catalog::{launch_parameter, launch_symbol, NATIVE_FFI_OWNER};
use super::*;
use crate::stdlib::*;

const STRING_OWNER: &str = "runtime/src/stdlib/interop/c_string.rs";
const OUTPUT_OWNER: &str = "runtime/src/stdlib/interop/c_output.rs";
const STRING_TEST: &str = "spec/boundaries/cases/ffi/c-string.reml";

#[derive(Clone, Copy)]
enum Route {
    Direct(&'static str),
    Custom(&'static str, &'static str),
    CustomOnly(&'static str),
    Unsupported,
}

const VALUES: &[(&str, &str, Route)] = &[
    (
        "std.interop.c.pointer.null",
        "pointer",
        Route::CustomOnly("c-pointer.null"),
    ),
    (
        "std.interop.c.pointer.null_mut",
        "pointer",
        Route::CustomOnly("c-pointer.null-mut"),
    ),
    (
        "std.interop.c.pointer.as_const",
        "pointer",
        Route::CustomOnly("c-pointer.as-const"),
    ),
    (
        "std.interop.c.pointer.cast",
        "pointer",
        Route::CustomOnly("c-pointer.cast"),
    ),
    (
        "std.interop.c.pointer.cast_mut",
        "pointer",
        Route::CustomOnly("c-pointer.cast-mut"),
    ),
    (
        "std.interop.c.pointer.offset",
        "pointer",
        Route::CustomOnly("c-pointer.offset"),
    ),
    (
        "std.interop.c.pointer.offset_mut",
        "pointer",
        Route::CustomOnly("c-pointer.offset-mut"),
    ),
    (
        "std.interop.c.pointer.is_null",
        "pointer",
        Route::CustomOnly("c-pointer.is-null"),
    ),
    (
        "std.interop.c.pointer.load_unchecked",
        "pointer",
        Route::CustomOnly("c-pointer.load"),
    ),
    (
        "std.interop.c.pointer.store_unchecked",
        "pointer",
        Route::CustomOnly("c-pointer.store"),
    ),
    (
        "std.interop.c.pointer.load_field_unchecked",
        "pointer",
        Route::CustomOnly("c-pointer.load-field"),
    ),
    (
        "std.interop.c.pointer.store_field_unchecked",
        "pointer",
        Route::CustomOnly("c-pointer.store-field"),
    ),
    (
        "std.interop.c.pointer.atomic_load",
        "pointer",
        Route::CustomOnly("c-pointer.atomic-load"),
    ),
    (
        "std.interop.c.pointer.atomic_store",
        "pointer",
        Route::CustomOnly("c-pointer.atomic-store"),
    ),
    (
        "std.interop.c.pointer.atomic_exchange",
        "pointer",
        Route::CustomOnly("c-pointer.atomic-exchange"),
    ),
    (
        "std.interop.c.pointer.atomic_compare_exchange",
        "pointer",
        Route::CustomOnly("c-pointer.atomic-compare-exchange"),
    ),
    (
        "std.interop.c.pointer.atomic_fetch_add",
        "pointer",
        Route::CustomOnly("c-pointer.atomic-fetch-add"),
    ),
    (
        "std.interop.c.pointer.atomic_fetch_sub",
        "pointer",
        Route::CustomOnly("c-pointer.atomic-fetch-sub"),
    ),
    (
        "std.interop.c.pointer.atomic_fetch_and",
        "pointer",
        Route::CustomOnly("c-pointer.atomic-fetch-and"),
    ),
    (
        "std.interop.c.pointer.atomic_fetch_or",
        "pointer",
        Route::CustomOnly("c-pointer.atomic-fetch-or"),
    ),
    (
        "std.interop.c.pointer.atomic_fetch_xor",
        "pointer",
        Route::CustomOnly("c-pointer.atomic-fetch-xor"),
    ),
    (
        "std.interop.c.pointer.hold",
        "pointer",
        Route::CustomOnly("c-pointer.hold"),
    ),
    (
        "std.interop.c.pointer.read_held",
        "pointer",
        Route::CustomOnly("c-pointer.read-held"),
    ),
    (
        "std.interop.c.pointer.take_held",
        "pointer",
        Route::CustomOnly("c-pointer.take-held"),
    ),
    (
        "std.interop.c.memory.with_output",
        "output",
        Route::Direct("reml_std_interop_c_memory_with_output_v1"),
    ),
    (
        "std.interop.c.string.with_output",
        "output",
        Route::Direct("reml_std_interop_c_string_with_output_v1"),
    ),
    (
        "std.interop.c.string.with_edit",
        "output",
        Route::Direct("reml_std_interop_c_string_with_edit_v1"),
    ),
    (
        "std.interop.c.string.to_c_string",
        "string",
        Route::Direct("reml_std_interop_c_string_to_c_string_v1"),
    ),
    (
        "std.interop.c.string.from_c_string",
        "string",
        Route::Direct("reml_std_interop_c_string_from_c_string_v1"),
    ),
    (
        "std.interop.c.string.validate_nul_terminated",
        "string",
        Route::Direct("reml_std_interop_c_string_validate_nul_terminated_v1"),
    ),
    (
        "std.interop.c.string.append",
        "string",
        Route::Direct("reml_std_interop_c_string_append_v1"),
    ),
    (
        "std.interop.c.string.with_c_string",
        "string",
        Route::Direct("reml_std_interop_c_string_with_c_string_v1"),
    ),
    (
        "std.interop.c.string.with_view",
        "string",
        Route::Direct("reml_std_interop_c_string_with_view_v1"),
    ),
    (
        "std.interop.c.string.with_chars",
        "string",
        Route::Direct("reml_std_interop_c_string_with_chars_v1"),
    ),
    (
        "std.interop.c.string.with_raw_view",
        "string",
        Route::Direct("reml_std_interop_c_string_with_raw_view_v1"),
    ),
    (
        "std.interop.c.bind_library",
        "safe_facade",
        Route::Direct("reml_std_interop_c_bind_library_v2"),
    ),
    (
        "std.interop.c.call_ffi",
        "safe_facade",
        Route::Direct("reml_std_interop_c_call_ffi_v2"),
    ),
    (
        "std.interop.c.call_with_capability",
        "safe_facade",
        Route::Direct("reml_std_interop_c_call_with_capability_v2"),
    ),
    (
        "std.interop.c.get_function",
        "safe_facade",
        Route::Direct("reml_std_interop_c_get_function_v2"),
    ),
    (
        "std.interop.c.dsl.ffi_library.bind_fn",
        "dsl",
        Route::Direct("reml_std_interop_c_dsl_bind_fn_v2"),
    ),
    (
        "std.interop.c.dsl.bind_library",
        "dsl",
        Route::Direct("reml_std_interop_c_dsl_bind_library_v2"),
    ),
    (
        "std.interop.c.dsl.bind_verified",
        "dsl",
        Route::Direct("reml_std_interop_c_dsl_bind_verified_v1"),
    ),
    (
        "std.interop.c.dsl.const_ptr",
        "dsl",
        Route::Direct("reml_std_interop_c_dsl_const_ptr"),
    ),
    (
        "std.interop.c.dsl.double",
        "dsl",
        Route::Custom(
            "std-interop-c-dsl-double.lowering-v1",
            "reml_std_interop_c_dsl_double",
        ),
    ),
    (
        "std.interop.c.dsl.fn_sig",
        "dsl",
        Route::Direct("reml_std_interop_c_dsl_fn_sig"),
    ),
    (
        "std.interop.c.dsl.int",
        "dsl",
        Route::Custom(
            "std-interop-c-dsl-int.lowering-v1",
            "reml_std_interop_c_dsl_int",
        ),
    ),
    (
        "std.interop.c.dsl.ptr",
        "dsl",
        Route::Direct("reml_std_interop_c_dsl_ptr"),
    ),
    (
        "std.interop.c.dsl.void",
        "dsl",
        Route::Direct("reml_std_interop_c_dsl_void"),
    ),
    (
        "std.interop.c.dsl.wrap",
        "dsl",
        Route::Direct("reml_std_interop_c_dsl_wrap_v2"),
    ),
    (
        "std.interop.c.raw.addr_of",
        "raw",
        Route::CustomOnly("std-interop-c-raw-addr-of.lowering-v2"),
    ),
    (
        "std.interop.c.raw.bounds_check",
        "raw",
        Route::CustomOnly("std-interop-c-raw-bounds-check.lowering-v2"),
    ),
    (
        "std.interop.c.raw.check_alignment",
        "raw",
        Route::CustomOnly("std-interop-c-raw-check-alignment.lowering-v2"),
    ),
    (
        "std.interop.c.raw.copy_nonoverlapping",
        "raw",
        Route::CustomOnly("std-interop-c-raw-copy-nonoverlapping.lowering-v2"),
    ),
    (
        "std.interop.c.raw.copy_to",
        "raw",
        Route::CustomOnly("std-interop-c-raw-copy-to.lowering-v2"),
    ),
    (
        "std.interop.c.raw.debug_repr",
        "raw",
        Route::CustomOnly("std-interop-c-raw-debug-repr.lowering-v2"),
    ),
    (
        "std.interop.c.raw.fill",
        "raw",
        Route::CustomOnly("std-interop-c-raw-fill.lowering-v2"),
    ),
    (
        "std.interop.c.raw.read",
        "raw",
        Route::CustomOnly("std-interop-c-raw-read.lowering-v2"),
    ),
    (
        "std.interop.c.raw.read_unaligned",
        "raw",
        Route::CustomOnly("std-interop-c-raw-read-unaligned.lowering-v2"),
    ),
    (
        "std.interop.c.raw.require_non_null",
        "raw",
        Route::CustomOnly("std-interop-c-raw-require-non-null.lowering-v2"),
    ),
    (
        "std.interop.c.raw.span_from_raw_parts",
        "raw",
        Route::Unsupported,
    ),
    ("std.interop.c.raw.span_split_at", "raw", Route::Unsupported),
    (
        "std.interop.c.raw.write",
        "raw",
        Route::CustomOnly("std-interop-c-raw-write.lowering-v2"),
    ),
    (
        "std.interop.c.raw.write_unaligned",
        "raw",
        Route::CustomOnly("std-interop-c-raw-write-unaligned.lowering-v2"),
    ),
];

const DORMANT_RAW_ABIS: &[(&str, &str)] = &[
    ("addr_of", "reml_std_interop_c_raw_addr_of"),
    (
        "require_non_null",
        "reml_std_interop_c_raw_require_non_null",
    ),
    (
        "span_from_raw_parts",
        "reml_std_interop_c_raw_span_from_raw_parts",
    ),
    ("span_split_at", "reml_std_interop_c_raw_span_split_at"),
    ("bounds_check", "reml_std_interop_c_raw_bounds_check"),
];

pub fn catalog_contract() -> StdlibContractV3 {
    let surfaces = VALUES
        .iter()
        .map(|(path, lane, _)| surface(path, lane))
        .collect::<Vec<_>>();
    let frontend = surfaces
        .iter()
        .map(|surface| FrontendSemantics {
            surface_key: surface.key.clone(),
            signature: output_signature(&surface.canonical_path)
                .or_else(|| string_signature(&surface.canonical_path))
                .or_else(|| pointer_signature(&surface.canonical_path))
                .or_else(|| p31_signature(&surface.canonical_path)),
            binding: if matches!(surface.subfamily.as_deref(), Some("string" | "output" | "pointer")) {
                FrontendBinding::Generated
            } else { FrontendBinding::Custom {
                id: CustomSchemeId(format!(
                    "std.interop.family-schemes-v1:{}",
                    surface.canonical_path
                )),
            } },
            registration_phase: RegistrationPhase::DependentValue,
            depends_on: Vec::new(),
            produces: Vec::new(),
            aliases: Vec::new(),
            fingerprint_policy: if matches!(surface.subfamily.as_deref(), Some("string" | "output" | "pointer")) {
                FingerprintPolicy::Exact
            } else {
                FingerprintPolicy::CustomScheme
            },
            source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_interop".into(),
        })
        .collect();
    let execution = VALUES
        .iter()
        .map(|(path, lane, route)| execution(path, lane, *route))
        .collect();
    let mut artifact_abis = VALUES
        .iter()
        .filter_map(|(path, _, route)| match route {
            Route::Direct(symbol) | Route::Custom(_, symbol) => Some(surface_abi(path, symbol)),
            Route::CustomOnly(_) | Route::Unsupported => None,
        })
        .collect::<Vec<_>>();
    artifact_abis.extend(
        DORMANT_RAW_ABIS
            .iter()
            .map(|(operation, symbol)| dormant_raw_abi(operation, symbol)),
    );
    StdlibContractV3 {
        surfaces,
        frontend,
        execution,
        artifact_abis,
    }
}

fn pointer_signature(path: &str) -> Option<Signature> {
    let operation = path.strip_prefix("std.interop.c.pointer.")?;
    let target = || TypeExpr::variable("T");
    let ptr = || TypeExpr::named("CPtr", vec![target()]);
    let mut_ptr = || TypeExpr::named("CMutPtr", vec![target()]);
    let address = |ty| Parameter {
        name: "address".into(),
        ty,
    };
    let field = || Parameter {
        name: "field".into(),
        ty: TypeExpr::primitive(PrimitiveType::String),
    };
    let value = |ty| Parameter {
        name: "value".into(),
        ty,
    };
    let field_type = || TypeExpr::variable("F");
    let operand = |name: &str| Parameter {
        name: name.into(),
        ty: target(),
    };
    let order = |name: &str| Parameter {
        name: name.into(),
        ty: TypeExpr::named("MemoryOrder", vec![]),
    };
    let count = || Parameter {
        name: "count".into(),
        ty: TypeExpr::primitive(PrimitiveType::Int),
    };
    let cast_result =
        |constructor: &str| TypeExpr::named(constructor, vec![TypeExpr::variable("U")]);
    let held = |constructor: &str| {
        TypeExpr::named(
            constructor,
            vec![TypeExpr::named(
                "std.interop.c.pointer.Held",
                vec![target()],
            )],
        )
    };
    let option = |ty| TypeExpr::named("Option", vec![ty]);
    let (parameters, result, effects) = match operation {
        "null" => (vec![], option(ptr()), vec![]),
        "null_mut" => (vec![], option(mut_ptr()), vec![]),
        "as_const" => (vec![address(mut_ptr())], ptr(), vec![]),
        "cast" => (vec![address(ptr())], cast_result("CPtr"), vec![]),
        "cast_mut" => (vec![address(mut_ptr())], cast_result("CMutPtr"), vec![]),
        "offset" => (vec![address(ptr()), count()], ptr(), vec!["unsafe".into()]),
        "offset_mut" => (
            vec![address(mut_ptr()), count()],
            mut_ptr(),
            vec!["unsafe".into()],
        ),
        "is_null" => (
            vec![address(option(ptr()))],
            TypeExpr::primitive(PrimitiveType::Bool),
            vec![],
        ),
        "load_unchecked" => (vec![address(ptr())], target(), vec!["unsafe".into()]),
        "store_unchecked" => (
            vec![address(mut_ptr()), value(target())],
            TypeExpr::primitive(PrimitiveType::Unit),
            vec!["unsafe".into()],
        ),
        "load_field_unchecked" => (
            vec![address(ptr()), field()],
            field_type(),
            vec!["unsafe".into()],
        ),
        "store_field_unchecked" => (
            vec![address(mut_ptr()), field(), value(field_type())],
            TypeExpr::primitive(PrimitiveType::Unit),
            vec!["unsafe".into()],
        ),
        "hold" => (vec![value(target())], held("CMutPtr"), vec!["mem".into()]),
        "read_held" => (vec![address(held("CPtr"))], target(), vec!["unsafe".into()]),
        "take_held" => (
            vec![address(held("CMutPtr"))],
            target(),
            vec!["unsafe".into()],
        ),
        "atomic_load" => (
            vec![address(ptr()), order("order")],
            target(),
            vec!["unsafe".into()],
        ),
        "atomic_store" => (
            vec![address(mut_ptr()), value(target()), order("order")],
            TypeExpr::primitive(PrimitiveType::Unit),
            vec!["unsafe".into()],
        ),
        "atomic_compare_exchange" => (
            vec![
                address(mut_ptr()),
                operand("current"),
                operand("new"),
                order("success"),
                order("failure"),
            ],
            target(),
            vec!["unsafe".into()],
        ),
        "atomic_exchange" | "atomic_fetch_add" | "atomic_fetch_sub" | "atomic_fetch_and"
        | "atomic_fetch_or" | "atomic_fetch_xor" => (
            vec![address(mut_ptr()), value(target()), order("order")],
            target(),
            vec!["unsafe".into()],
        ),
        _ => return None,
    };
    let type_parameters = match operation {
        "load_field_unchecked" | "store_field_unchecked" => &["T", "F"][..],
        "cast" | "cast_mut" => &["T", "U"][..],
        _ => &["T"][..],
    };
    Some(Signature {
        id: format!("c-pointer-v1:{path}"),
        type_parameters: type_parameters
            .iter()
            .map(|name| TypeParameter {
                name: (*name).into(),
                constraints: match operation {
                    "load_unchecked" | "store_unchecked" | "offset" | "offset_mut" => {
                        vec!["CValue".into()]
                    }
                    _ if operation.starts_with("atomic_fetch_") => {
                        vec!["AtomicInteger".into()]
                    }
                    _ if operation.starts_with("atomic_") => vec!["AtomicValue".into()],
                    "read_held" => vec!["HeldValue".into()],
                    _ => vec![],
                },
            })
            .collect(),
        ownership: OwnershipContract {
            parameters: vec![Ownership::Borrowed; parameters.len()],
            result: Ownership::Owned,
        },
        parameters,
        result,
        effects: EffectSet {
            effects,
            open_row: None,
        },
    })
}

fn output_signature(path: &str) -> Option<Signature> {
    let owner = || TypeExpr::named(C_STRING_TYPE, vec![]);
    let count = || TypeExpr::named(reml_mir::c_scalar::C_SIZE_T, vec![]);
    let checked = |value| {
        TypeExpr::named(
            "Result",
            vec![value, TypeExpr::named(C_OUTPUT_ERROR_TYPE, vec![])],
        )
    };
    let mut parameters = Vec::new();
    let result = match path {
        "std.interop.c.memory.with_output" => TypeExpr::primitive(PrimitiveType::Bytes),
        "std.interop.c.string.with_output" => owner(),
        "std.interop.c.string.with_edit" => {
            parameters.push(Parameter {
                name: "value".into(),
                ty: owner(),
            });
            owner()
        }
        _ => return None,
    };
    parameters.push(Parameter {
        name: "capacity".into(),
        ty: count(),
    });
    parameters.push(Parameter {
        name: "f".into(),
        ty: TypeExpr::Function {
            parameters: vec![TypeExpr::named(C_OUTPUT_BUFFER_TYPE, vec![]), count()],
            result: Box::new(checked(count())),
            effects: EffectSet {
                effects: vec![],
                open_row: None,
            },
        },
    });
    Some(Signature {
        id: format!("c-output-v1:{path}"),
        type_parameters: Vec::new(),
        ownership: OwnershipContract {
            parameters: vec![Ownership::Borrowed; parameters.len()],
            result: Ownership::Owned,
        },
        parameters,
        result: checked(result),
        effects: EffectSet {
            effects: vec!["unsafe".into()],
            open_row: None,
        },
    })
}

fn string_signature(path: &str) -> Option<Signature> {
    let name = path.strip_prefix("std.interop.c.string.")?;
    let text = || TypeExpr::primitive(PrimitiveType::String);
    let owner = || TypeExpr::named(C_STRING_TYPE, vec![]);
    let view = || TypeExpr::named(C_STR_VIEW_TYPE, vec![]);
    let callback = || TypeExpr::Function {
        parameters: vec![view()],
        result: Box::new(TypeExpr::variable("T")),
        effects: EffectSet {
            effects: vec![],
            open_row: None,
        },
    };
    let count = || TypeExpr::named(reml_mir::c_scalar::C_SIZE_T, vec![]);
    let (inputs, output) = match name {
        "to_c_string" => (vec![("value", text())], owner()),
        "from_c_string" => (vec![("value", view())], text()),
        "validate_nul_terminated" => (
            vec![("value", view())],
            TypeExpr::primitive(PrimitiveType::Unit),
        ),
        "append" => (vec![("value", owner()), ("suffix", text())], owner()),
        "with_c_string" => (
            vec![("value", text()), ("f", callback())],
            TypeExpr::variable("T"),
        ),
        "with_view" => (
            vec![("value", owner()), ("f", callback())],
            TypeExpr::variable("T"),
        ),
        "with_chars" => (
            vec![
                (
                    "value",
                    TypeExpr::named(
                        "Slice",
                        vec![TypeExpr::named(
                            reml_mir::c_scalar::CIntegerType::Char.mir_token(),
                            vec![],
                        )],
                    ),
                ),
                ("initialized", count()),
                ("f", callback()),
            ],
            TypeExpr::variable("T"),
        ),
        "with_raw_view" => (
            vec![
                (
                    "value",
                    TypeExpr::named("Ptr", vec![TypeExpr::named("u8", vec![])]),
                ),
                ("initialized", count()),
                ("f", callback()),
            ],
            TypeExpr::variable("T"),
        ),
        _ => return None,
    };
    let type_parameters = if name.starts_with("with_") {
        vec![TypeParameter {
            name: "T".into(),
            constraints: vec![],
        }]
    } else {
        vec![]
    };
    Some(Signature {
        id: format!("c-string-v1:{path}"),
        type_parameters,
        ownership: OwnershipContract {
            parameters: vec![Ownership::Borrowed; inputs.len()],
            result: Ownership::Owned,
        },
        parameters: inputs
            .into_iter()
            .map(|(name, ty)| Parameter {
                name: name.into(),
                ty,
            })
            .collect(),
        result: TypeExpr::named(
            "Result",
            vec![output, TypeExpr::named(C_STRING_ERROR_TYPE, vec![])],
        ),
        effects: EffectSet {
            effects: if name == "with_raw_view" {
                vec!["unsafe".into()]
            } else {
                vec![]
            },
            open_row: None,
        },
    })
}

fn p31_signature(path: &str) -> Option<Signature> {
    let named = |name: &str| TypeExpr::named(name, vec![]);
    let result = |ok| TypeExpr::named("Result", vec![ok, named("FfiError")]);
    let unsafe_result = |ok| TypeExpr::named("Result", vec![ok, named("UnsafeError")]);
    let ptr = |inner| TypeExpr::named("Ptr", vec![inner]);
    let non_null_ptr = |inner| TypeExpr::named("NonNullPtr", vec![inner]);
    let span = |inner| TypeExpr::named("Span", vec![inner]);
    let parameter = |name: &str, ty| Parameter {
        name: name.into(),
        ty,
    };
    let float_function = |name| {
        TypeExpr::named(
            name,
            vec![
                TypeExpr::primitive(PrimitiveType::Float),
                TypeExpr::primitive(PrimitiveType::Float),
            ],
        )
    };
    let foreign_function = || float_function("std.interop.ffi.ForeignFunction");
    let (parameters, result, effects, ownership, result_ownership) = match path {
        "std.interop.c.bind_library" => (
            vec![parameter("name", named("Str"))],
            result(named("LibraryHandle")),
            vec!["ffi", "unsafe"],
            vec![Ownership::Borrowed],
            Ownership::Owned,
        ),
        "std.interop.c.get_function" => (
            vec![
                parameter("library", named("LibraryHandle")),
                parameter("name", named("Str")),
                parameter("signature", named("FfiFnSig")),
            ],
            result(named("ForeignFunction")),
            vec!["ffi", "unsafe"],
            vec![Ownership::Borrowed; 3],
            Ownership::Owned,
        ),
        "std.interop.c.call_ffi" => (
            vec![
                parameter("function", named("ForeignFunction")),
                parameter("args", named("FfiArgs")),
            ],
            result(named("FfiValue")),
            vec!["ffi", "unsafe"],
            vec![Ownership::Borrowed; 2],
            Ownership::Owned,
        ),
        "std.interop.c.call_with_capability" => (
            vec![
                parameter("cap", named("FfiCapability")),
                parameter("function", named("ForeignFunction")),
                parameter("args", named("FfiArgs")),
            ],
            result(named("FfiValue")),
            vec!["ffi", "unsafe", "security", "audit"],
            vec![Ownership::Borrowed; 3],
            Ownership::Owned,
        ),
        "std.interop.c.dsl.bind_library" => (
            vec![parameter("name", named("Str"))],
            result(named("FfiLibrary")),
            vec!["ffi", "unsafe"],
            vec![Ownership::Borrowed],
            Ownership::Owned,
        ),
        "std.interop.c.dsl.const_ptr" | "std.interop.c.dsl.ptr" => (
            vec![parameter("inner", named("FfiType"))],
            named("FfiType"),
            Vec::new(),
            vec![Ownership::Borrowed],
            Ownership::Owned,
        ),
        "std.interop.c.dsl.double" | "std.interop.c.dsl.void" => (
            Vec::new(),
            named("FfiType"),
            Vec::new(),
            Vec::new(),
            Ownership::Owned,
        ),
        "std.interop.c.dsl.fn_sig" => (
            vec![
                parameter("params", TypeExpr::named("List", vec![named("FfiType")])),
                parameter("returns", named("FfiType")),
                parameter("variadic", TypeExpr::primitive(PrimitiveType::Bool)),
            ],
            named("FfiFnSig"),
            Vec::new(),
            vec![Ownership::Borrowed, Ownership::Borrowed, Ownership::Copy],
            Ownership::Owned,
        ),
        "std.interop.c.dsl.wrap" => (
            vec![
                parameter("raw", foreign_function()),
                parameter("spec", named("FfiWrapSpec")),
            ],
            result(foreign_function()),
            vec!["ffi", "unsafe"],
            vec![Ownership::Borrowed; 2],
            Ownership::Owned,
        ),
        "std.interop.c.dsl.ffi_library.bind_fn" => (
            vec![
                parameter("library", named("FfiLibrary")),
                parameter("symbol", named("Str")),
                parameter("signature", named("FfiFnSig")),
            ],
            result(foreign_function()),
            vec!["ffi", "unsafe"],
            vec![Ownership::Borrowed; 3],
            Ownership::Owned,
        ),
        "std.interop.c.dsl.bind_verified" => (
            vec![
                parameter("name", named("Str")),
                parameter("signature", named("FfiFnSig")),
            ],
            result(float_function("std.interop.ffi.VerifiedForeignFunction")),
            vec!["ffi"],
            vec![Ownership::Borrowed; 2],
            Ownership::Owned,
        ),
        "std.interop.c.raw.addr_of" => (
            vec![parameter("value", TypeExpr::variable("T"))],
            ptr(TypeExpr::variable("T")),
            vec!["unsafe"],
            vec![Ownership::Borrowed],
            Ownership::Copy,
        ),
        "std.interop.c.raw.bounds_check" => (
            vec![
                parameter("ptr", ptr(named("u8"))),
                parameter("offset", named("MemoryOffset")),
                parameter(
                    "bounds",
                    TypeExpr::Tuple {
                        elements: vec![named("MemorySize"), named("MemorySize")],
                    },
                ),
            ],
            unsafe_result(TypeExpr::primitive(PrimitiveType::Unit)),
            vec!["unsafe"],
            vec![Ownership::Copy; 3],
            Ownership::Owned,
        ),
        "std.interop.c.raw.check_alignment" => (
            vec![parameter("ptr", ptr(TypeExpr::variable("T")))],
            TypeExpr::primitive(PrimitiveType::Bool),
            vec!["unsafe"],
            vec![Ownership::Copy],
            Ownership::Copy,
        ),
        "std.interop.c.raw.debug_repr" => (
            vec![parameter("ptr", ptr(TypeExpr::variable("T")))],
            named("Str"),
            vec!["unsafe"],
            vec![Ownership::Copy],
            Ownership::Owned,
        ),
        "std.interop.c.raw.require_non_null" => (
            vec![parameter("ptr", ptr(TypeExpr::variable("T")))],
            unsafe_result(non_null_ptr(TypeExpr::variable("T"))),
            vec!["unsafe"],
            vec![Ownership::Copy],
            Ownership::Owned,
        ),
        "std.interop.c.raw.span_from_raw_parts" => (
            vec![
                parameter("ptr", ptr(TypeExpr::variable("T"))),
                parameter("len", named("MemorySize")),
            ],
            unsafe_result(span(TypeExpr::variable("T"))),
            vec!["unsafe"],
            vec![Ownership::Copy; 2],
            Ownership::Owned,
        ),
        "std.interop.c.raw.span_split_at" => (
            vec![
                parameter("span", span(TypeExpr::variable("T"))),
                parameter("index", named("MemorySize")),
            ],
            unsafe_result(TypeExpr::Tuple {
                elements: vec![span(TypeExpr::variable("T")), span(TypeExpr::variable("T"))],
            }),
            vec!["unsafe"],
            vec![Ownership::Copy; 2],
            Ownership::Owned,
        ),
        "std.interop.c.raw.read" | "std.interop.c.raw.read_unaligned" => (
            vec![parameter("ptr", ptr(TypeExpr::variable("T")))],
            unsafe_result(TypeExpr::variable("T")),
            vec!["unsafe"],
            vec![Ownership::Copy],
            Ownership::Owned,
        ),
        "std.interop.c.raw.write" | "std.interop.c.raw.write_unaligned" => (
            vec![
                parameter(
                    "ptr",
                    TypeExpr::named("MutPtr", vec![TypeExpr::variable("T")]),
                ),
                parameter("value", TypeExpr::variable("T")),
            ],
            unsafe_result(TypeExpr::primitive(PrimitiveType::Unit)),
            vec!["unsafe"],
            vec![Ownership::Copy, Ownership::Copy],
            Ownership::Owned,
        ),
        "std.interop.c.raw.copy_to" | "std.interop.c.raw.copy_nonoverlapping" => (
            vec![
                parameter("src", ptr(TypeExpr::variable("T"))),
                parameter(
                    "dst",
                    TypeExpr::named("MutPtr", vec![TypeExpr::variable("T")]),
                ),
                parameter("count", named("MemorySize")),
            ],
            unsafe_result(TypeExpr::primitive(PrimitiveType::Unit)),
            vec!["unsafe"],
            vec![Ownership::Copy; 3],
            Ownership::Owned,
        ),
        "std.interop.c.raw.fill" => (
            vec![
                parameter(
                    "dst",
                    TypeExpr::named("MutPtr", vec![TypeExpr::variable("T")]),
                ),
                parameter("value", TypeExpr::variable("T")),
                parameter("count", named("MemorySize")),
            ],
            unsafe_result(TypeExpr::primitive(PrimitiveType::Unit)),
            vec!["unsafe"],
            vec![Ownership::Copy; 3],
            Ownership::Owned,
        ),
        _ => return None,
    };
    let type_parameters = if matches!(
        path,
        "std.interop.c.raw.addr_of"
            | "std.interop.c.raw.check_alignment"
            | "std.interop.c.raw.debug_repr"
            | "std.interop.c.raw.require_non_null"
            | "std.interop.c.raw.span_from_raw_parts"
            | "std.interop.c.raw.span_split_at"
            | "std.interop.c.raw.read"
            | "std.interop.c.raw.read_unaligned"
            | "std.interop.c.raw.write"
            | "std.interop.c.raw.write_unaligned"
            | "std.interop.c.raw.copy_to"
            | "std.interop.c.raw.copy_nonoverlapping"
            | "std.interop.c.raw.fill"
    ) {
        vec![TypeParameter {
            name: "T".into(),
            constraints: if matches!(
                path,
                "std.interop.c.raw.read"
                    | "std.interop.c.raw.read_unaligned"
                    | "std.interop.c.raw.write"
                    | "std.interop.c.raw.write_unaligned"
                    | "std.interop.c.raw.copy_to"
                    | "std.interop.c.raw.copy_nonoverlapping"
                    | "std.interop.c.raw.fill"
            ) {
                vec!["Copy".into()]
            } else {
                Vec::new()
            },
        }]
    } else {
        Vec::new()
    };
    Some(Signature {
        id: format!("p31-ffi-boundary-v1:{path}"),
        type_parameters,
        ownership: OwnershipContract {
            parameters: ownership,
            result: result_ownership,
        },
        parameters,
        result,
        effects: EffectSet {
            effects: effects.into_iter().map(str::to_string).collect(),
            open_row: None,
        },
    })
}

fn surface(path: &str, lane: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: path.rsplit_once('.').expect("interop path").0.into(),
        catalog_family: "interop".into(),
        subfamily: Some(lane.into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: "libraries/std/interop/reference.md".into(),
    }
}

fn evidence(status: Availability, lane: &str) -> AvailabilityEvidence {
    AvailabilityEvidence {
        status,
        reason: if status == Availability::Supported {
            "current exact native C providerまたはtyped loweringを確認".into()
        } else {
            "canonical execution providerがなくfail-closed".into()
        },
        owner: format!("SIC2-W12-interop-{lane}-FG5"),
        evidence: if status == Availability::Supported {
            vec![match lane {
                "string" => STRING_OWNER,
                "output" => OUTPUT_OWNER,
                "pointer" => "compiler/backend/llvm/src/codegen/c_structs.rs",
                _ => "runtime/native/src/std_interop_c_dsl_exports.c",
            }
            .into()]
        } else {
            Vec::new()
        },
        reopen_condition: "canonical providerとABI evidenceが追加される".into(),
    }
}

fn execution(path: &str, lane: &str, route: Route) -> ExecutionContractV3 {
    let status = if matches!(route, Route::Unsupported) {
        Availability::Unsupported
    } else {
        Availability::Supported
    };
    let route = match route {
        Route::Direct(_) => ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:value:{path}")),
        },
        Route::Custom(id, _) | Route::CustomOnly(id) => ExecutionRouteV3::CustomLlvm {
            id: BuiltinLoweringId(id.into()),
            abi_keys: if matches!(route, Route::CustomOnly(_)) {
                Vec::new()
            } else {
                vec![AbiKey::new(format!("abi:value:{path}"))]
            },
        },
        Route::Unsupported => ExecutionRouteV3::Unsupported {
            reason: "canonical execution providerがない".into(),
            owner: format!("SIC2-W12-interop-{lane}-FG3"),
            reopen_condition: "typed loweringまたは意味互換providerが追加される".into(),
        },
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route,
        availability: AvailabilityContract {
            engines: vec![
                EngineAvailability {
                    engine: Engine::Frontend,
                    availability: evidence(Availability::Supported, lane),
                },
                EngineAvailability {
                    engine: Engine::LlvmAot,
                    availability: evidence(status, lane),
                },
                EngineAvailability {
                    engine: Engine::DirectRuntime,
                    availability: evidence(
                        if matches!(lane, "string" | "output" | "pointer") {
                            Availability::Unsupported
                        } else {
                            status
                        },
                        lane,
                    ),
                },
            ],
            targets: vec![TargetAvailability {
                target: "native".into(),
                availability: evidence(status, lane),
            }],
            required_features: if status == Availability::Supported
                && !matches!(lane, "raw" | "string" | "output" | "pointer")
            {
                vec!["native-dynamic-ffi".into()]
            } else {
                Vec::new()
            },
        },
        evidence_policy: EvidencePolicy {
            fixtures: if lane == "raw" && status == Availability::Supported {
                vec![
                    "runtime/native/tests/test_raw_layout_bundle.c".into(),
                    "tests/examples/runtime_smoke/authoring-interop-raw-handle-guards-smoke.reml"
                        .into(),
                ]
            } else if lane == "string" {
                vec![STRING_TEST.into()]
            } else if lane == "output" {
                vec!["spec/boundaries/cases/ffi/c-output.reml".into()]
            } else if lane == "pointer" {
                vec!["docs/examples/interop/c_linked_list/main.reml".into()]
            } else {
                vec!["runtime/native/tests/test_std_interop_c_dsl.c".into()]
            },
            required_engines: if lane == "raw" && status == Availability::Supported {
                vec![Engine::LlvmAot, Engine::DirectRuntime]
            } else {
                Vec::new()
            },
            owner: format!("SIC2-W12-interop-{lane}-FG5"),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm".into(),
    }
}

#[derive(Clone, Copy)]
enum ParameterKind {
    Ptr,
    I64,
    Bool,
    Str,
    Size,
}

fn parameter(name: &str, kind: ParameterKind) -> AbiParameter {
    AbiParameter {
        name: name.into(),
        ty: match kind {
            ParameterKind::Ptr => AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            ParameterKind::I64 => AbiType::Scalar {
                scalar: AbiScalar::I64,
            },
            ParameterKind::Bool => AbiType::Scalar {
                scalar: AbiScalar::Bool,
            },
            ParameterKind::Str => AbiType::Struct {
                layout_id: "reml_string_t".into(),
            },
            ParameterKind::Size => AbiType::Scalar {
                scalar: AbiScalar::Usize,
            },
        },
        ownership: if matches!(kind, ParameterKind::Ptr) {
            Ownership::Borrowed
        } else {
            Ownership::Copy
        },
    }
}

fn explicit_abi(parameters: Vec<AbiParameter>) -> AbiShape {
    AbiShape::Explicit {
        parameters,
        result: AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
        result_ownership: Ownership::Owned,
        failure: FailureEnvelope::None,
    }
}

fn surface_abi(path: &str, symbol: &str) -> ArtifactAbiContractV3 {
    let scoped_owner = if output_signature(path).is_some() {
        Some((OUTPUT_OWNER, "c-output-v1"))
    } else if path.starts_with("std.interop.c.string.") {
        Some((STRING_OWNER, "c-string-v1"))
    } else {
        None
    };
    let mut parameters = match path {
        "std.interop.c.memory.with_output" | "std.interop.c.string.with_output" => vec![
            parameter("capacity", ParameterKind::Size),
            parameter("f", ParameterKind::Ptr),
        ],
        "std.interop.c.string.with_edit" => vec![
            parameter("value", ParameterKind::Ptr),
            parameter("capacity", ParameterKind::Size),
            parameter("f", ParameterKind::Ptr),
        ],
        "std.interop.c.string.to_c_string" => vec![parameter("value", ParameterKind::Str)],
        "std.interop.c.string.from_c_string" | "std.interop.c.string.validate_nul_terminated" => {
            vec![parameter("value", ParameterKind::Ptr)]
        }
        "std.interop.c.string.append" => vec![
            parameter("value", ParameterKind::Ptr),
            parameter("suffix", ParameterKind::Str),
        ],
        "std.interop.c.string.with_view" => vec![
            parameter("value", ParameterKind::Ptr),
            parameter("f", ParameterKind::Ptr),
        ],
        "std.interop.c.string.with_c_string" => vec![
            parameter("value", ParameterKind::Str),
            parameter("f", ParameterKind::Ptr),
        ],
        "std.interop.c.string.with_chars" | "std.interop.c.string.with_raw_view" => vec![
            parameter("value", ParameterKind::Ptr),
            parameter("initialized", ParameterKind::Size),
            parameter("f", ParameterKind::Ptr),
        ],
        "std.interop.c.bind_library" | "std.interop.c.dsl.bind_library" => {
            vec![parameter("name", ParameterKind::Str)]
        }
        "std.interop.c.dsl.ffi_library.bind_fn" => vec![
            parameter("library", ParameterKind::Ptr),
            parameter("symbol", ParameterKind::Ptr),
            parameter("signature", ParameterKind::Ptr),
        ],
        "std.interop.c.dsl.bind_verified" => vec![
            parameter("name", ParameterKind::Ptr),
            parameter("signature", ParameterKind::Ptr),
        ],
        "std.interop.c.get_function" => vec![
            parameter("library", ParameterKind::Ptr),
            parameter("name", ParameterKind::Str),
            parameter("signature", ParameterKind::Ptr),
        ],
        "std.interop.c.call_ffi" => vec![
            parameter("function", ParameterKind::Ptr),
            parameter("args", ParameterKind::Ptr),
        ],
        "std.interop.c.call_with_capability" => vec![
            parameter("cap", ParameterKind::Ptr),
            parameter("function", ParameterKind::Ptr),
            parameter("args", ParameterKind::Ptr),
        ],
        "std.interop.c.dsl.fn_sig" => vec![
            parameter("params", ParameterKind::Ptr),
            parameter("returns", ParameterKind::Ptr),
            parameter("variadic", ParameterKind::Bool),
        ],
        "std.interop.c.dsl.const_ptr" | "std.interop.c.dsl.ptr" => {
            vec![parameter("inner", ParameterKind::Ptr)]
        }
        "std.interop.c.dsl.wrap" => vec![
            parameter("raw", ParameterKind::Ptr),
            parameter("spec", ParameterKind::Ptr),
        ],
        "std.interop.c.dsl.int" | "std.interop.c.dsl.double" | "std.interop.c.dsl.void" => {
            Vec::new()
        }
        _ => unreachable!(),
    };
    let launch = launch_symbol(path);
    if let Some(guarded) = launch {
        assert_eq!(symbol, guarded);
        parameters.push(launch_parameter());
    }
    let (artifact, strength, source_owner, abi_variant) =
        if let Some((owner, variant)) = scoped_owner {
            (
                ArtifactKind::RustStaticlib,
                ArtifactProviderStrength::StrongRust,
                owner,
                variant,
            )
        } else if launch.is_some() {
            (
                ArtifactKind::RustStaticlib,
                ArtifactProviderStrength::StrongRust,
                NATIVE_FFI_OWNER,
                "std-interop-c-launch-v1",
            )
        } else {
            (
                ArtifactKind::NativeArchive,
                ArtifactProviderStrength::StrongC,
                "runtime/native/src/std_interop_c_dsl_exports.c",
                "std-interop-c-v1",
            )
        };
    ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:value:{path}")),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: explicit_abi(parameters),
        providers: vec![ArtifactProvider {
            artifact,
            target: "native".into(),
            feature_condition: if scoped_owner.is_some() {
                vec![]
            } else {
                vec!["native-dynamic-ffi".into()]
            },
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength,
            abi_variant: abi_variant.into(),
            source_owner: source_owner.into(),
            implementation_hook: None,
        }],
        runtime_owner: scoped_owner
            .map_or("runtime/src/ffi", |(owner, _)| owner)
            .into(),
        native_owner: scoped_owner
            .map_or(
                "runtime/native/src/std_interop_c_dsl_exports.c",
                |(owner, _)| owner,
            )
            .into(),
    }
}

fn dormant_raw_abi(operation: &str, symbol: &str) -> ArtifactAbiContractV3 {
    let parameters = match operation {
        "addr_of" => vec![parameter("value", ParameterKind::I64)],
        "require_non_null" => vec![parameter("ptr", ParameterKind::Ptr)],
        "span_from_raw_parts" | "span_split_at" => vec![
            parameter("value", ParameterKind::Ptr),
            parameter("index", ParameterKind::I64),
        ],
        "bounds_check" => vec![
            parameter("ptr", ParameterKind::Ptr),
            parameter("span_len", ParameterKind::I64),
            parameter("start", ParameterKind::I64),
            parameter("end", ParameterKind::I64),
        ],
        _ => unreachable!(),
    };
    ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:internal:interop.raw.compat.{operation}")),
        owner: AbiOwnerKey::InternalOperation {
            key: InternalOperationKey::new(format!("interop.raw.compat.{operation}")),
        },
        logical_operation: format!("internal.interop.raw.compat.{operation}"),
        calling_convention: CallingConvention::C,
        shape: explicit_abi(parameters),
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::NativeArchive,
            target: "native".into(),
            feature_condition: Vec::new(),
            symbol: symbol.into(),
            role: ProviderRole::Internal,
            strength: ArtifactProviderStrength::WeakC,
            abi_variant: "legacy-raw-unreachable-v1".into(),
            source_owner: "runtime/native/src/std_interop_c_raw_exports.c".into(),
            implementation_hook: None,
        }],
        runtime_owner: "unreachable compatibility ABI; public route is unsupported".into(),
        native_owner: "runtime/native/src/std_interop_c_raw_exports.c".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interop_classifies_value_routes_and_tracks_dormant_raw_providers() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).unwrap();
        assert_eq!(contract.surfaces.len(), 63);
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::DirectNative { .. }))
                .count(),
            23
        );
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::CustomLlvm { .. }))
                .count(),
            38
        );
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::Unsupported { .. }))
                .count(),
            2
        );
        assert_eq!(contract.artifact_abis.len(), 30);
    }

    #[test]
    fn p31_safe_core_declares_signatures_effects_ownership_and_provider_scope() {
        let contract = catalog_contract();
        let expected = [
            (
                "std.interop.c.bind_library",
                1,
                &["ffi", "unsafe"][..],
                false,
            ),
            ("std.interop.c.call_ffi", 2, &["ffi", "unsafe"][..], false),
            (
                "std.interop.c.call_with_capability",
                3,
                &["ffi", "unsafe", "security", "audit"][..],
                false,
            ),
            (
                "std.interop.c.get_function",
                3,
                &["ffi", "unsafe"][..],
                false,
            ),
        ];
        for (path, arity, effects, unsupported) in expected {
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key.0 == format!("value:{path}"))
                .expect("safe core frontend owner");
            let signature = frontend.signature.as_ref().expect("safe core signature");
            assert_eq!(signature.parameters.len(), arity);
            assert_eq!(
                signature.effects.effects,
                effects
                    .iter()
                    .map(|effect| (*effect).to_string())
                    .collect::<Vec<_>>()
            );
            assert_eq!(
                signature.ownership.parameters,
                vec![Ownership::Borrowed; arity]
            );
            assert_eq!(signature.ownership.result, Ownership::Owned);
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key.0 == format!("value:{path}"))
                .expect("safe core execution owner");
            assert_eq!(
                matches!(execution.route, ExecutionRouteV3::Unsupported { .. }),
                unsupported
            );
        }
    }

    #[test]
    fn p31_safe_dsl_declares_signatures_effects_ownership_and_provider_scope() {
        let contract = catalog_contract();
        let expected = [
            (
                "std.interop.c.dsl.bind_library",
                1,
                &["ffi", "unsafe"][..],
                false,
            ),
            ("std.interop.c.dsl.bind_verified", 2, &["ffi"][..], false),
            ("std.interop.c.dsl.const_ptr", 1, &[][..], false),
            ("std.interop.c.dsl.double", 0, &[][..], false),
            ("std.interop.c.dsl.fn_sig", 3, &[][..], false),
            ("std.interop.c.dsl.ptr", 1, &[][..], false),
            ("std.interop.c.dsl.wrap", 2, &["ffi", "unsafe"][..], false),
            (
                "std.interop.c.dsl.ffi_library.bind_fn",
                3,
                &["ffi", "unsafe"][..],
                false,
            ),
        ];
        for (path, arity, effects, unsupported) in expected {
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key.0 == format!("value:{path}"))
                .expect("safe DSL frontend owner");
            let signature = frontend.signature.as_ref().expect("safe DSL signature");
            assert_eq!(signature.parameters.len(), arity, "{path}");
            assert_eq!(
                signature.effects.effects,
                effects
                    .iter()
                    .map(|effect| (*effect).to_string())
                    .collect::<Vec<_>>(),
                "{path}"
            );
            assert_eq!(signature.ownership.parameters.len(), arity, "{path}");
            assert_eq!(signature.ownership.result, Ownership::Owned, "{path}");
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key.0 == format!("value:{path}"))
                .expect("safe DSL execution owner");
            assert_eq!(
                matches!(execution.route, ExecutionRouteV3::Unsupported { .. }),
                unsupported,
                "{path}"
            );
        }
    }

    #[test]
    fn p31_raw_guards_declare_generic_signatures_unsafe_effects_and_nonowning_values() {
        let contract = catalog_contract();
        let expected = [
            ("std.interop.c.raw.addr_of", 1, 1, Ownership::Copy),
            ("std.interop.c.raw.bounds_check", 3, 0, Ownership::Owned),
            ("std.interop.c.raw.check_alignment", 1, 1, Ownership::Copy),
            ("std.interop.c.raw.debug_repr", 1, 1, Ownership::Owned),
            ("std.interop.c.raw.require_non_null", 1, 1, Ownership::Owned),
            (
                "std.interop.c.raw.span_from_raw_parts",
                2,
                1,
                Ownership::Owned,
            ),
            ("std.interop.c.raw.span_split_at", 2, 1, Ownership::Owned),
        ];
        for (path, arity, type_parameter_count, result_ownership) in expected {
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key.0 == format!("value:{path}"))
                .expect("raw guard frontend owner");
            let signature = frontend.signature.as_ref().expect("raw guard signature");
            assert_eq!(signature.parameters.len(), arity, "{path}");
            assert_eq!(
                signature.type_parameters.len(),
                type_parameter_count,
                "{path}"
            );
            assert_eq!(signature.effects.effects, vec!["unsafe"], "{path}");
            assert_eq!(signature.ownership.parameters.len(), arity, "{path}");
            assert_eq!(signature.ownership.result, result_ownership, "{path}");
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key.0 == format!("value:{path}"))
                .expect("raw guard execution owner");
            if matches!(
                path,
                "std.interop.c.raw.addr_of"
                    | "std.interop.c.raw.bounds_check"
                    | "std.interop.c.raw.check_alignment"
                    | "std.interop.c.raw.debug_repr"
                    | "std.interop.c.raw.require_non_null"
            ) {
                assert!(
                    matches!(execution.route, ExecutionRouteV3::CustomLlvm { .. }),
                    "{path}"
                );
            } else {
                assert!(
                    matches!(execution.route, ExecutionRouteV3::Unsupported { .. }),
                    "{path}"
                );
            }
        }

        let addr_of = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.0 == "value:std.interop.c.raw.addr_of")
            .and_then(|entry| entry.signature.as_ref())
            .expect("addr_of signature");
        assert_eq!(addr_of.ownership.parameters, vec![Ownership::Borrowed]);
        for path in [
            "std.interop.c.raw.check_alignment",
            "std.interop.c.raw.debug_repr",
            "std.interop.c.raw.require_non_null",
            "std.interop.c.raw.span_from_raw_parts",
            "std.interop.c.raw.span_split_at",
        ] {
            let signature = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key.0 == format!("value:{path}"))
                .and_then(|entry| entry.signature.as_ref())
                .expect("raw nonowning signature");
            assert!(
                signature
                    .ownership
                    .parameters
                    .iter()
                    .all(|ownership| *ownership == Ownership::Copy),
                "{path}"
            );
        }
    }

    #[test]
    fn p31_raw_memory_declares_copy_constraints_unsafe_effects_and_owned_values() {
        let contract = catalog_contract();
        for (path, arity, copy_required) in [
            ("std.interop.c.raw.read_unaligned", 1, true),
            ("std.interop.c.raw.write", 2, true),
            ("std.interop.c.raw.write_unaligned", 2, true),
            ("std.interop.c.raw.copy_to", 3, true),
            ("std.interop.c.raw.copy_nonoverlapping", 3, true),
            ("std.interop.c.raw.fill", 3, true),
        ] {
            let signature = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key.0 == format!("value:{path}"))
                .and_then(|entry| entry.signature.as_ref())
                .expect("raw memory signature");
            assert_eq!(signature.parameters.len(), arity, "{path}");
            assert_eq!(signature.effects.effects, vec!["unsafe"], "{path}");
            assert_eq!(signature.type_parameters.len(), 1, "{path}");
            assert_eq!(
                signature.type_parameters[0].constraints == ["Copy"],
                copy_required,
                "{path}"
            );
            assert_eq!(signature.ownership.result, Ownership::Owned, "{path}");
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key.0 == format!("value:{path}"))
                .expect("raw memory execution owner");
            if matches!(
                path,
                "std.interop.c.raw.read_unaligned"
                    | "std.interop.c.raw.write"
                    | "std.interop.c.raw.write_unaligned"
                    | "std.interop.c.raw.copy_to"
                    | "std.interop.c.raw.copy_nonoverlapping"
                    | "std.interop.c.raw.fill"
            ) {
                assert!(
                    matches!(execution.route, ExecutionRouteV3::CustomLlvm { .. }),
                    "{path}"
                );
            } else {
                assert!(
                    matches!(execution.route, ExecutionRouteV3::Unsupported { .. }),
                    "{path}"
                );
            }
        }
        let read_execution = contract
            .execution
            .iter()
            .find(|entry| entry.surface_key.0 == "value:std.interop.c.raw.read")
            .expect("aligned raw read execution owner");
        assert!(matches!(
            read_execution.route,
            ExecutionRouteV3::CustomLlvm { .. }
        ));
        let write = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.0 == "value:std.interop.c.raw.write")
            .and_then(|entry| entry.signature.as_ref())
            .expect("write signature");
        assert_eq!(
            write.ownership.parameters,
            [Ownership::Copy, Ownership::Copy]
        );
    }
}
