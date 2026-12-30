//! Remaps interpolation spans while preserving the visitation order of expressions, statements, arms, and handlers.

use super::ast::{
    AsmExpr, Decl, DeclKind, Expr, ExprKind, HandleExpr, HandlerEntry, ImplItem,
    InterpolatedStringSegment, LlvmIrExpr, MatchArm, Module, ModulePath, Pattern, PatternKind,
    RelativeHead, SlicePatternItem, Stmt, StmtKind, TraitItemKind, TypeAnnot, TypeKind,
    TypeUnionVariant, VariantPayload,
};
use crate::span::Span;

/// 式の中を巡って、位置とパターンを書き換える。
pub(super) trait Rewrite {
    fn span(&self, span: Span) -> Span;
    fn pattern(&self, _: &mut Pattern) {}
}

impl<F: Fn(Span) -> Span> Rewrite for F {
    fn span(&self, span: Span) -> Span {
        self(span)
    }
}

struct Patterns<'a>(&'a dyn Fn(&mut Pattern));

impl Rewrite for Patterns<'_> {
    fn span(&self, span: Span) -> Span {
        span
    }

    fn pattern(&self, pattern: &mut Pattern) {
        (self.0)(pattern);
    }
}

/// モジュールの全てのパターンを、外側から順に書き換える。
pub fn rewrite_patterns(module: &mut Module, rewrite: &dyn Fn(&mut Pattern)) {
    let remap = &Patterns(rewrite);
    for function in &mut module.functions {
        remap_params(&mut function.params, remap);
        remap_expr_span(&mut function.body, remap);
    }
    for pattern in &mut module.active_patterns {
        remap_params(&mut pattern.params, remap);
        remap_expr_span(&mut pattern.body, remap);
    }
    rewrite_declarations(&mut module.decls, remap);
    for expr in &mut module.exprs {
        remap_expr_span(expr, remap);
    }
}

fn rewrite_declarations(declarations: &mut [Decl], remap: &Patterns<'_>) {
    for declaration in declarations {
        match &mut declaration.kind {
            DeclKind::Let { pattern, value, .. } | DeclKind::Var { pattern, value, .. } => {
                remap_pattern(pattern, remap);
                remap_expr_span(value, remap);
            }
            DeclKind::Const { value, .. } => remap_expr_span(value, remap),
            DeclKind::Test(test) => remap_expr_span(&mut test.body, remap),
            DeclKind::Trait(declaration) => {
                for item in &mut declaration.items {
                    if let TraitItemKind::Function {
                        signature,
                        default_body,
                    } = &mut item.kind
                    {
                        remap_params(&mut signature.params, remap);
                        if let Some(body) = default_body {
                            remap_expr_span(body, remap);
                        }
                    }
                }
            }
            DeclKind::Impl(implementation) => {
                for item in &mut implementation.items {
                    match item {
                        ImplItem::Function(function) => {
                            remap_params(&mut function.params, remap);
                            remap_expr_span(&mut function.body, remap);
                        }
                        ImplItem::Decl(declaration) => {
                            rewrite_declarations(std::slice::from_mut(declaration), remap);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

pub(super) fn remap_expr_span(expr: &mut Expr, remap: &impl Rewrite) {
    expr.span = remap.span(expr.span);
    match &mut expr.kind {
        ExprKind::InterpolatedString { segments, .. } => remap_segments(segments, remap),
        ExprKind::Call { callee, args } => remap_call(callee, args, remap),
        ExprKind::PerformCall { call } => {
            call.effect.span = remap.span(call.effect.span);
            remap_expr_span(&mut call.argument, remap);
        }
        ExprKind::AsCast { expr, target } => {
            remap_expr_span(expr, remap);
            remap_type(target, remap);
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
        | ExprKind::Join { expr: value } => remap_expr_span(value, remap),
        ExprKind::Pipe {
            left,
            right,
            backward_operator,
        } => {
            *backward_operator = backward_operator.map(|span| remap.span(span));
            remap_expr_span(left, remap);
            remap_expr_span(right, remap);
        }
        ExprKind::Binary { left, right, .. } => {
            remap_expr_span(left, remap);
            remap_expr_span(right, remap);
        }
        ExprKind::RecordUpdate { target, fields } => {
            remap_expr_span(target, remap);
            for field in fields {
                field.key.span = remap.span(field.key.span);
                remap_expr_span(&mut field.value, remap);
            }
        }
        ExprKind::FieldAccess { target, field, .. } => {
            remap_expr_span(target, remap);
            field.span = remap.span(field.span);
        }
        ExprKind::TupleAccess { target, .. } => remap_expr_span(target, remap),
        ExprKind::Index { target, index } => {
            remap_expr_span(target, remap);
            remap_expr_span(index, remap);
        }
        ExprKind::IfElse {
            condition,
            then_branch,
            else_branch,
        } => remap_if_branches(condition, then_branch, else_branch, remap),
        ExprKind::Race { arms } => {
            for arm in arms {
                arm.span = remap.span(arm.span);
                if let Some(pattern) = &mut arm.pattern {
                    remap_pattern(pattern, remap);
                }
                for expr in arm.expressions_mut() {
                    remap_expr_span(expr, remap);
                }
            }
        }
        ExprKind::Match { target, arms } => remap_match_arms(target, arms, remap),
        ExprKind::While {
            pattern,
            condition,
            body,
        } => {
            if let Some(pattern) = pattern {
                remap_pattern(pattern, remap);
            }
            remap_expr_span(condition, remap);
            remap_expr_span(body, remap);
        }
        ExprKind::For {
            pattern,
            start,
            end,
        } => {
            remap_pattern(pattern, remap);
            remap_expr_span(start, remap);
            remap_expr_span(end, remap);
        }
        ExprKind::Handle { handle } => remap_handler(handle, remap),
        ExprKind::Block {
            statements, defers, ..
        } => remap_block(statements, defers, remap),
        ExprKind::Return { value } | ExprKind::Break { value } => {
            if let Some(value) = value {
                remap_expr_span(value, remap);
            }
        }
        ExprKind::Assign { target, value } => {
            remap_expr_span(target, remap);
            remap_expr_span(value, remap);
        }
        ExprKind::Lambda {
            params,
            ret_type,
            body,
            ..
        } => {
            remap_params(params, remap);
            if let Some(ty) = ret_type {
                remap_type(ty, remap);
            }
            remap_expr_span(body, remap);
        }
        ExprKind::Asm(asm) => remap_asm_expr(asm, remap),
        ExprKind::LlvmIr(ir) => remap_llvm_inputs(ir, remap),
        ExprKind::Identifier(ident) => ident.span = remap.span(ident.span),
        ExprKind::ModulePath(path) => {
            let segments = match path {
                ModulePath::Root { segments } => segments,
                ModulePath::Relative { head, segments } => {
                    if let RelativeHead::PlainIdent(ident) = head {
                        ident.span = remap.span(ident.span);
                    }
                    segments
                }
            };
            for segment in segments {
                segment.span = remap.span(segment.span);
            }
        }
        ExprKind::TypeSelection { owner, item } => {
            remap_type(owner, remap);
            item.span = remap.span(item.span);
        }
        ExprKind::WitnessSelection {
            trait_ref,
            self_type,
            item,
        } => {
            remap_type(trait_ref, remap);
            remap_type(self_type, remap);
            item.span = remap.span(item.span);
        }
        ExprKind::Literal(_) | ExprKind::FixityLiteral(_) | ExprKind::Continue => {}
    }
}

fn remap_segments(segments: &mut [InterpolatedStringSegment], remap: &impl Rewrite) {
    for segment in segments {
        if let InterpolatedStringSegment::Expr { expr } = segment {
            remap_expr_span(expr, remap);
        }
    }
}

fn remap_call(callee: &mut Expr, args: &mut [Expr], remap: &impl Rewrite) {
    remap_expr_span(callee, remap);
    for arg in args {
        remap_expr_span(arg, remap);
    }
}

fn remap_if_branches(
    condition: &mut Expr,
    then_branch: &mut Expr,
    else_branch: &mut Option<Box<Expr>>,
    remap: &impl Rewrite,
) {
    remap_expr_span(condition, remap);
    remap_expr_span(then_branch, remap);
    if let Some(else_branch) = else_branch {
        remap_expr_span(else_branch, remap);
    }
}

fn remap_match_arms(target: &mut Expr, arms: &mut [MatchArm], remap: &impl Rewrite) {
    remap_expr_span(target, remap);
    for arm in arms {
        arm.span = remap.span(arm.span);
        remap_pattern(&mut arm.pattern, remap);
        if let Some(alias) = &mut arm.alias {
            alias.span = remap.span(alias.span);
        }
        if let Some(guard) = &mut arm.guard {
            remap_expr_span(guard, remap);
        }
        remap_expr_span(&mut arm.body, remap);
    }
}

fn remap_handler(handle: &mut HandleExpr, remap: &impl Rewrite) {
    remap_expr_span(&mut handle.target, remap);
    handle.handler.span = remap.span(handle.handler.span);
    handle.handler.name.span = remap.span(handle.handler.name.span);
    for entry in &mut handle.handler.entries {
        match entry {
            HandlerEntry::Operation {
                name,
                params,
                body,
                span,
                ..
            } => {
                name.span = remap.span(name.span);
                remap_params(params, remap);
                remap_expr_span(body, remap);
                *span = remap.span(*span);
            }
            HandlerEntry::Return {
                value_ident,
                body,
                span,
            } => {
                value_ident.span = remap.span(value_ident.span);
                remap_expr_span(body, remap);
                *span = remap.span(*span);
            }
        }
    }
}

fn remap_block(statements: &mut [Stmt], defers: &mut [Expr], remap: &impl Rewrite) {
    for stmt in statements {
        stmt.span = remap.span(stmt.span);
        match &mut stmt.kind {
            StmtKind::Decl { decl } => {
                decl.span = remap.span(decl.span);
                match &mut decl.kind {
                    DeclKind::Let {
                        pattern,
                        value,
                        type_annotation,
                        ..
                    }
                    | DeclKind::Var {
                        pattern,
                        value,
                        type_annotation,
                    } => {
                        remap_pattern(pattern, remap);
                        remap_expr_span(value, remap);
                        if let Some(ty) = type_annotation {
                            remap_type(ty, remap);
                        }
                    }
                    DeclKind::Const {
                        name,
                        value,
                        type_annotation,
                        ..
                    } => {
                        name.span = remap.span(name.span);
                        remap_expr_span(value, remap);
                        remap_type(type_annotation, remap);
                    }
                    _ => {}
                }
            }
            StmtKind::Expr { expr } | StmtKind::Defer { expr } => remap_expr_span(expr, remap),
            StmtKind::Expect { condition } | StmtKind::Require { condition } => {
                remap_expr_span(condition, remap)
            }
            StmtKind::Assign { target, value } => {
                remap_expr_span(target, remap);
                remap_expr_span(value, remap);
            }
        }
    }
    for defer in defers {
        remap_expr_span(defer, remap);
    }
}

fn remap_asm_expr(asm: &mut AsmExpr, remap: &impl Rewrite) {
    for operand in &mut asm.operands {
        if let Some(name) = &mut operand.name {
            name.span = remap.span(name.span);
        }
        remap_expr_span(&mut operand.value, remap);
        if let Some(register) = &mut operand.register {
            register.span = remap.span(register.span);
        }
    }
    for item in asm.results.iter_mut().chain(&mut asm.scratch) {
        item.name.span = remap.span(item.name.span);
        remap_type(&mut item.ty, remap);
        if let Some(register) = &mut item.register {
            register.span = remap.span(register.span);
        }
    }
    for name in asm.clobbers.iter_mut().chain(&mut asm.options) {
        name.span = remap.span(name.span);
    }
    asm.template.span = remap.span(asm.template.span);
}

fn remap_llvm_inputs(ir: &mut LlvmIrExpr, remap: &impl Rewrite) {
    remap_type(&mut ir.result_type, remap);
    for input in &mut ir.inputs {
        remap_expr_span(input, remap);
    }
}

fn remap_params(params: &mut [super::ast::Param], remap: &impl Rewrite) {
    for param in params {
        param.span = remap.span(param.span);
        remap_pattern(&mut param.pattern, remap);
        if let Some(ty) = &mut param.type_annotation {
            remap_type(ty, remap);
        }
        if let Some(default) = &mut param.default {
            remap_expr_span(default, remap);
        }
    }
}

fn remap_pattern(pattern: &mut Pattern, remap: &impl Rewrite) {
    remap.pattern(pattern);
    pattern.span = remap.span(pattern.span);
    match &mut pattern.kind {
        PatternKind::Var(name) => name.span = remap.span(name.span),
        PatternKind::Tuple { elements } | PatternKind::Or { variants: elements } => {
            for element in elements {
                remap_pattern(element, remap);
            }
        }
        PatternKind::Record { fields, .. } => {
            for field in fields {
                field.key.span = remap.span(field.key.span);
                if let Some(value) = &mut field.value {
                    remap_pattern(value, remap);
                }
            }
        }
        PatternKind::Constructor { name, args, .. } => {
            name.span = remap.span(name.span);
            for arg in args {
                remap_pattern(arg, remap);
            }
        }
        PatternKind::Guard { pattern, guard } => {
            remap_pattern(pattern, remap);
            remap_expr_span(guard, remap);
        }
        PatternKind::Binding { name, pattern, .. } => {
            name.span = remap.span(name.span);
            remap_pattern(pattern, remap);
        }
        PatternKind::Slice { elements } => {
            for element in elements {
                match element {
                    SlicePatternItem::Element(pattern) => remap_pattern(pattern, remap),
                    SlicePatternItem::Rest { ident: Some(ident) } => {
                        ident.span = remap.span(ident.span)
                    }
                    SlicePatternItem::Rest { ident: None } => {}
                }
            }
        }
        PatternKind::Range { start, end, .. } => {
            for pattern in [start, end].into_iter().flatten() {
                remap_pattern(pattern, remap);
            }
        }
        PatternKind::ActivePattern { name, argument, .. } => {
            name.span = remap.span(name.span);
            if let Some(argument) = argument {
                remap_pattern(argument, remap);
            }
        }
        PatternKind::Literal(_) | PatternKind::Wildcard | PatternKind::Regex { .. } => {}
    }
}

fn remap_type(ty: &mut TypeAnnot, remap: &impl Rewrite) {
    ty.span = remap.span(ty.span);
    match &mut ty.kind {
        TypeKind::Ident { name } => name.span = remap.span(name.span),
        TypeKind::App { callee, args } => {
            callee.span = remap.span(callee.span);
            for arg in args {
                remap_type(arg, remap);
            }
        }
        TypeKind::Array { element, length } => {
            remap_type(element, remap);
            length.span = remap.span(length.span);
            match &mut length.kind {
                super::ast::TypeArrayLengthKind::Literal { .. } => {}
                super::ast::TypeArrayLengthKind::Name { name } => name.span = remap.span(name.span),
                super::ast::TypeArrayLengthKind::Projection { projection } => {
                    remap_type(projection, remap)
                }
            }
        }
        TypeKind::Slice { element }
        | TypeKind::Ref {
            target: element, ..
        } => {
            remap_type(element, remap);
        }
        TypeKind::Projection {
            self_type,
            trait_ref,
            item,
        }
        | TypeKind::WitnessProjection {
            self_type,
            trait_ref,
            item,
        } => {
            remap_type(self_type, remap);
            trait_ref.name.span = remap.span(trait_ref.name.span);
            trait_ref.span = remap.span(trait_ref.span);
            for arg in &mut trait_ref.args {
                remap_type(arg, remap);
            }
            item.span = remap.span(item.span);
        }
        TypeKind::Tuple { elements } => remap_tuple_types(elements, remap),
        TypeKind::Record { fields } => remap_record_types(fields, remap),
        TypeKind::Fn {
            generics,
            params,
            param_labels,
            ret,
            ..
        } => {
            for name in generics {
                name.span = remap.span(name.span);
            }
            for param in params {
                remap_type(param, remap);
            }
            for label in param_labels.iter_mut().flatten() {
                label.span = remap.span(label.span);
            }
            remap_type(ret, remap);
        }
        TypeKind::Union { variants } => {
            for variant in variants {
                match variant {
                    TypeUnionVariant::Type { ty } => remap_type(ty, remap),
                    TypeUnionVariant::Variant {
                        name,
                        payload,
                        span,
                    } => {
                        name.span = remap.span(name.span);
                        *span = remap.span(*span);
                        match payload {
                            Some(VariantPayload::Tuple { elements }) => {
                                remap_tuple_types(elements, remap)
                            }
                            Some(VariantPayload::Record { fields }) => {
                                remap_record_types(fields, remap)
                            }
                            None => {}
                        }
                    }
                }
            }
        }
        TypeKind::Literal { .. } => {}
    }
}

fn remap_tuple_types(elements: &mut [super::ast::TypeTupleElement], remap: &impl Rewrite) {
    for element in elements {
        if let Some(label) = &mut element.label {
            label.span = remap.span(label.span);
        }
        remap_type(&mut element.ty, remap);
    }
}

fn remap_record_types(fields: &mut [super::ast::TypeRecordField], remap: &impl Rewrite) {
    for field in fields {
        field.label.span = remap.span(field.label.span);
        remap_type(&mut field.ty, remap);
        if let Some(default) = &mut field.default_expr {
            remap_expr_span(default, remap);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::ast::{
        AsmExpr, AsmOperand, AsmOperandMode, AsmTemplate, HandlerDecl, Ident, Pattern, PatternKind,
        StringKind, TypeAnnot, TypeKind,
    };
    use serde_json::Value;

    fn collect_expr_spans(value: &Value, output: &mut Vec<Value>) {
        match value {
            Value::Object(object) => {
                if let Some(kind) = object
                    .get("kind")
                    .and_then(|kind| kind.get("kind"))
                    .and_then(Value::as_str)
                {
                    if [
                        "identifier",
                        "interpolated_string",
                        "call",
                        "if_else",
                        "while",
                        "block",
                        "handle",
                        "asm",
                        "llvm_ir",
                        "match",
                    ]
                    .contains(&kind)
                    {
                        output.push(object["span"].clone());
                    }
                }
                for value in object.values() {
                    collect_expr_spans(value, output);
                }
            }
            Value::Array(items) => {
                for item in items {
                    collect_expr_spans(item, output);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn compound_spans_cover_children_and_name_metadata() {
        let span = Span::new(1, 2);
        let outer = Span::new(100, 200);
        let child = Expr::identifier(Ident {
            name: "child".into(),
            span,
        });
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
            remap_expr_span(&mut expr, &|_| outer);
            let value = serde_json::to_value(expr).unwrap();
            let mut spans = Vec::new();
            collect_expr_spans(&value, &mut spans);
            assert_eq!(spans.len(), count + 1, "{name}");
            assert!(
                spans
                    .iter()
                    .all(|span| span == &serde_json::to_value(outer).unwrap()),
                "{name}: {spans:?}"
            );
            match name {
                "block" => assert_eq!(
                    value["kind"]["statements"][0]["span"],
                    serde_json::to_value(outer).unwrap()
                ),
                "handler" => {
                    let handler = &value["kind"]["handle"]["handler"];
                    assert_eq!(handler["span"], serde_json::to_value(outer).unwrap());
                    for entry in handler["entries"].as_array().unwrap() {
                        assert_eq!(entry["span"], serde_json::to_value(outer).unwrap());
                    }
                }
                "match" => {
                    let arm = &value["kind"]["arms"][0];
                    assert_eq!(arm["span"], serde_json::to_value(outer).unwrap());
                    assert_eq!(arm["pattern"]["span"], serde_json::to_value(outer).unwrap());
                    assert_eq!(arm["alias"]["span"], serde_json::to_value(outer).unwrap());
                }
                "llvm" => assert_eq!(
                    value["kind"]["result_type"]["span"],
                    serde_json::to_value(outer).unwrap()
                ),
                _ => {}
            }
        }
    }

    #[test]
    fn multiline_interpolation_projects_inner_spans_without_decoding() {
        let source = "fn main() = \"\"\"prefix\n{1 + 2}suffix\"\"\"";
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
        let fragment = |span: Span| &source[span.start as usize..span.end as usize];
        assert_eq!(fragment(inner.span), "1 + 2");
        let ExprKind::Binary { left, right, .. } = &inner.kind else {
            panic!("補間内binary AST");
        };
        assert_eq!(fragment(left.span), "1");
        assert_eq!(fragment(right.span), "2");
    }
}
