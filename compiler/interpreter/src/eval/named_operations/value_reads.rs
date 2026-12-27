//! `bytes` と `Json` の中身を読む関数。計算はネイティブランタイムと共有する。
use super::super::*;
use reml_contracts::value_reads::*;

pub(in crate::eval) fn call(
    machine: &mut Machine<'_>,
    function: usize,
    expr: &MirWireExpr,
    name: &str,
    args: &[MirValue],
) -> Result<MirValue, MirDiagnostic> {
    let value = match (name, args) {
        (BYTES_AT, [bytes, MirValue::Int(index)]) if bytes_len(bytes).is_some() => {
            return match byte_at(bytes, *index) {
                Some(byte) => Ok(MirValue::Int(byte.into())),
                None => Machine::value_from_flow(machine.panicked(
                    function,
                    expr.id,
                    BYTES_AT_PANIC.into(),
                )),
            };
        }
        (BYTES_LEN, [bytes]) => bytes_len(bytes).map(|len| MirValue::Int(len as i128)),
        (BYTES_GET, [bytes, MirValue::Int(index)]) if bytes_len(bytes).is_some() => Some(option(
            byte_at(bytes, *index).map(|byte| MirValue::Int(byte.into())),
        )),
        (_, [MirValue::Json(json), rest @ ..]) => read_json(name, json, rest),
        _ => read_number(name, args),
    };
    match value {
        Some(value) => machine.allocate(value),
        None => Err(at_expr(
            &machine.program.functions[function].wire.name,
            expr,
            "execution.mir.type_contract_missing",
            format!("{name} argument mismatch"),
        )),
    }
}

fn option(value: Option<MirValue>) -> MirValue {
    value.map_or_else(mir_none, mir_some)
}

/// `bytes` でなければ `None`。
fn bytes_len(value: &MirValue) -> Option<usize> {
    match value {
        MirValue::ByteBuffer(bytes) => Some(bytes.len()),
        MirValue::Array(values) => Some(values.len()),
        MirValue::Constructor { name, args } if constructor_leaf(name) == "Bytes" => {
            bytes_len(args.first()?)
        }
        _ => None,
    }
}

fn byte_at(value: &MirValue, index: i128) -> Option<u8> {
    match value {
        MirValue::ByteBuffer(bytes) => bytes.0.get(usize::try_from(index).ok()?).copied(),
        MirValue::Array(values) => match values.get(usize::try_from(index).ok()?)? {
            MirValue::Int(byte) => u8::try_from(*byte).ok(),
            MirValue::UInt(byte) => u8::try_from(*byte).ok(),
            _ => None,
        },
        MirValue::Constructor { args, .. } => byte_at(args.first()?, index),
        _ => None,
    }
}

/// 引数の形が合わなければ `None`。
fn read_number(name: &str, args: &[MirValue]) -> Option<MirValue> {
    let number = BinaryNumber::from_path(name)?;
    let (bytes, at, little) = match args {
        [bytes, MirValue::Int(at)] if number.width() == 1 => (bytes, *at, false),
        [bytes, MirValue::Int(at), MirValue::Constructor { name, .. }] => {
            (bytes, *at, constructor_leaf(name) == "Little")
        }
        _ => return None,
    };
    bytes_len(bytes)?;
    let value = number.read(i64::try_from(at).ok()?, little, |index| {
        byte_at(bytes, index as i128)
    });
    Some(option(value.map(|value| match value {
        Number::Int(value) => MirValue::Int(value.into()),
        Number::UInt(value) => MirValue::UInt(value.into()),
        Number::Float(value) => MirValue::Float(value),
    })))
}

/// 引数の形が合わなければ `None`。
fn read_json(name: &str, json: &SharedJson, rest: &[MirValue]) -> Option<MirValue> {
    Some(match (name, rest) {
        (JSON_GET, [MirValue::String(key)]) => option(json.get(key).map(MirValue::Json)),
        (JSON_ITEM, [MirValue::Int(index)]) => option(
            i64::try_from(*index)
                .ok()
                .and_then(|index| json.item(index))
                .map(MirValue::Json),
        ),
        (JSON_ITEMS, []) => option(
            json.items()
                .map(|items| MirValue::Array(items.into_iter().map(MirValue::Json).collect())),
        ),
        (JSON_FIELDS, []) => option(json.fields().map(|fields| {
            let mut entries = fields
                .into_iter()
                .map(|(key, value)| (MirValue::String(key.into()), MirValue::Json(value)))
                .collect::<Vec<_>>();
            entries.sort_by(|(left, _), (right, _)| mir_collection_value_cmp(left, right));
            MirValue::Map(entries)
        })),
        (JSON_IS_NULL, []) => MirValue::Bool(json.is_null()),
        (JSON_AS_BOOL, []) => option(json.as_bool().map(MirValue::Bool)),
        (JSON_AS_INT, []) => option(json.as_int().map(|value| MirValue::Int(value.into()))),
        (JSON_AS_FLOAT, []) => option(json.as_float().map(MirValue::Float)),
        (JSON_AS_STRING, []) => option(json.as_str().map(|value| MirValue::String(value.into()))),
        _ => return None,
    })
}
