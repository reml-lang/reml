//! Normalizes nested match expressions using borrowed source and mutable AST nodes, preserving visitation and arm relocation order.

use super::ast::{
    Decl, DeclKind, Expr, ExprKind, HandlerEntry, ImplItem, InterpolatedStringSegment, LiteralKind,
    MatchArm, Module, ModuleBody, Stmt, StmtKind, TraitItemKind,
};
use super::{build_diagnostic_from_error, format_simple_error, span_to_range};
use crate::diagnostic::FrontendDiagnostic;
use crate::token::{Token, TokenKind};
use crate::Span;
use crate::parser::parse_error::Simple;
use chumsky::error::Error;

struct MatchSource<'a> {
    text: &'a str,
    tokens: &'a [Token],
    diagnostics: Vec<FrontendDiagnostic>,
}

impl MatchSource<'_> {
    fn is_if_let(&self, span: Span) -> bool {
        let index = self.tokens.partition_point(|token| token.span.start < span.start);
        self.tokens.get(index).is_some_and(|token| {
            // `let ... else` から作った照合も、書かれた枝を持たないので組み替えない。
            token.span.start == span.start
                && matches!(token.kind, TokenKind::KeywordIf | TokenKind::KeywordLet)
        })
    }

    fn has_braced_arms(&self, first_arm: &MatchArm) -> bool {
        // The first arm follows `{` in the brace form or `with` in the with form.
        // This identifies the delimiter independently of a trailing block or braces in strings and comments.
        let start = self.arm_start_index(first_arm);
        self.tokens[..start]
            .iter()
            .rev()
            .find(|token| token.kind != TokenKind::Whitespace)
            .is_some_and(|token| token.kind == TokenKind::LBrace)
    }

    /// 内側の `match` が読んだ `arm` が、`outer` から始まるアームの次のアームか。
    /// 括弧の中で始まるアームは、字下げによらず内側に属する。
    fn returns_to_outer(&self, arm: &MatchArm, outer: usize) -> bool {
        let start = arm.pattern.span.start as usize;
        if indentation_at(self.text, start) > indentation_at(self.text, outer) {
            return false;
        }
        let from = self
            .tokens
            .partition_point(|token| (token.span.start as usize) < outer);
        let mut depth = 0i32;
        for token in &self.tokens[from..self.arm_start_index(arm)] {
            match token.kind {
                TokenKind::LBrace | TokenKind::LParen | TokenKind::LBracket => depth += 1,
                TokenKind::RBrace | TokenKind::RParen | TokenKind::RBracket => depth -= 1,
                _ => {}
            }
        }
        depth <= 0
    }

    fn arm_start_index(&self, arm: &MatchArm) -> usize {
        self.tokens
            .partition_point(|token| token.span.start < arm.span.start)
    }

    fn require_leading_bar(&mut self, arm: &MatchArm) {
        if let Some(token) = self
            .tokens
            .get(self.arm_start_index(arm))
            .filter(|token| token.kind != TokenKind::Bar)
        {
            let error = Simple::expected_input_found(
                span_to_range(token.span),
                [Some(TokenKind::Bar)],
                Some(token.kind),
            );
            self.diagnostics.push(build_diagnostic_from_error(
                Some(token.span),
                format_simple_error(&error),
            ));
        }
    }
}

pub(super) fn normalize_nested_match_arms(
    module: &mut Module,
    text: &str,
    tokens: &[Token],
) -> Vec<FrontendDiagnostic> {
    let mut source = MatchSource {
        text,
        tokens,
        diagnostics: Vec::new(),
    };
    for function in &mut module.functions {
        normalize_expr_nested_match_arms(&mut function.body, &mut source);
    }
    for active_pattern in &mut module.active_patterns {
        normalize_expr_nested_match_arms(&mut active_pattern.body, &mut source);
    }
    for decl in &mut module.decls {
        normalize_decl_nested_match_arms(decl, &mut source);
    }
    for expr in &mut module.exprs {
        normalize_expr_nested_match_arms(expr, &mut source);
    }
    source.diagnostics
}

fn normalize_decl_nested_match_arms(decl: &mut Decl, source: &mut MatchSource<'_>) {
    match &mut decl.kind {
        DeclKind::Let { value, .. }
        | DeclKind::Var { value, .. }
        | DeclKind::Const { value, .. } => {
            normalize_expr_nested_match_arms(value, source);
        }
        DeclKind::Module(module_decl) => {
            normalize_module_body_nested_match_arms(&mut module_decl.body, source)
        }
        DeclKind::Test(decl) => normalize_expr_nested_match_arms(&mut decl.body, source),
        DeclKind::Handler(handler) => {
            for entry in &mut handler.entries {
                match entry {
                    HandlerEntry::Operation { body, .. } | HandlerEntry::Return { body, .. } => {
                        normalize_expr_nested_match_arms(body, source);
                    }
                }
            }
        }
        DeclKind::Impl(impl_decl) => {
            for item in &mut impl_decl.items {
                match item {
                    ImplItem::Function(function) => {
                        normalize_expr_nested_match_arms(&mut function.body, source)
                    }
                    ImplItem::Decl(decl) => normalize_decl_nested_match_arms(decl, source),
                }
            }
        }
        DeclKind::Trait(trait_decl) => {
            for item in &mut trait_decl.items {
                if let TraitItemKind::Function {
                    default_body: Some(body),
                    ..
                } = &mut item.kind
                {
                    normalize_expr_nested_match_arms(body, source);
                }
            }
        }
        DeclKind::Fn { .. }
        | DeclKind::Effect(_)
        | DeclKind::Type { .. }
        | DeclKind::Struct(_)
        | DeclKind::Enum(_)
        | DeclKind::Extern { .. } => {}
    }
}

fn normalize_module_body_nested_match_arms(body: &mut ModuleBody, source: &mut MatchSource<'_>) {
    for function in &mut body.functions {
        normalize_expr_nested_match_arms(&mut function.body, source);
    }
    for active_pattern in &mut body.active_patterns {
        normalize_expr_nested_match_arms(&mut active_pattern.body, source);
    }
    for decl in &mut body.decls {
        normalize_decl_nested_match_arms(decl, source);
    }
    for expr in &mut body.exprs {
        normalize_expr_nested_match_arms(expr, source);
    }
}

fn normalize_stmt_nested_match_arms(stmt: &mut Stmt, source: &mut MatchSource<'_>) {
    match &mut stmt.kind {
        StmtKind::Decl { decl } => normalize_decl_nested_match_arms(decl, source),
        StmtKind::Expr { expr } | StmtKind::Defer { expr } => {
            normalize_expr_nested_match_arms(expr, source);
        }
        StmtKind::Expect { condition } | StmtKind::Require { condition } => {
            normalize_expr_nested_match_arms(condition, source);
        }
        StmtKind::Assign { target, value } => {
            normalize_expr_nested_match_arms(target, source);
            normalize_expr_nested_match_arms(value, source);
        }
    }
}

fn normalize_expr_nested_match_arms(expr: &mut Expr, source: &mut MatchSource<'_>) {
    match &mut expr.kind {
        ExprKind::Literal(literal) => match &mut literal.value {
            LiteralKind::Tuple { elements }
            | LiteralKind::Array { elements }
            | LiteralKind::Buffer { elements }
            | LiteralKind::Set { elements } => {
                for element in elements {
                    normalize_expr_nested_match_arms(element, source);
                }
            }
            LiteralKind::Repeat { value, .. } => normalize_expr_nested_match_arms(value, source),
            LiteralKind::Record { fields, .. } => {
                for field in fields {
                    normalize_expr_nested_match_arms(&mut field.value, source);
                }
            }
            _ => {}
        },
        ExprKind::InterpolatedString { segments, .. } => normalize_segments(segments, source),
        ExprKind::Match { target, arms } => {
            normalize_expr_nested_match_arms(target, source);
            if source.is_if_let(expr.span) {
                // if let の枝は波括弧で閉じるため、内側のアームを移さない。
                for arm in arms {
                    normalize_expr_nested_match_arms(&mut arm.body, source);
                }
            } else {
                normalize_match_arms_with_indentation(arms, source);
            }
        }
        ExprKind::Call { callee, args } => normalize_call_args(callee, args, source),
        ExprKind::PerformCall { call } => {
            normalize_expr_nested_match_arms(&mut call.argument, source)
        }
        ExprKind::Resume { value }
        | ExprKind::Lambda { body: value, .. }
        | ExprKind::Scope { body: value, .. }
        | ExprKind::Loop { body: value }
        | ExprKind::Unsafe { body: value }
        | ExprKind::Defer { body: value }
        | ExprKind::EffectBlock { body: value, .. }
        | ExprKind::Unary { expr: value, .. }
        | ExprKind::AsCast { expr: value, .. }
        | ExprKind::Rec { expr: value }
        | ExprKind::Propagate { expr: value, .. }
        | ExprKind::Return { value: Some(value) }
        | ExprKind::Spawn { expr: value }
        | ExprKind::Join { expr: value }
        | ExprKind::Yield { expr: value }
        | ExprKind::Break { value: Some(value) } => normalize_expr_nested_match_arms(value, source),
        ExprKind::Race { arms } => {
            for expr in arms.iter_mut().flat_map(|arm| arm.expressions_mut()) {
                normalize_expr_nested_match_arms(expr, source);
            }
        }
        ExprKind::Pipe { left, right, .. } | ExprKind::Binary { left, right, .. } => {
            normalize_expr_nested_match_arms(left, source);
            normalize_expr_nested_match_arms(right, source);
        }
        ExprKind::RecordUpdate { target, fields } => {
            normalize_expr_nested_match_arms(target, source);
            for field in fields {
                normalize_expr_nested_match_arms(&mut field.value, source);
            }
        }
        ExprKind::FieldAccess { target, .. } | ExprKind::TupleAccess { target, .. } => {
            normalize_expr_nested_match_arms(target, source);
        }
        ExprKind::Index { target, index } => {
            normalize_expr_nested_match_arms(target, source);
            normalize_expr_nested_match_arms(index, source);
        }
        ExprKind::IfElse {
            condition,
            then_branch,
            else_branch,
        } => normalize_if_branches(condition, then_branch, else_branch, source),
        ExprKind::While {
            condition, body, ..
        } => {
            normalize_expr_nested_match_arms(condition, source);
            normalize_expr_nested_match_arms(body, source);
        }
        ExprKind::For { start, end, .. } => {
            normalize_expr_nested_match_arms(start, source);
            normalize_expr_nested_match_arms(end, source);
        }
        ExprKind::Block {
            statements, defers, ..
        } => normalize_block_contents(statements, defers, source),
        ExprKind::Handle { handle } => {
            normalize_expr_nested_match_arms(&mut handle.target, source);
            normalize_handler_entries(&mut handle.handler.entries, source);
        }
        ExprKind::Asm(asm) => {
            for operand in &mut asm.operands {
                normalize_expr_nested_match_arms(&mut operand.value, source);
            }
        }
        ExprKind::LlvmIr(ir) => {
            for input in &mut ir.inputs {
                normalize_expr_nested_match_arms(input, source);
            }
        }
        ExprKind::Return { value: None }
        | ExprKind::Break { value: None }
        | ExprKind::Continue
        | ExprKind::FixityLiteral(_)
        | ExprKind::Identifier(_)
        | ExprKind::ModulePath(_)
        | ExprKind::TypeSelection { .. }
        | ExprKind::WitnessSelection { .. }
        | ExprKind::Assign { .. } => {}
    }
}

fn normalize_match_arms_with_indentation(arms: &mut Vec<MatchArm>, source: &mut MatchSource<'_>) {
    let mut index = 0;
    while index < arms.len() {
        if let Some(guard) = arms[index].guard.as_mut() {
            normalize_expr_nested_match_arms(guard, source);
        }

        let outer = arms[index].pattern.span.start as usize;
        let spilled = spill_nested_match_arms(&mut arms[index].body, source, outer);

        if let Some(mut spilled_arms) = spilled {
            // Apply the outer brace form's rules to arms initially consumed by the inner with expression.
            if source.has_braced_arms(&arms[0]) {
                for arm in &spilled_arms {
                    source.require_leading_bar(arm);
                }
            }
            arms.splice(index + 1..index + 1, spilled_arms.drain(..));
        }
        index += 1;
    }
}

/// アームの本体の末尾をたどり、そこにある `match … with` が読み過ぎた、外側のアームを取り出す。
fn spill_nested_match_arms(
    expr: &mut Expr,
    source: &mut MatchSource<'_>,
    outer: usize,
) -> Option<Vec<MatchArm>> {
    let is_if_let = matches!(expr.kind, ExprKind::Match { .. }) && source.is_if_let(expr.span);
    match &mut expr.kind {
        // `if let` の最後の枝は `else` の側なので、その本体だけが外側のアームへ続きうる。
        ExprKind::Match { target, arms } if is_if_let => {
            normalize_expr_nested_match_arms(target, source);
            let (last, rest) = arms.split_last_mut()?;
            for arm in rest {
                normalize_expr_nested_match_arms(&mut arm.body, source);
            }
            spill_nested_match_arms(&mut last.body, source, outer)
        }
        ExprKind::Match {
            target,
            arms: inner_arms,
        } => {
            normalize_expr_nested_match_arms(target, source);
            normalize_match_arms_with_indentation(inner_arms, source);
            if inner_arms
                .first()
                .is_some_and(|arm| source.has_braced_arms(arm))
            {
                return None;
            }
            let split_index = inner_arms
                .iter()
                .position(|arm| source.returns_to_outer(arm, outer));
            split_index.map(|split| inner_arms.split_off(split))
        }
        ExprKind::Block {
            statements, defers, ..
        } => {
            for stmt in statements.iter_mut() {
                normalize_stmt_nested_match_arms(stmt, source);
            }
            for defer in defers.iter_mut() {
                normalize_expr_nested_match_arms(defer, source);
            }
            let tail_expr = statements
                .last_mut()
                .filter(|stmt| !stmt.terminated_with_semicolon)
                .and_then(|stmt| match &mut stmt.kind {
                    StmtKind::Expr { expr } | StmtKind::Assign { value: expr, .. } => Some(expr),
                    _ => None,
                });
            tail_expr.and_then(|expr| spill_nested_match_arms(expr, source, outer))
        }
        ExprKind::IfElse {
            condition,
            then_branch,
            else_branch,
        } => {
            normalize_expr_nested_match_arms(condition, source);
            let tail = match else_branch {
                Some(else_branch) => {
                    normalize_expr_nested_match_arms(then_branch, source);
                    else_branch
                }
                None => then_branch,
            };
            spill_nested_match_arms(tail, source, outer)
        }
        ExprKind::Binary {
            left: head,
            right: tail,
            ..
        }
        | ExprKind::Pipe {
            left: head,
            right: tail,
            ..
        }
        | ExprKind::While {
            condition: head,
            body: tail,
            ..
        }
        | ExprKind::For {
            start: head,
            end: tail,
            ..
        } => {
            normalize_expr_nested_match_arms(head, source);
            spill_nested_match_arms(tail, source, outer)
        }
        ExprKind::Lambda { body: tail, .. }
        | ExprKind::Scope { body: tail, .. }
        | ExprKind::Loop { body: tail }
        | ExprKind::Unsafe { body: tail }
        | ExprKind::Defer { body: tail }
        | ExprKind::Unary { expr: tail, .. }
        | ExprKind::Rec { expr: tail }
        | ExprKind::Propagate { expr: tail, .. }
        | ExprKind::Return { value: Some(tail) }
        | ExprKind::Spawn { expr: tail }
        | ExprKind::Join { expr: tail }
        | ExprKind::Yield { expr: tail }
        | ExprKind::Break { value: Some(tail) } => spill_nested_match_arms(tail, source, outer),
        _ => {
            normalize_expr_nested_match_arms(expr, source);
            None
        }
    }
}

fn indentation_at(source: &str, offset: usize) -> usize {
    let offset = offset.min(source.len());
    let line_start = source[..offset].rfind('\n').map(|pos| pos + 1).unwrap_or(0);
    source[line_start..offset].chars().count()
}

fn normalize_segments(segments: &mut [InterpolatedStringSegment], source: &mut MatchSource<'_>) {
    for segment in segments {
        if let InterpolatedStringSegment::Expr { expr } = segment {
            normalize_expr_nested_match_arms(expr, source);
        }
    }
}

fn normalize_call_args(callee: &mut Expr, args: &mut [Expr], source: &mut MatchSource<'_>) {
    normalize_expr_nested_match_arms(callee, source);
    for arg in args {
        normalize_expr_nested_match_arms(arg, source);
    }
}

fn normalize_if_branches(
    condition: &mut Expr,
    then_branch: &mut Expr,
    else_branch: &mut Option<Box<Expr>>,
    source: &mut MatchSource<'_>,
) {
    normalize_expr_nested_match_arms(condition, source);
    normalize_expr_nested_match_arms(then_branch, source);
    if let Some(branch) = else_branch {
        normalize_expr_nested_match_arms(branch, source);
    }
}

fn normalize_block_contents(
    statements: &mut [Stmt],
    defers: &mut [Expr],
    source: &mut MatchSource<'_>,
) {
    for stmt in statements {
        normalize_stmt_nested_match_arms(stmt, source);
    }
    for defer in defers {
        normalize_expr_nested_match_arms(defer, source);
    }
}

fn normalize_handler_entries(entries: &mut [HandlerEntry], source: &mut MatchSource<'_>) {
    for entry in entries {
        match entry {
            HandlerEntry::Operation { body, .. } | HandlerEntry::Return { body, .. } => {
                normalize_expr_nested_match_arms(body, source);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::ast::{
        AsmExpr, AsmOperand, AsmOperandMode, AsmTemplate, HandleExpr, HandlerDecl, Ident, Pattern,
        PatternKind, StringKind,
    };
    use crate::span::Span;
    use serde_json::Value;

    fn arm(start: u32, body: Expr) -> MatchArm {
        let span = Span::new(start, start + 1);
        MatchArm {
            pattern: Pattern {
                kind: PatternKind::Wildcard,
                span,
            },
            guard: None,
            guard_used_if: false,
            body,
            alias: None,
            span,
            requires_exit: false,
        }
    }

    fn spilled_child() -> Expr {
        let leaf = Expr::int(1, "1".into(), Span::new(0, 1));
        let inner = Expr {
            span: Span::new(4, 14),
            kind: ExprKind::Match {
                target: Box::new(leaf.clone()),
                arms: vec![arm(8, leaf.clone()), arm(12, leaf.clone())],
            },
        };
        Expr {
            span: Span::new(0, 14),
            kind: ExprKind::Match {
                target: Box::new(leaf),
                arms: vec![arm(2, inner)],
            },
        }
    }

    fn match_pattern_positions(value: &Value, output: &mut Vec<Vec<u64>>) {
        match value {
            Value::Object(object) => {
                if object.get("kind").and_then(Value::as_str) == Some("match") {
                    output.push(
                        object["arms"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|arm| arm["pattern"]["span"]["start"].as_u64().unwrap())
                            .collect(),
                    );
                }
                for value in object.values() {
                    match_pattern_positions(value, output);
                }
            }
            Value::Array(items) => {
                for item in items {
                    match_pattern_positions(item, output);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn compound_branches_normalize_every_child_and_preserve_spilled_pattern_spans() {
        let span = Span::new(0, 14);
        let child = spilled_child();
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
                        operands: [child.clone(), child]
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
        ];
        for (name, count, mut expr) in cases {
            normalize_expr_nested_match_arms(
                &mut expr,
                &mut MatchSource {
                    text: "| _\n  | _\n| _\n",
                    tokens: &[],
                    diagnostics: Vec::new(),
                },
            );
            assert_eq!(expr.span, span, "{name}");
            let mut actual = Vec::new();
            match_pattern_positions(&serde_json::to_value(expr).unwrap(), &mut actual);
            let mut expected: Vec<_> = (0..count).flat_map(|_| [vec![2, 12], vec![8]]).collect();
            // Compare the multiset of all child spans because JSON object key order does not encode AST traversal order.
            actual.sort();
            expected.sort();
            assert_eq!(actual, expected, "{name}");
        }
    }
}
