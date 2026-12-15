//! LSP value operations that borrow only the diagnostic location and allocator.
use super::super::*;
use super::ValueOperationContext;

pub(in crate::eval) fn call(
    context: &mut ValueOperationContext<'_>,
    name: &str,
    args: Vec<MirValue>,
) -> Result<MirValue, MirDiagnostic> {
    let function_name = context.function_name;
    let expr = context.expr;
    if let Some(constructor) = lsp_severity_constructor(name) {
        return if args.is_empty() {
            context.allocate(adt(constructor, args))
        } else {
            Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "LSP診断の重大度は引数を取りません。",
            ))
        };
    }
    match name {
        "std.tools.lsp.position" => match args.as_slice() {
            [MirValue::Int(line), MirValue::Int(character)] if *line >= 0 && *character >= 0 => {
                context.allocate(MirValue::Record(BTreeMap::from([
                    ("line".into(), MirValue::Int(*line)),
                    ("character".into(), MirValue::Int(*character)),
                ])))
            }
            [MirValue::Int(_), MirValue::Int(_)] => Err(at_expr(
                function_name,
                expr,
                "lsp.position.invalid",
                "LSP position must be non-negative",
            )),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.tools.lsp.position argument mismatch",
            )),
        },
        "std.tools.lsp.utf16_character" => match args.as_slice() {
            [MirValue::String(line_text), MirValue::Int(byte_offset)] => {
                let byte_offset = usize::try_from(*byte_offset).ok();
                let prefix = byte_offset.and_then(|offset| line_text.get(..offset));
                let Some(prefix) = prefix else {
                    return Err(at_expr(
                        function_name,
                        expr,
                        "lsp.position.utf16_invalid",
                        "UTF-16 conversion byte offset must be an in-range UTF-8 boundary",
                    ));
                };
                let character = i128::try_from(prefix.encode_utf16().count()).map_err(|_| {
                    at_expr(
                        function_name,
                        expr,
                        "lsp.position.utf16_invalid",
                        "UTF-16 code unit count overflow",
                    )
                })?;
                context.allocate(MirValue::Int(character))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.tools.lsp.utf16_character argument mismatch",
            )),
        },
        "std.tools.lsp.range" => match args.as_slice() {
            [MirValue::Int(start_line), MirValue::Int(start_character), MirValue::Int(end_line), MirValue::Int(end_character)]
                if *start_line >= 0
                    && *start_character >= 0
                    && *end_line >= 0
                    && *end_character >= 0
                    && (*start_line, *start_character) <= (*end_line, *end_character) =>
            {
                context.allocate(mir_lsp_range(
                    *start_line,
                    *start_character,
                    *end_line,
                    *end_character,
                ))
            }
            [MirValue::Int(_), MirValue::Int(_), MirValue::Int(_), MirValue::Int(_)] => {
                Err(at_expr(
                    function_name,
                    expr,
                    "lsp.range.invalid",
                    "LSP range must be non-negative and ordered",
                ))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.tools.lsp.range argument mismatch",
            )),
        },
        "std.tools.lsp.diagnostic" => match args.as_slice() {
            [MirValue::Record(range), MirValue::Constructor { name: severity, .. }, MirValue::String(message)] =>
            {
                let severity = severity
                    .rsplit(['.', ':'])
                    .find(|part| !part.is_empty())
                    .unwrap_or("Warning")
                    .to_ascii_lowercase();
                context.allocate(MirValue::Record(BTreeMap::from([
                    ("range".into(), MirValue::Record(range.clone())),
                    ("severity".into(), MirValue::String(severity)),
                    ("message".into(), MirValue::String(message.clone())),
                    ("code".into(), mir_none()),
                    ("relatedInformation".into(), MirValue::Array(Vec::new())),
                ])))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.tools.lsp.diagnostic argument mismatch",
            )),
        },
        "std.tools.lsp.diagnostic_related" => match args.as_slice() {
            [MirValue::Record(range), MirValue::Constructor { name: severity, .. }, MirValue::String(message), MirValue::String(related_uri), MirValue::Record(related_range), MirValue::String(related_message)] =>
            {
                let severity = severity
                    .rsplit(['.', ':'])
                    .find(|part| !part.is_empty())
                    .unwrap_or("Warning")
                    .to_ascii_lowercase();
                let related = MirValue::Record(BTreeMap::from([
                    (
                        "location".into(),
                        MirValue::Record(BTreeMap::from([
                            ("uri".into(), MirValue::String(related_uri.clone())),
                            ("range".into(), MirValue::Record(related_range.clone())),
                        ])),
                    ),
                    ("message".into(), MirValue::String(related_message.clone())),
                ]));
                context.allocate(MirValue::Record(BTreeMap::from([
                    ("range".into(), MirValue::Record(range.clone())),
                    ("severity".into(), MirValue::String(severity)),
                    ("message".into(), MirValue::String(message.clone())),
                    ("code".into(), mir_none()),
                    ("relatedInformation".into(), MirValue::Array(vec![related])),
                ])))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.tools.lsp.diagnostic_related argument mismatch",
            )),
        },
        "std.tools.lsp.encode_publish" => match args.as_slice() {
            [MirValue::String(uri), MirValue::Array(diagnostics)] => {
                encode_publish(context, uri, None, diagnostics)
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.tools.lsp.encode_publish argument mismatch",
            )),
        },
        "std.tools.lsp.encode_publish_versioned" => match args.as_slice() {
            [MirValue::String(uri), MirValue::Int(version), MirValue::Array(diagnostics)] => {
                encode_publish(context, uri, Some(*version), diagnostics)
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.tools.lsp.encode_publish_versioned argument mismatch",
            )),
        },
        _ => Err(at_expr(
            function_name,
            expr,
            "execution.mir.operation_unresolved",
            format!("operation is unsupported: {name}"),
        )),
    }
}

fn encode_publish(
    context: &mut ValueOperationContext<'_>,
    uri: &str,
    version: Option<i128>,
    diagnostics: &[MirValue],
) -> Result<MirValue, MirDiagnostic> {
    let invalid = || {
        at_expr(
            context.function_name,
            context.expr,
            "execution.mir.type_contract_missing",
            "LSP publish received an invalid diagnostic",
        )
    };
    let diagnostics = diagnostics
        .iter()
        .map(|value| {
            let JsonValue::Object(mut diagnostic) = mir_value_to_json(value) else {
                return Err(invalid());
            };
            let severity = match diagnostic.get("severity").and_then(JsonValue::as_str) {
                Some("error") => 1,
                Some("warning") => 2,
                Some("information") => 3,
                Some("hint") => 4,
                _ => return Err(invalid()),
            };
            diagnostic.insert("severity".into(), severity.into());
            if diagnostic.get("code").is_some_and(JsonValue::is_null) {
                diagnostic.remove("code");
            }
            Ok(diagnostic)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut params = serde_json::json!({
        "uri": uri,
        "diagnostics": diagnostics,
        "positionEncoding": "utf-16"
    });
    if let Some(version) = version {
        params["version"] = serde_json::json!(version);
    }
    let payload = serde_json::json!({
        "jsonrpc": "2.0",
        "method": "textDocument/publishDiagnostics",
        "params": params
    });
    context.allocate(MirValue::String(payload.to_string()))
}
