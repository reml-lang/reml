//! Registers value bindings for the `std.encode` family.

use super::*;

pub(in super::super::super) fn apply_std_encode_codecs(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let str_ty = Type::builtin(BuiltinType::Str);
    let bytes_ty = Type::builtin(BuiltinType::Bytes);
    let unit_ty = Type::builtin(BuiltinType::Unit);
    let base64_options = Type::app("Base64Options", Vec::new());
    let csv_options = Type::app("CsvOptions", Vec::new());
    let csv_reader = Type::app("CsvReader", Vec::new());
    let endian = Type::app("Endian", Vec::new());
    let letter_case = Type::app("LetterCase", Vec::new());
    let json_decode_options = Type::app("JsonDecodeOptions", Vec::new());
    let json_limits = Type::app("JsonLimits", Vec::new());
    let json_write_options = Type::app("JsonWriteOptions", Vec::new());
    let reader = Type::app("Reader", Vec::new());
    let writer = Type::app("Writer", Vec::new());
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

    let decoded = registry.next_type_var();
    registry.register_poly_with_effects(
        "std.encode.binary.read",
        vec![decoded],
        Type::arrow(
            vec![reader.clone(), endian.clone()],
            result_of(Type::var(decoded), Type::app("DecodeError", Vec::new())),
        ),
        ["io"],
    )?;
    let encoded = registry.next_type_var();
    registry.register_poly_with_effects(
        "std.encode.binary.write",
        vec![encoded],
        Type::arrow(
            vec![writer.clone(), Type::var(encoded), endian],
            result_of(unit_ty, Type::app("EncodeError", Vec::new())),
        ),
        ["io"],
    )?;
    registry.register(
        "std.encode.csv.read_record",
        Scheme::simple(Type::arrow(
            vec![csv_reader.clone()],
            result_of(
                Type::app("Option", vec![Type::app("List", vec![str_ty.clone()])]),
                Type::app("CsvReadError", Vec::new()),
            ),
        ))
        .with_effects(["io", "io.blocking", "write"]),
    )?;
    registry.register(
        "std.encode.csv.reader",
        Scheme::simple(Type::arrow(
            vec![reader.clone(), csv_options.clone()],
            csv_reader.clone(),
        )),
    )?;
    registry.register(
        "std.encode.csv.reader_with_mode",
        Scheme::simple(Type::arrow(
            vec![reader, csv_options, Type::app("CsvReadMode", Vec::new())],
            csv_reader,
        )),
    )?;
    registry.register(
        "std.encode.csv.write_record",
        Scheme::simple(Type::arrow(
            vec![
                writer,
                Type::app("Iter", vec![str_ty.clone()]),
                Type::app("CsvOptions", Vec::new()),
            ],
            result_of(
                Type::builtin(BuiltinType::Unit),
                Type::app("EncodeError", Vec::new()),
            ),
        ))
        .with_effects(["io"]),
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
    let read_source = registry.next_type_var();
    registry.register_poly_with_effects(
        "std.encode.json.read",
        vec![read_source],
        Type::arrow(
            vec![Type::var(read_source), json_decode_options],
            result_of(json.clone(), decode_error),
        ),
        ["io"],
    )?;
    let write_target = registry.next_type_var();
    registry.register_poly_with_effects(
        "std.encode.json.write",
        vec![write_target],
        Type::arrow(
            vec![Type::var(write_target), json, json_write_options],
            result_of(Type::builtin(BuiltinType::Unit), encode_error),
        ),
        ["io"],
    )
}
