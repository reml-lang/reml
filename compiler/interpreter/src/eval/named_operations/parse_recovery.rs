//! Parser recovery value operations. Callbacks and host state are handled separately.
use super::super::*;
use super::ValueOperationContext;

pub(in crate::eval) fn call(
    context: &mut ValueOperationContext<'_>,
    name: &str,
    args: Vec<MirValue>,
) -> Result<MirValue, MirDiagnostic> {
    let function_name = context.function_name;
    let expr = context.expr;
    match name {
        "std.parse.recover" | "std.parse.recover_until" | "std.parse.recover_with_default" => {
            match args.as_slice() {
                [MirValue::Parser(parser), MirValue::Parser(until), with] => {
                    context.allocate(MirValue::Parser(ParserValue::Recover {
                        parser: Box::new(parser.clone()),
                        until: Box::new(until.clone()),
                        with: Box::new(with.clone()),
                        action: if name.ends_with("default") {
                            RecoveryActionValue::Default
                        } else {
                            RecoveryActionValue::Skip
                        },
                    }))
                }
                _ => Err(at_expr(
                    function_name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.parse recovery argument mismatch",
                )),
            }
        }
        "std.parse.recover_with_insert" | "std.parse.recover_with_context" => {
            match args.as_slice() {
                [MirValue::Parser(parser), MirValue::Parser(until), MirValue::String(detail), with] =>
                {
                    let action = if name.ends_with("insert") {
                        RecoveryActionValue::Insert(detail.clone())
                    } else {
                        RecoveryActionValue::Context(detail.clone())
                    };
                    context.allocate(MirValue::Parser(ParserValue::Recover {
                        parser: Box::new(parser.clone()),
                        until: Box::new(until.clone()),
                        with: Box::new(with.clone()),
                        action,
                    }))
                }
                _ => Err(at_expr(
                    function_name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.parse recovery helper argument mismatch",
                )),
            }
        }
        "std.parse.recovery.recover_missing" => match args.as_slice() {
            [MirValue::Parser(parser), MirValue::Parser(until), MirValue::String(token), with] => {
                context.allocate(MirValue::Parser(ParserValue::Recover {
                    parser: Box::new(parser.clone()),
                    until: Box::new(until.clone()),
                    with: Box::new(with.clone()),
                    action: RecoveryActionValue::Insert(token.clone()),
                }))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.recovery.recover_missing argument mismatch",
            )),
        },
        "std.parse.recovery.panic_until" => match args.as_slice() {
            [MirValue::Parser(parser), MirValue::Parser(until), with] => {
                context.allocate(MirValue::Parser(ParserValue::Recover {
                    parser: Box::new(parser.clone()),
                    until: Box::new(until.clone()),
                    with: Box::new(with.clone()),
                    action: RecoveryActionValue::Context("panic".into()),
                }))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.recovery.panic_until argument mismatch",
            )),
        },
        "std.parse.recovery.panic_block" => match args.as_slice() {
            [MirValue::Parser(parser), MirValue::Parser(open), MirValue::Parser(close), with] => {
                context.allocate(MirValue::Parser(ParserValue::RecoverBlock {
                    parser: Box::new(parser.clone()),
                    open: Box::new(open.clone()),
                    close: Box::new(close.clone()),
                    with: Box::new(with.clone()),
                }))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.recovery.panic_block argument mismatch",
            )),
        },
        "std.parse.recovery.sync_to" => match args.as_slice() {
            [MirValue::Parser(sync)] => context.allocate(MirValue::Parser(ParserValue::SyncTo(
                Box::new(sync.clone()),
            ))),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.recovery.sync_to argument mismatch",
            )),
        },
        "std.parse.located" => match args.as_slice() {
            [MirValue::Parser(parser)] => context.allocate(MirValue::Parser(ParserValue::Located(
                Box::new(parser.clone()),
            ))),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.located argument mismatch",
            )),
        },
        "std.parse.location.merge" => match args.as_slice() {
            [MirValue::Record(item), MirValue::Record(other_span)] => {
                let mut item = item.clone();
                let merged_span = item
                    .get("span")
                    .and_then(|value| match value {
                        MirValue::Record(span) => Some(span),
                        _ => None,
                    })
                    .and_then(|span| {
                        let position = |span: &BTreeMap<String, MirValue>, edge: &str| {
                            let MirValue::Record(position) = span.get(edge)? else {
                                return None;
                            };
                            let MirValue::Int(byte) = position.get("byte")? else {
                                return None;
                            };
                            Some((*byte, MirValue::Record(position.clone())))
                        };
                        let (start_byte, start) = position(span, "start")?;
                        let (end_byte, end) = position(span, "end")?;
                        let (other_start_byte, other_start) = position(other_span, "start")?;
                        let (other_end_byte, other_end) = position(other_span, "end")?;
                        Some(MirValue::Record(BTreeMap::from([
                            (
                                "end".into(),
                                if end_byte >= other_end_byte {
                                    end
                                } else {
                                    other_end
                                },
                            ),
                            (
                                "start".into(),
                                if start_byte <= other_start_byte {
                                    start
                                } else {
                                    other_start
                                },
                            ),
                        ])))
                    })
                    .unwrap_or_else(|| MirValue::Record(other_span.clone()));
                item.insert("span".into(), merged_span);
                context.allocate(MirValue::Record(item))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.parse.location.merge argument mismatch",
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
