//! Normalizes interpolation AST nodes and emits diagnostics using borrowed nodes, spans, and a diagnostic vector.

use super::ast::{
    Decl, DeclKind, Expr, ExprKind, HandleExpr, HandlerEntry, Ident, ImplItem,
    InterpolatedStringSegment, Literal, LiteralKind, LlvmIrExpr, MatchArm, Module, Param, Stmt,
    StmtKind, StringKind, TraitItemKind,
};
use super::interpolation_scanner::scan_interpolation_with_literal_braces;
use super::interpolation_spans::remap_expr_span;
use super::scalar_literals::string_source_offsets;
use super::{
    InterpolationSegmentDraft, ParserDriver, ParserOptions, RunConfig, SyntaxRecoveryMode,
};
use crate::diagnostic::{DiagnosticDomain, DiagnosticSeverity, FrontendDiagnostic};
use crate::error::Recoverability;
use crate::span::Span;
use crate::token::Token;

struct InterpolationInput<'a> {
    source: &'a str,
    diagnostics: &'a mut Vec<FrontendDiagnostic>,
    tokens: &'a mut Vec<Token>,
    syntax_recovery: SyntaxRecoveryMode,
}

pub(super) fn normalize_string_interpolations(
    module: &mut Module,
    source: &str,
    diagnostics: &mut Vec<FrontendDiagnostic>,
    tokens: &mut Vec<Token>,
    syntax_recovery: SyntaxRecoveryMode,
) {
    let mut diagnostics = InterpolationInput {
        source,
        diagnostics,
        tokens,
        syntax_recovery,
    };
    for function in &mut module.functions {
        normalize_parameter_defaults(&mut function.params, &mut diagnostics);
        normalize_expr_string_interpolation(&mut function.body, &mut diagnostics);
    }
    for active_pattern in &mut module.active_patterns {
        normalize_expr_string_interpolation(&mut active_pattern.body, &mut diagnostics);
    }
    for decl in &mut module.decls {
        normalize_decl_string_interpolation(decl, &mut diagnostics);
    }
    for expr in &mut module.exprs {
        normalize_expr_string_interpolation(expr, &mut diagnostics);
    }
}

fn normalize_decl_string_interpolation(decl: &mut Decl, diagnostics: &mut InterpolationInput<'_>) {
    match &mut decl.kind {
        DeclKind::Let { value, .. }
        | DeclKind::Var { value, .. }
        | DeclKind::Const { value, .. } => {
            normalize_expr_string_interpolation(value, diagnostics);
        }
        DeclKind::Handler(handler) => {
            for entry in &mut handler.entries {
                match entry {
                    HandlerEntry::Operation { body, .. } | HandlerEntry::Return { body, .. } => {
                        normalize_expr_string_interpolation(body, diagnostics);
                    }
                }
            }
        }
        DeclKind::Impl(impl_decl) => {
            for item in &mut impl_decl.items {
                match item {
                    ImplItem::Function(function) => {
                        normalize_parameter_defaults(&mut function.params, diagnostics);
                        normalize_expr_string_interpolation(&mut function.body, diagnostics);
                    }
                    ImplItem::Decl(decl) => normalize_decl_string_interpolation(decl, diagnostics),
                }
            }
        }
        DeclKind::Trait(trait_decl) => {
            for item in &mut trait_decl.items {
                match &mut item.kind {
                    TraitItemKind::Function {
                        signature,
                        default_body,
                    } => {
                        normalize_parameter_defaults(&mut signature.params, diagnostics);
                        if let Some(body) = default_body {
                            normalize_expr_string_interpolation(body, diagnostics);
                        }
                    }
                    TraitItemKind::AssociatedConst {
                        default: Some(value),
                        ..
                    } => normalize_expr_string_interpolation(value, diagnostics),
                    TraitItemKind::AssociatedConst { default: None, .. }
                    | TraitItemKind::AssociatedType { .. } => {}
                }
            }
        }
        DeclKind::Module(module_decl) => {
            for function in &mut module_decl.body.functions {
                normalize_parameter_defaults(&mut function.params, diagnostics);
                normalize_expr_string_interpolation(&mut function.body, diagnostics);
            }
            for active_pattern in &mut module_decl.body.active_patterns {
                normalize_expr_string_interpolation(&mut active_pattern.body, diagnostics);
            }
            for decl in &mut module_decl.body.decls {
                normalize_decl_string_interpolation(decl, diagnostics);
            }
            for expr in &mut module_decl.body.exprs {
                normalize_expr_string_interpolation(expr, diagnostics);
            }
        }
        _ => {}
    }
}

fn normalize_parameter_defaults(params: &mut [Param], diagnostics: &mut InterpolationInput<'_>) {
    for value in params.iter_mut().filter_map(|param| param.default.as_mut()) {
        normalize_expr_string_interpolation(value, diagnostics);
    }
}

fn normalize_expr_string_interpolation(expr: &mut Expr, diagnostics: &mut InterpolationInput<'_>) {
    match &mut expr.kind {
        ExprKind::Literal(Literal {
            value: LiteralKind::String { string_kind, .. },
        }) if !matches!(string_kind, StringKind::Raw | StringKind::C) => {
            normalize_literal_kind(&mut expr.kind, expr.span, false, diagnostics);
        }
        ExprKind::Literal(Literal {
            value: LiteralKind::Record { fields, .. },
        }) => {
            for field in fields {
                if field.quoted {
                    normalize_key(&mut field.key, diagnostics);
                }
                normalize_expr_string_interpolation(&mut field.value, diagnostics);
            }
        }
        ExprKind::Literal(Literal {
            value:
                LiteralKind::Tuple { elements }
                | LiteralKind::Array { elements }
                | LiteralKind::Buffer { elements }
                | LiteralKind::Set { elements },
        }) => {
            for element in elements {
                normalize_expr_string_interpolation(element, diagnostics);
            }
        }
        ExprKind::Literal(Literal {
            value: LiteralKind::Repeat { value, .. },
        }) => normalize_expr_string_interpolation(value, diagnostics),
        ExprKind::InterpolatedString { segments, .. } => normalize_segments(segments, diagnostics),
        ExprKind::AsCast { expr: inner, .. } => {
            normalize_expr_string_interpolation(inner, diagnostics);
        }
        ExprKind::Call { callee, args } => normalize_call(callee, args, diagnostics),
        ExprKind::PerformCall { call } => {
            normalize_expr_string_interpolation(&mut call.argument, diagnostics)
        }
        ExprKind::Resume { value }
        | ExprKind::Unary { expr: value, .. }
        | ExprKind::Rec { expr: value }
        | ExprKind::Propagate { expr: value, .. }
        | ExprKind::Scope { body: value, .. }
        | ExprKind::Loop { body: value }
        | ExprKind::Unsafe { body: value }
        | ExprKind::Defer { body: value }
        | ExprKind::EffectBlock { body: value, .. }
        | ExprKind::Yield { expr: value }
        | ExprKind::Spawn { expr: value }
        | ExprKind::Join { expr: value } => normalize_expr_string_interpolation(value, diagnostics),
        ExprKind::Pipe { left, right, .. } | ExprKind::Binary { left, right, .. } => {
            normalize_expr_string_interpolation(left, diagnostics);
            normalize_expr_string_interpolation(right, diagnostics);
        }
        ExprKind::RecordUpdate { target, fields } => {
            normalize_expr_string_interpolation(target, diagnostics);
            for field in fields {
                normalize_expr_string_interpolation(&mut field.value, diagnostics);
            }
        }
        ExprKind::FieldAccess { target, .. } | ExprKind::TupleAccess { target, .. } => {
            normalize_expr_string_interpolation(target, diagnostics);
        }
        ExprKind::Index { target, index } => {
            normalize_expr_string_interpolation(target, diagnostics);
            normalize_expr_string_interpolation(index, diagnostics);
        }
        ExprKind::IfElse {
            condition,
            then_branch,
            else_branch,
        } => normalize_if_branches(condition, then_branch, else_branch, diagnostics),
        ExprKind::Race { arms } => {
            for expr in arms.iter_mut().flat_map(|arm| arm.expressions_mut()) {
                normalize_expr_string_interpolation(expr, diagnostics);
            }
        }
        ExprKind::Match { target, arms } => normalize_match_arms(target, arms, diagnostics),
        ExprKind::While {
            condition, body, ..
        } => {
            normalize_expr_string_interpolation(condition, diagnostics);
            normalize_expr_string_interpolation(body, diagnostics);
        }
        ExprKind::For { start, end, .. } => {
            normalize_expr_string_interpolation(start, diagnostics);
            normalize_expr_string_interpolation(end, diagnostics);
        }
        ExprKind::Handle { handle } => normalize_handler(handle, diagnostics),
        ExprKind::Block {
            statements, defers, ..
        } => normalize_block(statements, defers, diagnostics),
        ExprKind::Return { value } | ExprKind::Break { value } => {
            if let Some(value) = value {
                normalize_expr_string_interpolation(value, diagnostics);
            }
        }
        ExprKind::Assign { target, value } => {
            normalize_expr_string_interpolation(target, diagnostics);
            normalize_expr_string_interpolation(value, diagnostics);
        }
        ExprKind::Lambda { body, .. } => normalize_expr_string_interpolation(body, diagnostics),
        ExprKind::Asm(asm) => {
            for operand in &mut asm.operands {
                normalize_expr_string_interpolation(&mut operand.value, diagnostics);
            }
        }
        ExprKind::LlvmIr(ir) => normalize_llvm_inputs(ir, diagnostics),
        ExprKind::Literal(_)
        | ExprKind::FixityLiteral(_)
        | ExprKind::Identifier(_)
        | ExprKind::ModulePath(_)
        | ExprKind::TypeSelection { .. }
        | ExprKind::WitnessSelection { .. }
        | ExprKind::Continue => {}
    }
}

/// 文字列で書いたキーの `{{` を戻す。キーには式を埋め込めない。
fn normalize_key(key: &mut Ident, input: &mut InterpolationInput<'_>) {
    if input.source[key.span.start as usize..].starts_with('r') {
        return;
    }
    let mut text = Expr::string(key.name.clone(), key.span);
    normalize_expr_string_interpolation(&mut text, input);
    match text.kind {
        ExprKind::Literal(Literal {
            value: LiteralKind::String { value, .. },
        }) => key.name = value,
        _ => input.diagnostics.push(
            FrontendDiagnostic::new("キーの文字列には式を埋め込めません")
                .with_code("parser.record.interpolated_key")
                .with_severity(DiagnosticSeverity::Error)
                .with_domain(DiagnosticDomain::Parser)
                .with_recoverability(Recoverability::Recoverable)
                .with_span(key.span),
        ),
    }
}

fn expr_is_format_template_context(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Identifier(ident) => ident.name == "format",
        ExprKind::ModulePath(path) => {
            let rendered = path.render();
            rendered == "format" || rendered.ends_with(".format")
        }
        ExprKind::FieldAccess { field, .. } => field.name == "format",
        _ => false,
    }
}

#[expect(
    clippy::result_large_err,
    reason = "parser diagnostics retain structured spans, notes, and recovery metadata at this boundary"
)]
fn parse_interpolation_expr(
    expr_source: &str,
    outer_span: Span,
    to_source: impl Fn(usize) -> Option<u32>,
    tokens: &mut Vec<Token>,
    syntax_recovery: SyntaxRecoveryMode,
) -> Result<Expr, FrontendDiagnostic> {
    const PREFIX: &str = "fn __reml_interpolation__() = ";
    let wrapper = format!("{PREFIX}{expr_source}\n");
    let run_config = RunConfig::default();
    let mut options = ParserOptions::from_run_config(&run_config);
    options.syntax_recovery = syntax_recovery;
    let parsed = ParserDriver::parse_with_options_and_run_config(&wrapper, options, run_config);
    if let Some(mut diagnostic) = parsed
        .diagnostics
        .into_iter()
        .find(|diagnostic| diagnostic.severity_or_default() == DiagnosticSeverity::Error)
    {
        if matches!(
            diagnostic.code.as_deref(),
            Some(
                "language.path.legacy_selection_separator"
                    | "language.path.legacy_type_owner_separator"
            )
        ) {
            // The inner parser sees decoded text with a synthetic function prefix.
            diagnostic.fixits.clear();
            if let Some(syntax) = diagnostic
                .extensions_mut()
                .get_mut("canonicalSyntax")
                .and_then(serde_json::Value::as_object_mut)
            {
                syntax.insert("fixitSafe".into(), false.into());
            }
            return Err(diagnostic.with_span(outer_span));
        }
        let mut wrapped = FrontendDiagnostic::new("文字列補間内の式を解析できません。")
            .with_code("parser.syntax.expected_tokens")
            .with_domain(DiagnosticDomain::Parser)
            .with_severity(DiagnosticSeverity::Error)
            .with_span(outer_span)
            .with_recoverability(Recoverability::Fatal);
        for note in diagnostic.notes {
            wrapped.add_note(note);
        }
        return Err(wrapped);
    }
    let mut expr = parsed
        .value
        .and_then(|module| module.functions.into_iter().next())
        .map(|function| function.body)
        .ok_or_else(|| {
            FrontendDiagnostic::new("文字列補間内の式を解析できません。")
                .with_code("parser.syntax.expected_tokens")
                .with_domain(DiagnosticDomain::Parser)
                .with_severity(DiagnosticSeverity::Error)
                .with_span(outer_span)
                .with_recoverability(Recoverability::Fatal)
        })?;
    let project = |span: Span| {
        let start = (span.start as usize).checked_sub(PREFIX.len())?;
        let end = (span.end as usize).checked_sub(PREFIX.len())?;
        if end > expr_source.len() {
            return None;
        }
        Some(Span::new(to_source(start)?, to_source(end)?))
    };
    remap_expr_span(&mut expr, &|span| project(span).unwrap_or(outer_span));
    tokens.extend(
        parsed
            .tokens
            .into_iter()
            .chain(parsed.interpolation_tokens)
            .filter_map(|mut token| {
                token.span = project(token.span)?;
                (!token.span.is_empty()).then_some(token)
            }),
    );
    Ok(expr)
}

pub(super) fn build_string_interpolation_diagnostic(
    code: &str,
    message: &str,
) -> FrontendDiagnostic {
    FrontendDiagnostic::new(message)
        .with_code(code)
        .with_domain(DiagnosticDomain::Parser)
        .with_severity(DiagnosticSeverity::Error)
        .with_recoverability(Recoverability::Fatal)
}

fn normalize_segments(
    segments: &mut [InterpolatedStringSegment],
    diagnostics: &mut InterpolationInput<'_>,
) {
    for segment in segments {
        if let InterpolatedStringSegment::Expr { expr: inner } = segment {
            normalize_expr_string_interpolation(inner, diagnostics);
        }
    }
}

fn normalize_call(callee: &mut Expr, args: &mut [Expr], diagnostics: &mut InterpolationInput<'_>) {
    normalize_expr_string_interpolation(callee, diagnostics);
    let skip_first_arg = expr_is_format_template_context(callee);
    let printf = matches!(&callee.kind, ExprKind::Identifier(ident) if ident.name == "printf");
    for (index, arg) in args.iter_mut().enumerate() {
        if index == 0 {
            if skip_first_arg {
                continue;
            }
            if printf
                && matches!(
                    &arg.kind,
                    ExprKind::Literal(Literal {
                        value: LiteralKind::String {
                            string_kind: StringKind::Normal | StringKind::Multiline,
                            ..
                        }
                    })
                )
            {
                normalize_literal_kind(&mut arg.kind, arg.span, true, diagnostics);
                continue;
            }
        }
        normalize_expr_string_interpolation(arg, diagnostics);
    }
}

fn normalize_if_branches(
    condition: &mut Expr,
    then_branch: &mut Expr,
    else_branch: &mut Option<Box<Expr>>,
    diagnostics: &mut InterpolationInput<'_>,
) {
    normalize_expr_string_interpolation(condition, diagnostics);
    normalize_expr_string_interpolation(then_branch, diagnostics);
    if let Some(else_branch) = else_branch {
        normalize_expr_string_interpolation(else_branch, diagnostics);
    }
}

fn normalize_match_arms(
    target: &mut Expr,
    arms: &mut [MatchArm],
    diagnostics: &mut InterpolationInput<'_>,
) {
    normalize_expr_string_interpolation(target, diagnostics);
    for arm in arms {
        if let Some(guard) = &mut arm.guard {
            normalize_expr_string_interpolation(guard, diagnostics);
        }
        normalize_expr_string_interpolation(&mut arm.body, diagnostics);
    }
}

fn normalize_handler(handle: &mut HandleExpr, diagnostics: &mut InterpolationInput<'_>) {
    normalize_expr_string_interpolation(&mut handle.target, diagnostics);
    for entry in &mut handle.handler.entries {
        match entry {
            HandlerEntry::Operation { body, .. } | HandlerEntry::Return { body, .. } => {
                normalize_expr_string_interpolation(body, diagnostics);
            }
        }
    }
}

fn normalize_block(
    statements: &mut [Stmt],
    defers: &mut [Expr],
    diagnostics: &mut InterpolationInput<'_>,
) {
    for stmt in statements {
        match &mut stmt.kind {
            StmtKind::Decl { decl } => normalize_decl_string_interpolation(decl, diagnostics),
            StmtKind::Expr { expr } | StmtKind::Defer { expr } => {
                normalize_expr_string_interpolation(expr, diagnostics)
            }
            StmtKind::Expect { condition } | StmtKind::Require { condition } => {
                normalize_expr_string_interpolation(condition, diagnostics)
            }
            StmtKind::Assign { target, value } => {
                normalize_expr_string_interpolation(target, diagnostics);
                normalize_expr_string_interpolation(value, diagnostics);
            }
        }
    }
    for defer in defers {
        normalize_expr_string_interpolation(defer, diagnostics);
    }
}

fn normalize_llvm_inputs(ir: &mut LlvmIrExpr, diagnostics: &mut InterpolationInput<'_>) {
    for input in &mut ir.inputs {
        normalize_expr_string_interpolation(input, diagnostics);
    }
}

fn normalize_literal_kind(
    kind: &mut ExprKind,
    span: Span,
    printf_template: bool,
    diagnostics: &mut InterpolationInput<'_>,
) {
    let ExprKind::Literal(Literal {
        value: LiteralKind::String { value, string_kind },
    }) = kind
    else {
        return;
    };

    let offsets = diagnostics
        .source
        .get(span.start as usize..span.end as usize)
        .and_then(|lexeme| string_source_offsets(lexeme, value, string_kind));
    let literal_braces = offsets
        .as_ref()
        .map_or(&[][..], |map| map.literal_braces.as_slice());
    match scan_interpolation_with_literal_braces(value.as_str(), literal_braces) {
        // 補間式を持たない場合も、走査した二重波括弧の変換を保持する。
        // printf の書式は後段で解釈するため、ここでは復号しない。
        Ok(Some(mut segments)) if matches!(segments.as_slice(), [InterpolationSegmentDraft::Text(_)]) => {
            if let (false, Some(InterpolationSegmentDraft::Text(decoded))) = (printf_template, segments.pop()) {
                *value = decoded;
            }
        }
        Ok(Some(segments)) if printf_template && segments.iter().any(|segment| {
            matches!(segment, InterpolationSegmentDraft::Expr { source, .. } if source.starts_with(':'))
        }) => {}
        Ok(Some(segments)) => {
            let mut normalized = Vec::new();
            let mut invalid = false;
            for segment in segments {
                match segment {
                    InterpolationSegmentDraft::Text(value) => {
                        normalized.push(InterpolatedStringSegment::Text { value });
                    }
                    InterpolationSegmentDraft::Expr { source, offset } => {
                        let to_source = |position| {
                            let relative = offsets.as_ref()?.offset(offset + position);
                            u32::try_from(span.start as usize + relative).ok()
                        };
                        match parse_interpolation_expr(
                            &source,
                            span,
                            to_source,
                            diagnostics.tokens,
                            diagnostics.syntax_recovery,
                        ) {
                            Ok(inner) => normalized.push(InterpolatedStringSegment::Expr {
                                expr: Box::new(inner),
                            }),
                            Err(diagnostic) => {
                                diagnostics.diagnostics.push(diagnostic);
                                invalid = true;
                            }
                        }
                    }
                }
            }
            if !invalid {
                *kind = ExprKind::InterpolatedString {
                    segments: normalized,
                    string_kind: string_kind.clone(),
                };
            }
        }
        Ok(None) => {}
        Err(_) if printf_template => {}
        Err(diagnostic) => {
            diagnostics.diagnostics.push(diagnostic.with_span(span));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::ast::{
        AsmExpr, AsmOperand, AsmOperandMode, AsmTemplate, HandlerDecl, Ident, Pattern, PatternKind,
        TypeAnnot, TypeKind, Visibility,
    };
    use serde_json::Value;

    #[test]
    fn escaped_braces_keep_string_literals_and_format_templates_distinct() {
        let parsed = ParserDriver::parse(
            r#"fn normal() = "{{a}}"
fn multi() = """{{a}}"""
fn raw() = r"{{a}}"
fn template() = printf("{{a}}")
fn unicode() = "\u{7B}\u{7B}{{a}}""#,
        );
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let functions = parsed.value.expect("AST").functions;
        for (function, expected) in functions.iter().zip(["{a}", "{a}", "{{a}}", "{{a}}", "{{{a}"]) {
            let expression = match &function.body.kind {
                ExprKind::Call { args, .. } => &args[0],
                _ => &function.body,
            };
            assert!(matches!(&expression.kind, ExprKind::Literal(Literal {
                value: LiteralKind::String { value, .. },
            }) if value == expected), "{expression:?}");
        }
    }

    #[test]
    fn unicode_escaped_braces_are_text_with_or_without_interpolation() {
        let parsed = ParserDriver::parse(
            r#"fn braces() = "\u{7B}\u{7D}"
fn mixed() = "例\u{7B}{42}\u{7D}""#,
        );
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let functions = parsed.value.expect("AST").functions;
        let ExprKind::Literal(Literal {
            value: LiteralKind::String { value, .. },
        }) = &functions[0].body.kind
        else {
            panic!("通常文字列を保持する");
        };
        assert_eq!(value, "{}");
        let ExprKind::InterpolatedString { segments, .. } = &functions[1].body.kind else {
            panic!("補間を保持する");
        };
        assert!(matches!(segments.as_slice(), [
            InterpolatedStringSegment::Text { value: first },
            InterpolatedStringSegment::Expr { .. },
            InterpolatedStringSegment::Text { value: last },
        ] if first == "例{" && last == "}"));
    }

    fn count_interpolated(value: &Value) -> usize {
        match value {
            Value::Object(object) => {
                usize::from(
                    object.get("kind").and_then(Value::as_str) == Some("interpolated_string"),
                ) + object.values().map(count_interpolated).sum::<usize>()
            }
            Value::Array(items) => items.iter().map(count_interpolated).sum(),
            _ => 0,
        }
    }
    #[test]
    fn compound_branches_normalize_all_children_without_diagnostics() {
        let span = Span::new(1, 2);
        let child = Expr::string("前{1}後", span);
        let ident = |name: &str| Ident {
            name: name.into(),
            span,
        };
        let cases = vec![
            (
                "segments",
                1,
                Expr::interpolated_string(
                    vec![
                        InterpolatedStringSegment::Text {
                            value: "prefix".into(),
                        },
                        InterpolatedStringSegment::Expr {
                            expr: Box::new(child.clone()),
                        },
                    ],
                    StringKind::Normal,
                    span,
                ),
            ),
            (
                "call",
                3,
                Expr::call(child.clone(), vec![child.clone(), child.clone()], span),
            ),
            (
                "if",
                3,
                Expr::if_else(child.clone(), child.clone(), child.clone(), span),
            ),
            (
                "while",
                2,
                Expr {
                    span,
                    kind: ExprKind::While {
                        pattern: None,
                        condition: Box::new(child.clone()),
                        body: Box::new(child.clone()),
                    },
                },
            ),
            (
                "block",
                2,
                Expr {
                    span,
                    kind: ExprKind::Block {
                        comptime: false,
                        attrs: Vec::new(),
                        statements: vec![Stmt {
                            terminated_with_semicolon: false,
                            span,
                            kind: StmtKind::Expr {
                                expr: Box::new(child.clone()),
                            },
                        }],
                        defers: vec![child.clone()],
                    },
                },
            ),
            (
                "handler",
                3,
                Expr {
                    span,
                    kind: ExprKind::Handle {
                        handle: HandleExpr {
                            target: Box::new(child.clone()),
                            with_keyword: true,
                            handler: HandlerDecl {
                                name: ident("H"),
                                span,
                                entries: vec![
                                    HandlerEntry::Operation {
                                        attrs: Vec::new(),
                                        name: ident("op"),
                                        params: Vec::new(),
                                        body: child.clone(),
                                        span,
                                    },
                                    HandlerEntry::Return {
                                        value_ident: ident("value"),
                                        body: child.clone(),
                                        span,
                                    },
                                ],
                            },
                        },
                    },
                },
            ),
            (
                "asm",
                2,
                Expr {
                    span,
                    kind: ExprKind::Asm(AsmExpr {
                        operands: [child.clone(), child.clone()]
                            .map(|value| AsmOperand {
                                name: None,
                                mode: AsmOperandMode::Value,
                                value,
                                register: None,
                                implicit: false,
                            })
                            .into(),
                        results: Vec::new(),
                        scratch: Vec::new(),
                        clobbers: Vec::new(),
                        options: Vec::new(),
                        template: AsmTemplate::default(),
                    }),
                },
            ),
            (
                "match",
                3,
                Expr {
                    span,
                    kind: ExprKind::Match {
                        target: Box::new(child.clone()),
                        arms: vec![MatchArm {
                            requires_exit: false,
                            pattern: Pattern {
                                kind: PatternKind::Wildcard,
                                span,
                            },
                            guard: Some(child.clone()),
                            guard_used_if: false,
                            body: child.clone(),
                            alias: Some(ident("arm_alias")),
                            span,
                        }],
                    },
                },
            ),
            (
                "llvm",
                2,
                Expr {
                    span,
                    kind: ExprKind::LlvmIr(LlvmIrExpr {
                        result_type: TypeAnnot {
                            kind: TypeKind::Ident { name: ident("Int") },
                            annotation_kind: None,
                            span,
                        },
                        template: "ret i64 0".into(),
                        inputs: vec![child.clone(), child.clone()],
                    }),
                },
            ),
        ];
        for (name, count, mut expr) in cases {
            let mut diagnostics = Vec::new();
            normalize_expr_string_interpolation(
                &mut expr,
                &mut InterpolationInput {
                    source: "",
                    diagnostics: &mut diagnostics,
                    tokens: &mut Vec::new(),
                    syntax_recovery: SyntaxRecoveryMode::Collect,
                },
            );
            assert!(diagnostics.is_empty(), "{name}: {diagnostics:?}");
            assert_eq!(expr.span, span, "{name}");
            assert_eq!(
                count_interpolated(&serde_json::to_value(expr).unwrap()),
                count + usize::from(name == "segments"),
                "{name}"
            );
        }
    }
    #[test]
    fn raw_format_and_failed_segments_keep_original_kind_and_diagnostic_order() {
        let span = Span::new(1, 2);
        let mut raw = Expr::literal(
            Literal {
                value: LiteralKind::String {
                    value: "{".into(),
                    string_kind: StringKind::Raw,
                },
            },
            span,
        );
        let mut diagnostics = Vec::new();
        normalize_expr_string_interpolation(
            &mut raw,
            &mut InterpolationInput {
                source: "",
                diagnostics: &mut diagnostics,
                tokens: &mut Vec::new(),
                syntax_recovery: SyntaxRecoveryMode::Collect,
            },
        );
        assert!(diagnostics.is_empty());
        assert!(matches!(raw.kind, ExprKind::Literal(_)));

        let mut formatted = Expr::call(
            Expr::identifier(Ident {
                name: "format".into(),
                span,
            }),
            vec![Expr::string("{", span), Expr::string("{1}", span)],
            span,
        );
        normalize_expr_string_interpolation(
            &mut formatted,
            &mut InterpolationInput {
                source: "",
                diagnostics: &mut diagnostics,
                tokens: &mut Vec::new(),
                syntax_recovery: SyntaxRecoveryMode::Collect,
            },
        );
        assert!(diagnostics.is_empty());
        let ExprKind::Call { args, .. } = formatted.kind else {
            panic!("callを保持");
        };
        assert!(matches!(args[0].kind, ExprKind::Literal(_)));
        assert!(matches!(args[1].kind, ExprKind::InterpolatedString { .. }));

        let mut invalid = Expr::call(
            Expr::identifier(Ident {
                name: "invoke".into(),
                span,
            }),
            vec![
                Expr::string("{", Span::new(10, 11)),
                Expr::string("{}", Span::new(20, 21)),
                Expr::string("}", Span::new(30, 31)),
            ],
            span,
        );
        normalize_expr_string_interpolation(
            &mut invalid,
            &mut InterpolationInput {
                source: "",
                diagnostics: &mut diagnostics,
                tokens: &mut Vec::new(),
                syntax_recovery: SyntaxRecoveryMode::Collect,
            },
        );
        assert_eq!(
            diagnostics
                .iter()
                .map(|d| d.code.as_deref())
                .collect::<Vec<_>>(),
            vec![
                Some("language.string.interpolation_unclosed"),
                Some("language.string.interpolation_invalid_escape"),
                Some("language.string.interpolation_invalid_escape")
            ]
        );
        assert_eq!(
            diagnostics
                .iter()
                .map(|d| d.primary_span())
                .collect::<Vec<_>>(),
            vec![
                Some(Span::new(10, 11)),
                Some(Span::new(20, 21)),
                Some(Span::new(30, 31))
            ]
        );
        let ExprKind::Call { args, .. } = invalid.kind else {
            panic!("callを保持");
        };
        assert!(args
            .iter()
            .all(|arg| matches!(arg.kind, ExprKind::Literal(_))));

        diagnostics.clear();
        let mut mixed = Expr::string("{1}{let}{2}", span);
        normalize_expr_string_interpolation(
            &mut mixed,
            &mut InterpolationInput {
                source: "",
                diagnostics: &mut diagnostics,
                tokens: &mut Vec::new(),
                syntax_recovery: SyntaxRecoveryMode::Collect,
            },
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics[0].code.as_deref(),
            Some("parser.syntax.expected_tokens")
        );
        assert_eq!(diagnostics[0].primary_span(), Some(span));
        assert_eq!(diagnostics[0].recoverability, Recoverability::Fatal);
        assert!(matches!(mixed.kind, ExprKind::Literal(_)));
    }

    #[test]
    fn block_statements_and_declaration_initializers_keep_full_traversal() {
        let span = Span::new(1, 2);
        let value = || Expr::string("{1}", span);
        let declaration = Decl {
            attrs: Vec::new(),
            visibility: Visibility::Private,
            span,
            kind: DeclKind::Let {
                comptime: false,
                pattern: Pattern {
                    kind: PatternKind::Wildcard,
                    span,
                },
                value: value(),
                type_annotation: None,
            },
        };
        let kinds = vec![
            StmtKind::Decl {
                decl: Box::new(declaration),
            },
            StmtKind::Expr {
                expr: Box::new(value()),
            },
            StmtKind::Defer {
                expr: Box::new(value()),
            },
            StmtKind::Expect {
                condition: Box::new(value()),
            },
            StmtKind::Require {
                condition: Box::new(value()),
            },
            StmtKind::Assign {
                target: Box::new(value()),
                value: Box::new(value()),
            },
        ];
        let statements = kinds
            .into_iter()
            .map(|kind| Stmt {
                kind,
                span,
                terminated_with_semicolon: false,
            })
            .collect();
        let mut expr = Expr {
            span,
            kind: ExprKind::Block {
                comptime: false,
                attrs: Vec::new(),
                statements,
                defers: vec![value()],
            },
        };
        let mut diagnostics = Vec::new();
        normalize_expr_string_interpolation(
            &mut expr,
            &mut InterpolationInput {
                source: "",
                diagnostics: &mut diagnostics,
                tokens: &mut Vec::new(),
                syntax_recovery: SyntaxRecoveryMode::Collect,
            },
        );
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(count_interpolated(&serde_json::to_value(expr).unwrap()), 8);
    }
    #[test]
    fn public_interpolation_expression_keeps_inner_byte_ranges_after_escapes() {
        let source = r#"fn main() = "🍎\u{7B}prefix{  1 + 2  }suffix""#;
        let parsed = crate::parser::ParserDriver::parse(source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let module = parsed.value.expect("正常補間のAST");
        let expr = &module.functions[0].body;
        let expected = Span::new(source.find('"').unwrap() as u32, source.len() as u32);
        assert_eq!(expr.span, expected);
        let ExprKind::InterpolatedString { segments, .. } = &expr.kind else {
            panic!("補間ASTへ正規化");
        };
        assert_eq!(segments.len(), 3);
        let InterpolatedStringSegment::Expr { expr: inner } = &segments[1] else {
            panic!("中央の式segment");
        };
        let text = |span: Span| &source[span.start as usize..span.end as usize];
        assert_eq!(text(inner.span), "1 + 2");
        let ExprKind::Binary { left, right, .. } = &inner.kind else {
            panic!("補間内binary AST");
        };
        assert_eq!(text(left.span), "1");
        assert_eq!(text(right.span), "2");
    }
}
