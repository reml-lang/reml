//! Registers value bindings for the `std.encode` family.

use super::*;

pub(in super::super::super) fn apply_std_encode_codecs(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let str_ty = Type::builtin(BuiltinType::Str);
    let bytes_ty = Type::builtin(BuiltinType::Bytes);
    let base64_options = Type::app("Base64Options", Vec::new());
    let letter_case = Type::app("LetterCase", Vec::new());
    let json_decode_options = Type::app("JsonDecodeOptions", Vec::new());
    let json_limits = Type::app("JsonLimits", Vec::new());
    let json_write_options = Type::app("JsonWriteOptions", Vec::new());
    let result_of = |ok, error| Type::app("Result", vec![ok, error]);

    registry.register(
        "std.encode.base64.decode",
        Scheme::simple(Type::arrow(
            vec![str_ty.clone(), base64_options.clone()],
            result_of(bytes_ty.clone(), Type::app("DecodeError", Vec::new())),
        )),
    )?;
    registry.register(
        "std.encode.base64.encode",
        Scheme::simple(Type::arrow(vec![bytes_ty, base64_options], str_ty.clone())),
    )?;

    registry.register(
        "std.encode.hex.decode",
        Scheme::simple(Type::arrow(
            vec![str_ty.clone()],
            result_of(
                Type::builtin(BuiltinType::Bytes),
                Type::app("DecodeError", Vec::new()),
            ),
        )),
    )?;
    registry.register(
        "std.encode.hex.encode",
        Scheme::simple(Type::arrow(
            vec![Type::builtin(BuiltinType::Bytes), letter_case],
            str_ty.clone(),
        )),
    )?;
    let json = Type::app("Json", Vec::new());
    let decode_error = Type::app("DecodeError", Vec::new());
    let encode_error = Type::app("EncodeError", Vec::new());
    for (name, parameters, result) in [
        (
            "std.encode.json.decode",
            vec![str_ty.clone(), json_decode_options.clone()],
            result_of(json.clone(), decode_error.clone()),
        ),
        (
            "std.encode.json.decoder",
            vec![json_decode_options.clone()],
            Type::app("JsonDecoder", vec![json.clone()]),
        ),
        (
            "std.encode.json.encode",
            vec![json.clone(), json_write_options.clone()],
            result_of(str_ty.clone(), encode_error.clone()),
        ),
        (
            "std.encode.json.encoder",
            vec![json_write_options.clone()],
            Type::app("JsonEncoder", vec![json.clone()]),
        ),
        (
            "std.encode.json.parse",
            vec![str_ty, json_limits],
            result_of(json.clone(), decode_error.clone()),
        ),
    ] {
        registry.register(name, Scheme::simple(Type::arrow(parameters, result)))?;
    }
    Ok(())
}
