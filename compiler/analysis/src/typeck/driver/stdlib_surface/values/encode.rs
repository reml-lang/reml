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
    let decoded_json = registry.next_type_var();
    registry.register_poly(
        "std.encode.json.decode",
        vec![decoded_json],
        Type::arrow(
            vec![str_ty.clone(), json_decode_options.clone()],
            result_of(
                Type::var(decoded_json),
                Type::app("DecodeError", Vec::new()),
            ),
        ),
    )?;
    let decoder_json = registry.next_type_var();
    registry.register_poly(
        "std.encode.json.decoder",
        vec![decoder_json],
        Type::arrow(
            vec![json_decode_options.clone()],
            Type::app("JsonDecoder", vec![Type::var(decoder_json)]),
        ),
    )?;
    let encoded_json = registry.next_type_var();
    registry.register_poly(
        "std.encode.json.encode",
        vec![encoded_json],
        Type::arrow(
            vec![Type::var(encoded_json), json_write_options.clone()],
            result_of(str_ty.clone(), Type::app("EncodeError", Vec::new())),
        ),
    )?;
    let encoder_json = registry.next_type_var();
    registry.register_poly(
        "std.encode.json.encoder",
        vec![encoder_json],
        Type::arrow(
            vec![json_write_options.clone()],
            Type::app("JsonEncoder", vec![Type::var(encoder_json)]),
        ),
    )?;
    registry.register(
        "std.encode.json.parse",
        Scheme::simple(Type::arrow(
            vec![str_ty, json_limits],
            result_of(
                Type::app("Json", Vec::new()),
                Type::app("DecodeError", Vec::new()),
            ),
        )),
    )?;
    let read_json = registry.next_type_var();
    let read_source = registry.next_type_var();
    registry.register_poly_with_effects(
        "std.encode.json.read",
        vec![read_json, read_source],
        Type::arrow(
            vec![Type::var(read_source), json_decode_options],
            result_of(Type::var(read_json), Type::app("DecodeError", Vec::new())),
        ),
        ["io"],
    )?;
    let write_json = registry.next_type_var();
    let write_target = registry.next_type_var();
    registry.register_poly_with_effects(
        "std.encode.json.write",
        vec![write_json, write_target],
        Type::arrow(
            vec![
                Type::var(write_target),
                Type::var(write_json),
                json_write_options,
            ],
            result_of(
                Type::builtin(BuiltinType::Unit),
                Type::app("EncodeError", Vec::new()),
            ),
        ),
        ["io"],
    )
}

pub(in super::super::super) fn apply_std_encode_manifest(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let unit = Type::builtin(BuiltinType::Unit);
    let str_ty = Type::builtin(BuiltinType::Str);
    let manifest_ty = Type::app("Manifest", Vec::new());
    let validated_ty = Type::app("ValidatedConfigManifest", Vec::new());
    let diagnostic_ty = Type::app("Diagnostic", Vec::new());
    let path_ty = Type::app("Path", Vec::new());
    let effect_tag_ty = Type::app("EffectTag", Vec::new());
    let dsl_entry_ty = Type::app("DslEntry", Vec::new());
    let dsl_signature_ty = Type::app("DslExportSignature", vec![Type::app("Json", Vec::new())]);
    let result_of = |ok, error| Type::app("Result", vec![ok, error]);
    let set_of = |ty| Type::app("Set", vec![ty]);
    let iter_of = |ty| Type::app("Iter", vec![ty]);

    registry.register(
        "std.encode.manifest.load_manifest",
        Scheme::simple(Type::arrow(
            vec![path_ty],
            result_of(manifest_ty.clone(), diagnostic_ty.clone()),
        )),
    )?;
    registry.register(
        "std.encode.manifest.validate_manifest",
        Scheme::simple(Type::arrow(
            vec![manifest_ty.clone()],
            result_of(unit, diagnostic_ty.clone()),
        )),
    )?;
    registry.register(
        "std.encode.manifest.prepare_manifest",
        Scheme::simple(Type::arrow(
            vec![manifest_ty.clone()],
            result_of(validated_ty.clone(), diagnostic_ty.clone()),
        )),
    )?;
    registry.register(
        "std.encode.manifest.as_manifest",
        Scheme::simple(Type::arrow(vec![validated_ty], manifest_ty.clone())),
    )?;
    registry.register(
        "std.encode.manifest.declared_effects",
        Scheme::simple(Type::arrow(
            vec![manifest_ty.clone(), str_ty.clone()],
            result_of(set_of(effect_tag_ty), diagnostic_ty),
        )),
    )?;
    registry.register(
        "std.encode.manifest.update_dsl_signature",
        Scheme::simple(Type::arrow(
            vec![manifest_ty.clone(), str_ty.clone(), dsl_signature_ty],
            manifest_ty.clone(),
        )),
    )?;
    registry.register(
        "std.encode.manifest.iter_dsl",
        Scheme::simple(Type::arrow(
            vec![manifest_ty],
            iter_of(Type::app("Tuple", vec![str_ty, dsl_entry_ty])),
        )),
    )
}

pub(in super::super::super) fn apply_std_encode_schema_build_quality(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let unit = Type::builtin(BuiltinType::Unit);
    let str_ty = Type::builtin(BuiltinType::Str);
    let iter_of = |ty| Type::app("Iter", vec![ty]);
    let list_of = |ty| Type::app("List", vec![ty]);
    let result_of = |ok, error| Type::app("Result", vec![ok, error]);

    let t_data_schema = registry.next_type_var();
    registry.register_poly(
        "std.encode.schema.schema",
        vec![t_data_schema],
        Type::arrow(
            vec![
                str_ty,
                Type::arrow(
                    vec![Type::app("SchemaBuilder", vec![Type::var(t_data_schema)])],
                    unit,
                ),
            ],
            Type::app("Schema", vec![Type::var(t_data_schema)]),
        ),
    )?;
    registry.register_poly(
        "std.encode.schema.infer_schema",
        vec![t_data_schema],
        Type::arrow(
            vec![iter_of(Type::app("Json", Vec::new()))],
            result_of(
                Type::app("SchemaRecord", vec![Type::var(t_data_schema)]),
                Type::app("DataError", Vec::new()),
            ),
        ),
    )?;

    let t_data_quality = registry.next_type_var();
    let data_quality_rule_ty = Type::app("DataQualityRule", vec![Type::var(t_data_quality)]);
    registry.register_poly(
        "std.encode.schema.validate_data_quality",
        vec![t_data_quality],
        Type::arrow(
            vec![
                iter_of(Type::var(t_data_quality)),
                list_of(data_quality_rule_ty),
            ],
            Type::app("QualityReport", Vec::new()),
        ),
    )?;

    let t_data_fix = registry.next_type_var();
    let data_fix_rule_ty = Type::app("DataQualityRule", vec![Type::var(t_data_fix)]);
    registry.register_poly(
        "std.encode.schema.auto_fix_quality_issues",
        vec![t_data_fix],
        Type::arrow(
            vec![Type::var(t_data_fix), list_of(data_fix_rule_ty)],
            result_of(Type::var(t_data_fix), Type::app("DataError", Vec::new())),
        ),
    )
}

pub(in super::super::super) fn apply_std_encode_schema_stats_advanced(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let str_ty = Type::builtin(BuiltinType::Str);
    let float_ty = Type::builtin(BuiltinType::Float);
    let diagnostic_ty = Type::app("Diagnostic", Vec::new());
    let column_stats_ty = Type::app("ColumnStats", Vec::new());
    let metric_point_float_ty = Type::app("MetricPoint", vec![float_ty]);
    let schema_version_ty = Type::app("SchemaVersion", Vec::new());
    let compatibility_result_ty = Type::app("CompatibilityResult", Vec::new());
    let field_mapping_ty = Type::app("FieldMapping", Vec::new());
    let mapping_error_ty = Type::app("MappingError", Vec::new());
    let transform_error_ty = Type::app("TransformError", Vec::new());
    let iter_of = |ty| Type::app("Iter", vec![ty]);
    let list_of = |ty| Type::app("List", vec![ty]);
    let option_of = |ty| Type::app("Option", vec![ty]);
    let result_of = |ok, error| Type::app("Result", vec![ok, error]);

    registry.register(
        "std.encode.schema.update_stats",
        Scheme::simple(Type::arrow(
            vec![
                column_stats_ty.clone(),
                iter_of(Type::app("Json", Vec::new())),
            ],
            result_of(column_stats_ty.clone(), diagnostic_ty),
        )),
    )?;
    registry.register(
        "std.encode.schema.merge_stats",
        Scheme::simple(Type::arrow(
            vec![column_stats_ty.clone(), column_stats_ty.clone()],
            column_stats_ty.clone(),
        )),
    )?;
    registry.register(
        "std.encode.schema.as_metric",
        Scheme::simple(Type::arrow(
            vec![column_stats_ty],
            list_of(metric_point_float_ty),
        )),
    )?;

    registry.register(
        "std.encode.schema.check_compatibility",
        Scheme::simple(Type::arrow(
            vec![schema_version_ty.clone(), schema_version_ty.clone()],
            compatibility_result_ty,
        )),
    )?;

    let t_schema_version = registry.next_type_var();
    let schema_ty = Type::app("Schema", vec![Type::var(t_schema_version)]);
    registry.register_poly(
        "std.encode.schema.auto_version_schema",
        vec![t_schema_version],
        Type::arrow(
            vec![schema_ty.clone(), schema_ty],
            result_of(
                schema_version_ty,
                Type::app("SchemaVersionError", Vec::new()),
            ),
        ),
    )?;

    let t_schema_operation_from = registry.next_type_var();
    let t_schema_operation_to = registry.next_type_var();
    registry.register_poly(
        "std.encode.schema.map_schema",
        vec![t_schema_operation_from, t_schema_operation_to],
        Type::arrow(
            vec![
                Type::app("Schema", vec![Type::var(t_schema_operation_from)]),
                Type::app("Schema", vec![Type::var(t_schema_operation_to)]),
                field_mapping_ty,
            ],
            result_of(
                Type::app("Schema", vec![Type::var(t_schema_operation_to)]),
                mapping_error_ty,
            ),
        ),
    )?;

    let t_schema_transform_from = registry.next_type_var();
    let t_schema_transform_to = registry.next_type_var();
    registry.register_poly(
        "std.encode.schema.transform_data",
        vec![t_schema_transform_from, t_schema_transform_to],
        Type::arrow(
            vec![
                Type::var(t_schema_transform_from),
                Type::app("Schema", vec![Type::var(t_schema_transform_from)]),
                Type::app("Schema", vec![Type::var(t_schema_transform_to)]),
            ],
            result_of(Type::var(t_schema_transform_to), transform_error_ty.clone()),
        ),
    )?;

    let mapping_from = registry.next_type_var();
    let mapping_to = registry.next_type_var();
    let (from, to) = (Type::var(mapping_from), Type::var(mapping_to));
    let json = Type::app("Json", Vec::new());
    let validated = Type::app("ValidatedMapping", vec![from.clone(), to.clone()]);
    registry.register_poly(
        "std.encode.schema.prepare_mapping",
        vec![mapping_from, mapping_to],
        Type::arrow(
            vec![
                Type::app("Schema", vec![from.clone()]),
                Type::app("Schema", vec![to.clone()]),
                Type::app("FieldMapping", Vec::new()),
                list_of(Type::app("FieldConversion", Vec::new())),
                Type::arrow(vec![from.clone()], result_of(json.clone(), str_ty.clone())),
                Type::arrow(vec![json], result_of(to.clone(), str_ty.clone())),
            ],
            result_of(validated.clone(), Type::app("MappingError", Vec::new())),
        ),
    )?;
    registry.register_poly(
        "std.encode.schema.apply_mapping",
        vec![mapping_from, mapping_to],
        Type::arrow(vec![validated, from], result_of(to, transform_error_ty)),
    )?;

    let t_schema_set = registry.next_type_var();
    let schema_set_ty = Type::app("Schema", vec![Type::var(t_schema_set)]);
    registry.register_poly(
        "std.encode.schema.union_schemas",
        vec![t_schema_set],
        Type::arrow(vec![list_of(schema_set_ty.clone())], schema_set_ty.clone()),
    )?;
    registry.register_poly(
        "std.encode.schema.intersect_schemas",
        vec![t_schema_set],
        Type::arrow(
            vec![list_of(schema_set_ty.clone())],
            option_of(schema_set_ty.clone()),
        ),
    )?;
    registry.register_poly(
        "std.encode.schema.project_schema",
        vec![t_schema_set],
        Type::arrow(vec![schema_set_ty.clone(), list_of(str_ty)], schema_set_ty),
    )
}

pub(in super::super::super) fn apply_std_encode_schema_diff_patch(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<TypeVariable, ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let str_ty = Type::builtin(BuiltinType::Str);
    let bool_ty = Type::builtin(BuiltinType::Bool);
    let option_of = |ty| Type::app("Option", vec![ty]);

    let t_schema_diff = registry.next_type_var();
    let schema_ty = Type::app("Schema", vec![Type::var(t_schema_diff)]);
    let patch_ty = Type::app("Patch", vec![Type::var(t_schema_diff)]);
    registry.register_poly(
        "std.encode.schema.diff",
        vec![t_schema_diff],
        Type::arrow(
            vec![schema_ty.clone(), schema_ty.clone()],
            Type::app("SchemaDiff", vec![Type::var(t_schema_diff)]),
        ),
    )?;
    registry.register_poly(
        "std.encode.schema.apply_patch",
        vec![t_schema_diff],
        Type::arrow(vec![schema_ty.clone(), patch_ty.clone()], schema_ty.clone()),
    )?;
    registry.register_poly(
        "std.encode.schema.identity_patch",
        vec![t_schema_diff],
        Type::arrow(Vec::new(), patch_ty.clone()),
    )?;
    registry.register_poly(
        "std.encode.schema.combine_patches",
        vec![t_schema_diff],
        Type::arrow(vec![patch_ty.clone(), patch_ty.clone()], patch_ty.clone()),
    )?;
    registry.register_poly(
        "std.encode.schema.merge_patches",
        vec![t_schema_diff],
        Type::arrow(
            vec![patch_ty.clone(), patch_ty.clone()],
            Type::app(
                "Result",
                vec![patch_ty.clone(), Type::app("PatchConflict", Vec::new())],
            ),
        ),
    )?;
    registry.register_poly(
        "std.encode.schema.set_required",
        vec![t_schema_diff],
        Type::arrow(vec![str_ty.clone(), bool_ty], patch_ty.clone()),
    )?;
    registry.register_poly(
        "std.encode.schema.replace_field_type",
        vec![t_schema_diff],
        Type::arrow(vec![str_ty.clone(), str_ty.clone()], patch_ty.clone()),
    )?;
    registry.register_poly(
        "std.encode.schema.set_description",
        vec![t_schema_diff],
        Type::arrow(
            vec![str_ty, option_of(Type::builtin(BuiltinType::Str))],
            patch_ty,
        ),
    )?;
    registry.register_poly(
        "std.encode.schema.plan",
        vec![t_schema_diff],
        Type::arrow(
            vec![schema_ty.clone(), schema_ty],
            Type::app("ChangeSet", Vec::new()),
        ),
    )?;

    Ok(t_schema_diff)
}
