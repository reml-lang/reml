//! Constructs, validates, and displays URLs without calling host operations.
use super::super::{
    at_expr, mir_url_build, mir_url_parse, mir_url_to_text, MirDiagnostic, MirValue,
};
use super::ValueOperationContext;

pub(in crate::eval) fn call(
    context: &mut ValueOperationContext<'_>,
    name: &str,
    args: Vec<MirValue>,
) -> Result<MirValue, MirDiagnostic> {
    match name {
        "std.net.url.parse" => match args.as_slice() {
            [MirValue::String(text)] => context.allocate(mir_url_parse(text)),
            _ => Err(at_expr(
                context.function_name,
                context.expr,
                "execution.mir.type_contract_missing",
                "Url.parse requires Str",
            )),
        },
        "std.net.url.build" => match args.as_slice() {
            [MirValue::Record(parts)] => context.allocate(mir_url_build(parts)),
            _ => Err(at_expr(
                context.function_name,
                context.expr,
                "execution.mir.type_contract_missing",
                "Url.build requires UrlParts",
            )),
        },
        "std.net.url.to_text" => match args.as_slice() {
            [MirValue::Record(url)] => {
                mir_url_to_text(url)
                    .map(MirValue::String)
                    .map_err(|message| {
                        at_expr(
                            context.function_name,
                            context.expr,
                            "execution.mir.type_contract_missing",
                            message,
                        )
                    })
            }
            _ => Err(at_expr(
                context.function_name,
                context.expr,
                "execution.mir.type_contract_missing",
                "Url.to_text requires Url",
            )),
        },
        _ => Err(at_expr(
            context.function_name,
            context.expr,
            "execution.mir.operation_unresolved",
            format!("operation is unsupported: {name}"),
        )),
    }
}
