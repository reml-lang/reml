//! JSON value operations that borrow only the diagnostic location and allocator.
use super::super::*;
use super::ValueOperationContext;
use reml_runtime_core::data::json_read::{self, JsonReadOptions};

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
            return context.allocate(match parse(text, limits) {
                Ok(value) => adt("Ok", vec![MirValue::Json(value.into())]),
                Err((code, message)) => adt(
                    "Err",
                    vec![MirValue::Record(BTreeMap::from([
                        ("code".into(), MirValue::String(code.into())),
                        ("message".into(), MirValue::String(message)),
                    ]))],
                ),
            });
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

fn parse(text: &str, limits: &BTreeMap<String, MirValue>) -> Result<Json, (&'static str, String)> {
    let positive = |name: &str| match limits.get(name) {
        Some(MirValue::Int(value)) if *value > 0 => {
            Ok(usize::try_from(*value).unwrap_or(usize::MAX))
        }
        _ => Err((
            "std.encode.json.invalid_limits",
            format!("{name} must be positive"),
        )),
    };
    let options = JsonReadOptions {
        max_depth: positive("max_depth")?,
        max_input_bytes: positive("max_input_bytes")?,
        reject_duplicate_keys: true,
    };
    json_read::read(text, options).map_err(|error| (error.code, error.message))
}
