//! Regular expression value operations that borrow only the diagnostic location and allocator.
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
        "std.text.regex.options.default" => context.allocate(MirValue::Constructor {
            name: "RegexOptions".into(),
            args: vec![MirValue::Bool(false), MirValue::Int(4096)],
        }),
        "std.text.regex.compile" => match args.as_slice() {
            [MirValue::String(pattern), MirValue::Constructor { name, args }]
                if constructor_leaf(name) == "RegexOptions" =>
            {
                let [MirValue::Bool(literal), MirValue::Int(max_ast_nodes)] = args.as_slice()
                else {
                    return Err(at_expr(
                        function_name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "std.text.regex.compile options mismatch",
                    ));
                };
                let source = if *literal {
                    regex::escape(pattern)
                } else {
                    pattern.clone()
                };
                let max_ast_nodes = usize::try_from(*max_ast_nodes).unwrap_or(0);
                let compiled = regex_syntax::Parser::new()
                        .parse(&source)
                        .map_err(|error| error.to_string())
                        .and_then(|hir| {
                            let count = mir_regex_syntax_node_count(&hir);
                            if count > max_ast_nodes {
                                Err(format!(
                                    "regex syntax tree contains {count} nodes, exceeding max_ast_nodes {max_ast_nodes}"
                                ))
                            } else {
                                regex::Regex::new(&source)
                                    .map(|_| ())
                                    .map_err(|error| error.to_string())
                            }
                        });
                context.allocate(match compiled {
                    Ok(()) => MirValue::Constructor {
                        name: "Ok".into(),
                        args: vec![MirValue::Constructor {
                            name: "RegexHandle".into(),
                            args: vec![MirValue::String(source)],
                        }],
                    },
                    Err(message) => MirValue::Constructor {
                        name: "Err".into(),
                        args: vec![MirValue::Constructor {
                            name: "RegexError".into(),
                            args: vec![MirValue::String(message)],
                        }],
                    },
                })
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.text.regex.compile argument mismatch",
            )),
        },
        "std.text.regex.is_match" => match args.as_slice() {
            [MirValue::Constructor { name, args }, MirValue::String(value)]
                if constructor_leaf(name) == "RegexHandle" =>
            {
                let [MirValue::String(pattern)] = args.as_slice() else {
                    return Err(at_expr(
                        function_name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "std.text.regex.is_match handle mismatch",
                    ));
                };
                regex::Regex::new(pattern)
                    .map(|regex| MirValue::Bool(regex.is_match(value)))
                    .map_err(|error| {
                        at_expr(
                            function_name,
                            expr,
                            "execution.mir.regex_handle_invalid",
                            error.to_string(),
                        )
                    })
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.text.regex.is_match argument mismatch",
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
