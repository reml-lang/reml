//! `std.text.builder`。追加した文字列を順に持ち、`finish` で1つにつなぐ。
use super::super::*;
use super::ValueOperationContext;

pub(in crate::eval) fn call(
    context: &mut ValueOperationContext<'_>,
    name: &str,
    args: Vec<MirValue>,
) -> Result<MirValue, MirDiagnostic> {
    let function_name = context.function_name;
    let expr = context.expr;
    let malformed = || {
        at_expr(
            function_name,
            expr,
            "execution.mir.type_contract_missing",
            format!("{name} argument mismatch"),
        )
    };
    let denied = |error: StorageError| {
        let (reason, message) = error.diagnostic();
        at_expr(function_name, expr, reason, message)
    };
    match (name, args.as_slice()) {
        ("std.text.builder.new", []) => {
            context.allocate(MirValue::Buffer(MirStorage::new(Vec::new())))
        }
        ("std.text.builder.push_str", [MirValue::Buffer(parts), text]) => {
            let text = text.as_str().ok_or_else(malformed)?.to_owned();
            parts
                .write(|parts| parts.push(MirValue::String(text)))
                .map_err(denied)?;
            Ok(MirValue::Unit)
        }
        ("std.text.builder.finish", [MirValue::Buffer(parts)]) => {
            let text = parts
                .read(|parts| parts.iter().filter_map(MirValue::as_str).collect::<String>())
                .map_err(denied)?;
            context.allocate(MirValue::String(text))
        }
        _ => Err(malformed()),
    }
}
