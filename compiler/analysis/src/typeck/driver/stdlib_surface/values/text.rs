//! Registers text, string, character, regex, template, Unicode, and byte sequence value bindings.

use super::*;

pub(in super::super::super) fn apply_text_base(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let str_ty = Type::builtin(BuiltinType::Str);
    let bytes_ty = Type::builtin(BuiltinType::Bytes);
    let int_ty = Type::builtin(BuiltinType::Int);
    let bool_ty = Type::builtin(BuiltinType::Bool);
    let char_ty = Type::builtin(BuiltinType::Char);
    let list_of = |ty| Type::app("List", vec![ty]);
    let iter_of = |ty| Type::app("Iter", vec![ty]);
    let unicode_error_ty = Type::app("UnicodeError", Vec::new());

    for (owner, parameters, result) in [
        ("std.text.len", vec![str_ty.clone()], int_ty.clone()),
        ("std.text.empty", Vec::new(), str_ty.clone()),
        ("std.text.is_empty", vec![str_ty.clone()], bool_ty.clone()),
        (
            "std.text.split",
            vec![str_ty.clone(), str_ty.clone()],
            iter_of(str_ty.clone()),
        ),
        (
            "std.text.split_once",
            vec![str_ty.clone(), str_ty.clone()],
            Type::app(
                "Option",
                vec![Type::app("Tuple", vec![str_ty.clone(), str_ty.clone()])],
            ),
        ),
        (
            "std.text.lines",
            vec![str_ty.clone()],
            iter_of(str_ty.clone()),
        ),
        (
            "std.text.join",
            vec![iter_of(str_ty.clone()), str_ty.clone()],
            Type::app("Result", vec![str_ty.clone(), unicode_error_ty.clone()]),
        ),
        (
            "std.text.split_whitespace",
            vec![str_ty.clone()],
            list_of(str_ty.clone()),
        ),
        (
            "std.text.string.split",
            vec![str_ty.clone(), str_ty.clone()],
            list_of(str_ty.clone()),
        ),
        (
            "std.text.append",
            vec![str_ty.clone(), str_ty.clone()],
            str_ty.clone(),
        ),
        (
            "std.text.starts_with",
            vec![str_ty.clone(), str_ty.clone()],
            bool_ty.clone(),
        ),
        (
            "std.text.contains",
            vec![str_ty.clone(), str_ty.clone()],
            bool_ty.clone(),
        ),
        (
            "std.text.ends_with",
            vec![str_ty.clone(), str_ty.clone()],
            bool_ty.clone(),
        ),
        (
            "std.text.find",
            vec![str_ty.clone(), Type::app("TextPattern", Vec::new())],
            Type::app("Option", vec![int_ty.clone()]),
        ),
        (
            "std.text.char_at",
            vec![str_ty.clone(), int_ty.clone()],
            char_ty.clone(),
        ),
        ("std.text.byte_len", vec![str_ty.clone()], int_ty.clone()),
        (
            "std.text.display_width",
            vec![str_ty.clone()],
            int_ty.clone(),
        ),
        ("std.text.from_char", vec![char_ty.clone()], str_ty.clone()),
        ("std.text.from_int", vec![int_ty.clone()], str_ty.clone()),
        (
            "std.text.convert.format_bool",
            vec![bool_ty.clone()],
            str_ty.clone(),
        ),
        (
            "std.text.convert.format_float",
            vec![Type::builtin(BuiltinType::Float)],
            str_ty.clone(),
        ),
        (
            "std.text.convert.format_int",
            vec![int_ty.clone()],
            str_ty.clone(),
        ),
        (
            "std.text.convert.parse_bool",
            vec![str_ty.clone()],
            Type::app(
                "Result",
                vec![bool_ty.clone(), Type::app("ParseError", Vec::new())],
            ),
        ),
        (
            "std.text.convert.parse_finite_float",
            vec![str_ty.clone()],
            Type::app(
                "Result",
                vec![
                    Type::builtin(BuiltinType::Float),
                    Type::app("ParseError", Vec::new()),
                ],
            ),
        ),
        (
            "std.text.convert.parse_float",
            vec![str_ty.clone()],
            Type::app(
                "Result",
                vec![
                    Type::builtin(BuiltinType::Float),
                    Type::app("ParseError", Vec::new()),
                ],
            ),
        ),
        (
            "std.text.convert.parse_int",
            vec![str_ty.clone()],
            Type::app(
                "Result",
                vec![int_ty.clone(), Type::app("ParseError", Vec::new())],
            ),
        ),
        (
            "std.text.string.slice_by_scalar",
            vec![str_ty.clone(), int_ty.clone(), int_ty.clone()],
            str_ty.clone(),
        ),
        (
            "std.text.string.all",
            vec![
                str_ty.clone(),
                Type::arrow(vec![char_ty.clone()], bool_ty.clone()),
            ],
            bool_ty.clone(),
        ),
        (
            "std.text.string.char_len",
            vec![str_ty.clone()],
            int_ty.clone(),
        ),
        (
            "std.text.string.char_at",
            vec![str_ty.clone(), int_ty.clone()],
            char_ty,
        ),
        (
            "std.text.string.slice_from_scalar",
            vec![str_ty.clone(), int_ty.clone()],
            str_ty.clone(),
        ),
        (
            "std.text.string.chars",
            vec![str_ty.clone()],
            list_of(Type::builtin(BuiltinType::Char)),
        ),
        (
            "std.text.unicode.chars",
            vec![str_ty.clone()],
            iter_of(Type::builtin(BuiltinType::Char)),
        ),
        (
            "std.text.unicode.graphemes",
            vec![str_ty.clone()],
            iter_of(str_ty.clone()),
        ),
        (
            "std.text.utf8.decode",
            vec![bytes_ty.clone()],
            Type::app("Result", vec![str_ty.clone(), unicode_error_ty.clone()]),
        ),
        (
            "std.text.utf8.decode_lossy",
            vec![bytes_ty.clone()],
            str_ty.clone(),
        ),
        (
            "std.text.utf8.decoder",
            vec![Type::app("DecodeLimits", Vec::new())],
            Type::app("Utf8Decoder", Vec::new()),
        ),
        (
            "std.text.utf8.decoder_lossy",
            vec![Type::app("DecodeLimits", Vec::new())],
            Type::app("Utf8Decoder", Vec::new()),
        ),
        ("std.text.utf8.encode", vec![str_ty.clone()], bytes_ty),
        (
            "std.text.utf8.feed",
            vec![
                Type::app("Utf8Decoder", Vec::new()),
                Type::builtin(BuiltinType::Bytes),
            ],
            Type::app("Result", vec![str_ty.clone(), unicode_error_ty.clone()]),
        ),
        (
            "std.text.utf8.finish",
            vec![Type::app("Utf8Decoder", Vec::new())],
            Type::app("Result", vec![str_ty.clone(), unicode_error_ty]),
        ),
        ("std.text.string.trim", vec![str_ty.clone()], str_ty.clone()),
        ("std.text.trim", vec![str_ty.clone()], str_ty.clone()),
        (
            "std.text.string.is_empty",
            vec![str_ty.clone()],
            bool_ty.clone(),
        ),
        (
            "std.text.string.repeat",
            vec![str_ty.clone(), int_ty],
            str_ty.clone(),
        ),
        (
            "std.text.string.to_lowercase",
            vec![str_ty.clone()],
            str_ty.clone(),
        ),
        ("std.text.string.to_uppercase", vec![str_ty.clone()], str_ty),
    ] {
        let ty = Type::arrow(parameters, result);
        if reml_contracts::stdlib::v3::text_value_can_panic(owner) {
            registry.register_poly_with_effects(owner, Vec::new(), ty, ["panic"])?;
        } else {
            registry.register_poly(owner, Vec::new(), ty)?;
        }
    }
    Ok(())
}

pub(in super::super::super) fn apply_text_char_slicing(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let str_ty = Type::builtin(BuiltinType::Str);
    let int_ty = Type::builtin(BuiltinType::Int);
    let bool_ty = Type::builtin(BuiltinType::Bool);
    let char_ty = Type::builtin(BuiltinType::Char);
    let unicode_error_ty = Type::app("UnicodeError", Vec::new());

    for owner in [
        "std.text.char.is_digit",
        "std.text.char.is_alphanumeric",
        "std.text.char.is_whitespace",
        "std.text.char.is_alphabetic",
        "std.text.char.is_numeric",
        "std.text.char.is_punctuation",
        "std.text.char.is_symbol",
        "std.text.char.is_xid_start",
        "std.text.char.is_xid_continue",
    ] {
        registry.register_poly(
            owner,
            Vec::new(),
            Type::arrow(vec![char_ty.clone()], bool_ty.clone()),
        )?;
    }
    registry.register_poly(
        "std.text.char.utf8_len",
        Vec::new(),
        Type::arrow(vec![char_ty], int_ty.clone()),
    )?;
    registry.register_poly_with_effects(
        "std.text.replace",
        Vec::new(),
        Type::arrow(
            vec![
                str_ty.clone(),
                Type::app("TextPattern", Vec::new()),
                str_ty.clone(),
            ],
            Type::app("Result", vec![str_ty, unicode_error_ty]),
        ),
        ["mem", "unicode"],
    )
}

pub(in super::super::super) fn apply_text_extensions(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let unit = Type::builtin(BuiltinType::Unit);
    let str_ty = Type::builtin(BuiltinType::Str);
    let bool_ty = Type::builtin(BuiltinType::Bool);
    let int_ty = Type::builtin(BuiltinType::Int);
    let diagnostic_ty = Type::app("Diagnostic", Vec::new());
    let regex_handle_ty = Type::app("RegexHandle", Vec::new());
    let regex_options_ty = Type::app("RegexOptions", Vec::new());
    let regex_run_mode_ty = Type::app("RegexRunMode", Vec::new());
    let regex_error_ty = Type::app("RegexError", Vec::new());
    let template_registry_ty = Type::app("TemplateFilterRegistry", Vec::new());
    let template_program_ty = Type::app("TemplateProgram", Vec::new());
    let template_error_ty = Type::app("TemplateError", Vec::new());
    let result_of = |ok, err| Type::app("Result", vec![ok, err]);

    registry.register_poly(
        "std.text.regex.compile",
        Vec::new(),
        Type::arrow(
            vec![str_ty.clone(), regex_options_ty.clone()],
            result_of(regex_handle_ty.clone(), regex_error_ty.clone()),
        ),
    )?;
    registry.register_poly(
        "std.text.regex.run",
        Vec::new(),
        Type::arrow(
            vec![
                regex_handle_ty.clone(),
                str_ty.clone(),
                regex_run_mode_ty.clone(),
            ],
            Type::app("RegexMatch", Vec::new()),
        ),
    )?;
    registry.register_poly(
        "std.text.regex.is_match",
        Vec::new(),
        Type::arrow(vec![regex_handle_ty, str_ty.clone()], bool_ty.clone()),
    )?;
    registry.register_poly(
        "std.text.regex.to_diagnostic",
        Vec::new(),
        Type::arrow(vec![regex_error_ty], diagnostic_ty.clone()),
    )?;
    registry.register_poly(
        "std.text.regex.options.default",
        Vec::new(),
        Type::arrow(Vec::new(), regex_options_ty),
    )?;
    registry.register_poly(
        "std.text.regex.run_mode.default",
        Vec::new(),
        Type::arrow(Vec::new(), regex_run_mode_ty),
    )?;

    registry.register_poly(
        "std.text.template.compile",
        Vec::new(),
        Type::arrow(
            vec![str_ty.clone(), template_registry_ty.clone()],
            result_of(template_program_ty.clone(), template_error_ty.clone()),
        ),
    )?;
    registry.register_poly(
        "std.text.template.render_to_string",
        Vec::new(),
        Type::arrow(
            vec![
                template_program_ty,
                Type::app("Map", vec![str_ty.clone(), str_ty.clone()]),
            ],
            result_of(str_ty.clone(), template_error_ty.clone()),
        ),
    )?;
    registry.register_poly(
        "std.text.template.to_diagnostic",
        Vec::new(),
        Type::arrow(vec![template_error_ty], diagnostic_ty),
    )?;
    registry.register_poly(
        "std.text.template.filter_registry.empty",
        Vec::new(),
        Type::arrow(Vec::new(), template_registry_ty),
    )?;

    let text_builder_ty = Type::app("TextBuilder", Vec::new());
    registry.register_poly(
        "std.text.builder.new",
        Vec::new(),
        Type::arrow(Vec::new(), text_builder_ty.clone()),
    )?;
    registry.register_poly(
        "std.text.builder.push_str",
        Vec::new(),
        Type::arrow(vec![Type::reference(text_builder_ty.clone(), true), str_ty.clone()], unit),
    )?;
    registry.register_poly(
        "std.text.builder.finish",
        Vec::new(),
        Type::arrow(vec![text_builder_ty], str_ty.clone()),
    )?;

    registry.register_poly(
        "std.text.unicode.eq_bytes",
        Vec::new(),
        Type::arrow(vec![str_ty.clone(), str_ty.clone()], bool_ty.clone()),
    )?;
    registry.register_poly_with_effects(
        "std.text.unicode.eq_canonical",
        Vec::new(),
        Type::arrow(vec![str_ty.clone(), str_ty.clone()], bool_ty.clone()),
        ["mem", "unicode"],
    )?;
    registry.register_poly(
        "std.text.unicode.eq_codepoint",
        Vec::new(),
        Type::arrow(vec![str_ty.clone(), str_ty.clone()], bool_ty),
    )?;
    registry.register_poly_with_effects(
        "std.text.unicode.find_canonical",
        Vec::new(),
        Type::arrow(
            vec![str_ty.clone(), str_ty.clone()],
            Type::app(
                "Option",
                vec![Type::app("Tuple", vec![int_ty.clone(), int_ty])],
            ),
        ),
        ["mem", "unicode"],
    )?;
    registry.register_poly_with_effects(
        "std.text.unicode.to_casefold",
        Vec::new(),
        Type::arrow(
            vec![str_ty.clone()],
            result_of(str_ty, Type::app("UnicodeError", Vec::new())),
        ),
        ["mem", "unicode"],
    )
}

pub(in super::super::super) fn apply_text_bytes(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let bytes_ty = Type::builtin(BuiltinType::Bytes);
    let int_ty = Type::builtin(BuiltinType::Int);
    let unicode_error_ty = Type::app("UnicodeError", Vec::new());
    registry.register_poly_with_effects(
        "std.text.bytes.slice_by_byte",
        Vec::new(),
        Type::arrow(
            vec![bytes_ty.clone(), int_ty.clone(), int_ty.clone()],
            Type::app("Result", vec![bytes_ty.clone(), unicode_error_ty.clone()]),
        ),
        ["mem"],
    )?;
    registry.register_poly_with_effects(
        "std.text.bytes.from_list",
        Vec::new(),
        Type::arrow(
            vec![Type::app("List", vec![int_ty])],
            Type::app("Result", vec![bytes_ty, unicode_error_ty]),
        ),
        ["mem"],
    )
}
