//! 評価済みの式を内部の一時束縛から参照する。

use super::super::{
    typed, Ident, TypedExprDraft, TypedExprKindDraft, TypedStmtDraft, TypedStmtKindDraft,
};

pub(super) fn with_operand_bindings(
    expr: TypedExprDraft,
    statements: Vec<TypedStmtDraft>,
) -> TypedExprDraft {
    TypedExprDraft {
        span: expr.span,
        ty: expr.ty.clone(),
        std_api_id: None,
        runtime_call_id: None,
        factory_layout: None,
        pending_assertion: None,
        dict_ref_ids: expr.dict_ref_ids.clone(),
        kind: TypedExprKindDraft::Block {
            comptime: false,
            statements,
            tail: Some(Box::new(expr)),
            defers: Vec::new(),
        },
    }
}

pub(super) fn bind_operand(operand: &mut TypedExprDraft, name: &str) -> TypedStmtDraft {
    let span = operand.span;
    let reference = TypedExprDraft {
        kind: TypedExprKindDraft::Identifier {
            ident: Ident {
                name: name.to_owned(),
                span,
            },
        },
        span,
        ty: operand.ty.clone(),
        std_api_id: None,
        runtime_call_id: None,
        factory_layout: None,
        pending_assertion: None,
        dict_ref_ids: Vec::new(),
    };
    TypedStmtDraft {
        span,
        kind: TypedStmtKindDraft::Let {
            pattern: typed::TypedPattern {
                span,
                ty: None,
                kind: typed::TypedPatternKind::Var {
                    name: name.to_owned(),
                },
            },
            value: Box::new(std::mem::replace(operand, reference)),
        },
    }
}
