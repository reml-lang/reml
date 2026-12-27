//! JSON value operations that borrow only the diagnostic location and allocator.
use super::super::*;
use super::ValueOperationContext;
use reml_runtime_core::data::json_read::{self, JsonReadOptions};
use reml_runtime_core::data::json_write::{self, JsonWriteOptions};

pub(in crate::eval) fn call(
    context: &mut ValueOperationContext<'_>,
    name: &str,
    args: Vec<MirValue>,
) -> Result<MirValue, MirDiagnostic> {
    let value = match (name, args.as_slice()) {
        ("std.encode.json.null", []) => Ok(Json::null()),
        ("std.encode.json.string", [MirValue::String(value)]) => Ok(Json::string(value.clone())),
        ("std.encode.json.bool", [MirValue::Bool(value)]) => Ok(Json::bool(*value)),
        ("std.encode.json.number", [value]) => {
            number(value).ok_or("Json.number requires a finite numeric value")
        }
        ("std.encode.json.array", [MirValue::Array(values)]) => values
            .iter()
            .map(|value| mir_json_to_serde(value).map(Json::from_serde))
            .collect::<Result<Vec<_>, _>>()
            .map(Json::array)
            .map_err(|_| "Json.array requires List<Json>"),
        ("std.encode.json.object", [MirValue::Map(entries)]) => entries
            .iter()
            .map(|(key, value)| match key {
                MirValue::String(key) => {
                    mir_json_to_serde(value).map(|value| (key.clone(), Json::from_serde(value)))
                }
                _ => Err("JSON object key must be Str"),
            })
            .collect::<Result<BTreeMap<_, _>, _>>()
            .map(Json::object)
            .map_err(|_| "Json.object requires Map<Str, Json>"),
        ("std.encode.json.stringify", [option]) => {
            return stringify(option)
                .map(MirValue::String)
                .map_err(|message| mismatch(context, message));
        }
        ("std.encode.json.parse", [MirValue::String(text), MirValue::Record(limits)]) => {
            let result = parse(text, limits).map(|value| MirValue::Json(value.into()));
            return context.allocate(result_value(result));
        }
        ("std.encode.json.decode", [MirValue::String(text), MirValue::Record(options)]) => {
            let result = decode(text, options).map(|value| MirValue::Json(value.into()));
            return context.allocate(result_value(result));
        }
        ("std.encode.json.encode", [MirValue::Json(value), MirValue::Record(options)]) => {
            let result = encode(value, options).map(MirValue::String);
            return context.allocate(result_value(result));
        }
        _ => Err("JSON operation argument mismatch"),
    };
    match value {
        Ok(value) => context.allocate(MirValue::Json(value.into())),
        Err(message) => Err(mismatch(context, message)),
    }
}

fn mismatch(context: &ValueOperationContext<'_>, message: &str) -> MirDiagnostic {
    at_expr(
        context.function_name,
        context.expr,
        "execution.mir.type_contract_missing",
        message,
    )
}

fn number(value: &MirValue) -> Option<Json> {
    match value {
        MirValue::Int(value) => i64::try_from(*value).ok().map(Json::integer),
        MirValue::UInt(value) => u64::try_from(*value).ok().map(Json::unsigned),
        MirValue::Float(value) => Json::float(*value).ok(),
        _ => None,
    }
}

pub(crate) fn stringify(value: &MirValue) -> Result<String, &'static str> {
    let message = "Json.stringify requires Option<Json>";
    if matches!(adt_payload(value, "None"), Some(None)) {
        return Ok(Json::stringify(None));
    }
    match adt_payload(value, "Some") {
        Some(Some(MirValue::Json(value))) => Ok(Json::stringify(Some(&value))),
        _ => Err(message),
    }
}

type JsonFailure = (&'static str, String);

fn result_value(result: Result<MirValue, JsonFailure>) -> MirValue {
    match result {
        Ok(value) => adt("Ok", vec![value]),
        Err((code, message)) => adt(
            "Err",
            vec![MirValue::Record(BTreeMap::from([
                ("code".into(), MirValue::String(code.into())),
                ("message".into(), MirValue::String(message)),
            ]))],
        ),
    }
}

fn positive_field(fields: &BTreeMap<String, MirValue>, name: &str) -> Option<usize> {
    match fields.get(name) {
        Some(MirValue::Int(value)) if *value > 0 => {
            Some(usize::try_from(*value).unwrap_or(usize::MAX))
        }
        _ => None,
    }
}

fn flag(fields: &BTreeMap<String, MirValue>, name: &str) -> bool {
    matches!(fields.get(name), Some(MirValue::Bool(true)))
}

/// 正の整数の上限を読む。`code` は、値が正でないときの失敗の種類。
fn limit(
    fields: &BTreeMap<String, MirValue>,
    name: &str,
    code: &'static str,
) -> Result<usize, JsonFailure> {
    positive_field(fields, name).ok_or_else(|| (code, format!("{name} must be positive")))
}

const INVALID_OPTIONS: &str = "std.encode.json.invalid_options";
const INVALID_LIMITS: &str = "std.encode.json.invalid_limits";

fn encode(value: &Json, options: &BTreeMap<String, MirValue>) -> Result<String, JsonFailure> {
    let options = JsonWriteOptions {
        pretty: flag(options, "pretty"),
        sort_keys: flag(options, "sort_keys"),
        max_output_bytes: limit(options, "max_output_bytes", INVALID_OPTIONS)?,
    };
    json_write::write(value, options).map_err(|error| (error.code, error.message))
}

fn decode(text: &str, options: &BTreeMap<String, MirValue>) -> Result<Json, JsonFailure> {
    let options = JsonReadOptions {
        max_input_bytes: limit(options, "max_input_bytes", INVALID_OPTIONS)?,
        max_depth: limit(options, "max_depth", INVALID_OPTIONS)?,
        reject_duplicate_keys: flag(options, "reject_duplicate_keys"),
    };
    json_read::read(text, options).map_err(|error| (error.code, error.message))
}

fn parse(text: &str, limits: &BTreeMap<String, MirValue>) -> Result<Json, JsonFailure> {
    let options = JsonReadOptions {
        max_depth: limit(limits, "max_depth", INVALID_LIMITS)?,
        max_input_bytes: limit(limits, "max_input_bytes", INVALID_LIMITS)?,
        reject_duplicate_keys: true,
    };
    json_read::read(text, options).map_err(|error| (error.code, error.message))
}
