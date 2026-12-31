//! `std.text.regex` の操作。照合はネイティブと同じ `reml_pattern_table::regex` が行う。
use super::super::*;
use super::ValueOperationContext;
use reml_contracts::stdlib::v3::{
    REGEX_CAPTURES, REGEX_COMPILE, REGEX_FIND, REGEX_IS_MATCH, REGEX_OPTIONS_DEFAULT,
    REGEX_REPLACE, REGEX_TO_DIAGNOSTIC,
};
use reml_pattern_table::regex::{
    Error, ErrorKind, Options, Regex, Replacement, DEFAULT_MAX_AST_NODES,
};
use reml_runtime_core::prelude::ensure::{DiagnosticSeverity, GuardDiagnostic};
use std::ops::Range;

pub(in crate::eval) fn call(
    context: &mut ValueOperationContext<'_>,
    name: &str,
    args: Vec<MirValue>,
) -> Result<MirValue, MirDiagnostic> {
    let value = operation(name, &args).ok_or_else(|| {
        at_expr(
            context.function_name,
            context.expr,
            "execution.mir.type_contract_missing",
            format!("{name} argument mismatch"),
        )
    })?;
    context.allocate(value)
}

/// 引数の型が契約と違うときは `None` を返す。
fn operation(name: &str, args: &[MirValue]) -> Option<MirValue> {
    Some(match (name, args) {
        (REGEX_OPTIONS_DEFAULT, []) => MirValue::Record(BTreeMap::from([
            ("literal".into(), MirValue::Bool(false)),
            (
                "max_ast_nodes".into(),
                MirValue::Int(DEFAULT_MAX_AST_NODES.into()),
            ),
        ])),
        (REGEX_COMPILE, [pattern, MirValue::Record(options)]) => {
            let MirValue::Bool(literal) = options.get("literal")? else {
                return None;
            };
            let MirValue::Int(max_ast_nodes) = options.get("max_ast_nodes")? else {
                return None;
            };
            let options = Options {
                literal: *literal,
                max_ast_nodes: i64::try_from(*max_ast_nodes).ok()?,
            };
            result(
                Regex::compile(pattern.as_str()?, options)
                    .map(|regex| MirValue::Regex(Rc::new(regex))),
            )
        }
        (REGEX_IS_MATCH, [MirValue::Regex(regex), text]) => {
            MirValue::Bool(regex.is_match(text.as_str()?))
        }
        (REGEX_FIND, [MirValue::Regex(regex), text]) => {
            let text = text.as_str()?;
            option_match(text, regex.find(text))
        }
        (REGEX_CAPTURES, [MirValue::Regex(regex), text]) => {
            let text = text.as_str()?;
            regex.captures(text).map_or_else(mir_none, |groups| {
                let groups = groups
                    .into_iter()
                    .map(|group| option_match(text, group))
                    .collect();
                mir_some(MirValue::Record(BTreeMap::from([(
                    "groups".into(),
                    MirValue::Array(groups),
                )])))
            })
        }
        (
            REGEX_REPLACE,
            [MirValue::Regex(regex), text, MirValue::Constructor {
                name: replacement,
                args: template,
            }, MirValue::Constructor { args: limit, .. }],
        ) => {
            let template = template.first()?.as_str()?;
            let replacement = match constructor_leaf(replacement) {
                "Literal" => Replacement::Literal(template),
                "Expand" => Replacement::Expand(template),
                _ => return None,
            };
            let limit = match limit.as_slice() {
                [] => None,
                [MirValue::UInt(limit)] => Some(u64::try_from(*limit).ok()?),
                [MirValue::Int(limit)] => Some(u64::try_from(*limit).ok()?),
                _ => return None,
            };
            result(
                regex
                    .replace(text.as_str()?, replacement, limit)
                    .map(MirValue::String),
            )
        }
        (REGEX_TO_DIAGNOSTIC, [MirValue::Record(error)]) => {
            let MirValue::Constructor { name: kind, .. } = error.get("kind")? else {
                return None;
            };
            let kind = (0..)
                .map_while(ErrorKind::from_tag)
                .find(|candidate| candidate.parts().0 == constructor_leaf(kind))?;
            mir_guard_diagnostic(GuardDiagnostic {
                code: kind.diagnostic_code(),
                domain: "text",
                severity: DiagnosticSeverity::Error,
                message: error.get("message")?.as_str()?.to_owned(),
                notes: Vec::new(),
                extensions: Default::default(),
                audit_metadata: Default::default(),
            })
        }
        _ => return None,
    })
}

fn option_match(text: &str, range: Option<Range<usize>>) -> MirValue {
    range.map_or_else(mir_none, |range| {
        mir_some(MirValue::Record(BTreeMap::from([
            ("start".into(), MirValue::UInt(range.start as u128)),
            ("end".into(), MirValue::UInt(range.end as u128)),
            ("text".into(), MirValue::String(text[range].to_owned())),
        ])))
    })
}

fn result(value: Result<MirValue, Error>) -> MirValue {
    match value {
        Ok(value) => adt("Ok", vec![value]),
        Err(error) => adt(
            "Err",
            vec![MirValue::Record(BTreeMap::from([
                (
                    "kind".into(),
                    adt(
                        &format!("RegexErrorKind::{}", error.kind.parts().0),
                        Vec::new(),
                    ),
                ),
                ("message".into(), MirValue::String(error.message)),
            ]))],
        ),
    }
}
