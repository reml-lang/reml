//! Registers value bindings for `std.interop.c`.

use super::*;
use reml_mir::c_scalar::{C_CALLBACK_BIND, C_CALLBACK_FREE, C_CALLBACK_HANDLE};

pub(in super::super::super) fn apply_std_interop_c(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let str_ty = Type::builtin(BuiltinType::Str);
    let bool_ty = Type::builtin(BuiltinType::Bool);
    let library_handle = Type::app("LibraryHandle", Vec::new());
    let foreign_function = Type::app("ForeignFunction", Vec::new());
    let args = Type::app("FfiArgs", Vec::new());
    let value = Type::app("FfiValue", Vec::new());
    let error = Type::app("FfiError", Vec::new());
    let ffi_type = Type::app("FfiType", Vec::new());
    let fn_sig = Type::app("FfiFnSig", Vec::new());
    let library = Type::app("FfiLibrary", Vec::new());
    let result_of = |ok, err| Type::app("Result", vec![ok, err]);
    let f64_function = |name| Type::app(name, vec![Type::builtin(BuiltinType::Float); 2]);
    let typed_function = f64_function("std.interop.ffi.ForeignFunction");

    // Derive the handle type for bind_fn_ptr from the function type's arity.
    let callback = registry.next_type_var();
    let callback_args = registry.next_type_var();
    let callback_return = registry.next_type_var();
    let callback_handle = Type::app(
        C_CALLBACK_HANDLE,
        vec![Type::var(callback_args), Type::var(callback_return)],
    );
    registry.register_poly_with_effects(
        C_CALLBACK_BIND,
        vec![callback, callback_args, callback_return],
        Type::arrow(
            vec![
                Type::var(callback),
                fn_sig.clone(),
                Type::var(callback_return),
            ],
            result_of(callback_handle.clone(), error.clone()),
        ),
        ["ffi", "unsafe"],
    )?;
    registry.register_poly_with_effects(
        C_CALLBACK_FREE,
        vec![callback_args, callback_return],
        Type::arrow(
            vec![callback_handle],
            result_of(Type::builtin(BuiltinType::Unit), error.clone()),
        ),
        ["ffi", "unsafe"],
    )?;

    registry.register_poly_with_effects(
        "std.interop.c.bind_library",
        Vec::new(),
        Type::arrow(
            vec![str_ty.clone()],
            result_of(library_handle.clone(), error.clone()),
        ),
        ["ffi", "unsafe"],
    )?;
    registry.register_poly_with_effects(
        "std.interop.c.get_function",
        Vec::new(),
        Type::arrow(
            vec![library_handle, str_ty.clone(), fn_sig.clone()],
            result_of(foreign_function.clone(), error.clone()),
        ),
        ["ffi", "unsafe"],
    )?;
    registry.register_poly_with_effects(
        "std.interop.c.call_ffi",
        Vec::new(),
        Type::arrow(
            vec![foreign_function.clone(), args.clone()],
            result_of(value.clone(), error.clone()),
        ),
        ["ffi", "unsafe"],
    )?;
    registry.register_poly_with_effects(
        "std.interop.c.call_with_capability",
        Vec::new(),
        Type::arrow(
            vec![
                Type::app("FfiCapability", Vec::new()),
                foreign_function,
                args,
            ],
            result_of(value, error.clone()),
        ),
        ["ffi", "unsafe", "security", "audit"],
    )?;
    registry.register_poly_with_effects(
        "std.interop.c.dsl.bind_library",
        Vec::new(),
        Type::arrow(
            vec![str_ty.clone()],
            result_of(library.clone(), error.clone()),
        ),
        ["ffi", "unsafe"],
    )?;
    registry.register_poly_with_effects(
        "std.interop.c.dsl.bind_verified",
        Vec::new(),
        Type::arrow(
            vec![str_ty.clone(), fn_sig.clone()],
            result_of(
                f64_function("std.interop.ffi.VerifiedForeignFunction"),
                error.clone(),
            ),
        ),
        ["ffi"],
    )?;
    registry.register_poly(
        "std.interop.c.dsl.fn_sig",
        Vec::new(),
        Type::arrow(
            vec![
                Type::app("List", vec![ffi_type.clone()]),
                ffi_type.clone(),
                bool_ty,
            ],
            fn_sig.clone(),
        ),
    )?;
    registry.register_poly_with_effects(
        "std.interop.c.dsl.wrap",
        Vec::new(),
        Type::arrow(
            vec![typed_function.clone(), Type::app("FfiWrapSpec", Vec::new())],
            result_of(typed_function.clone(), error.clone()),
        ),
        ["ffi", "unsafe"],
    )?;
    registry.register_poly(
        "std.interop.c.dsl.ptr",
        Vec::new(),
        Type::arrow(vec![ffi_type.clone()], ffi_type.clone()),
    )?;
    registry.register_poly(
        "std.interop.c.dsl.const_ptr",
        Vec::new(),
        Type::arrow(vec![ffi_type.clone()], ffi_type.clone()),
    )?;
    registry.register_poly("std.interop.c.dsl.int", Vec::new(), ffi_type.clone())?;
    registry.register_poly("std.interop.c.dsl.void", Vec::new(), ffi_type.clone())?;
    registry.register_poly("std.interop.c.dsl.double", Vec::new(), ffi_type)?;
    let canonical = "std.interop.c.dsl.ffi_library.bind_fn";
    let ty = Type::arrow(
        vec![library, str_ty, fn_sig],
        result_of(typed_function, error),
    );
    registry.register_poly_with_effects(canonical, Vec::new(), ty.clone(), ["ffi", "unsafe"])?;
    registry.register_poly_public_alias_with_effects(
        "std.interop.c.dsl.FfiLibrary.bind_fn",
        canonical,
        Vec::new(),
        ty,
        ["ffi", "unsafe"],
    )
}
