//! 型が決まる前に参照したメンバーを、関数の推論が終わった段階で確かめる。
use super::super::super::{
    apply_substitution_fully, declared_record_field_type, expand_type_aliases, pattern_referent,
    resolve_prelude_receiver_method, resolve_trait_method_by_name, type_is_stringifiable,
    unify_with_span, BuiltinType, Ident, InferState, Type, TypecheckViolation, TypedExprDraft,
    TypedExprKindDraft, ViolationNote,
};
use super::super::call::inherent_receiver_symbol;

/// 値の型が決まっていない参照に印を付け、型が決まるまで束縛を多相にしない。
pub(super) fn record(field: &Ident, target: &Type, member: &Type, state: &mut InferState<'_, '_>) {
    let referent = pattern_referent(target);
    if is_parser(referent) || is_parser_result(referent, state) {
        state.stats.undecided_operands.push(member.clone());
        state.stats.parser_members.push(member.clone());
        return;
    }
    let Type::Var(variable) = referent else {
        return;
    };
    let declared = state.context.type_generics.and_then(|generics| {
        generics
            .iter()
            .find_map(|(name, candidate)| (candidate == variable).then(|| name.clone()))
    });
    state.stats.undecided_members.insert(field.span, declared);
    state.stats.undecided_operands.push(referent.clone());
    state.stats.undecided_operands.push(member.clone());
}

fn is_parser(ty: &Type) -> bool {
    matches!(ty, Type::App { constructor, .. } if constructor.as_str() == "Parser")
}

/// `parser.skip_l(a)` のように、`Parser` のメソッドが返した値の型か。
fn is_parser_result(ty: &Type, state: &InferState<'_, '_>) -> bool {
    matches!(ty, Type::Var(_))
        && state.stats.parser_members.iter().any(|member| {
            let member = apply_substitution_fully(state.solver.substitution(), member);
            matches!(&member, Type::Arrow { result, .. } if **result == *ty)
        })
}

/// 印の付いた参照だけを調べる。推論をやり直して捨てた式の印は、式が残らないので影響しない。
pub(in crate::typeck::driver) fn check(value: &TypedExprDraft, state: &mut InferState<'_, '_>) {
    let TypedExprKindDraft::FieldAccess { target, field } = &value.kind else {
        return;
    };
    let Some(declared) = state.stats.undecided_members.get(&field.span).cloned() else {
        return;
    };
    if state
        .violations
        .iter()
        .any(|violation| violation.span == Some(field.span) && !violation.is_warning())
    {
        return;
    }
    let target_ty = apply_substitution_fully(state.solver.substitution(), &target.ty);
    let receiver = match &target_ty {
        Type::Ref { target, .. } => target.as_ref(),
        ty => ty,
    };
    if is_parser(receiver) || is_parser_result(receiver, state) {
        return;
    }
    let name = field.name.as_str();
    if let Type::Var(variable) = receiver {
        if state.solver.is_rigid(*variable) {
            let label = declared.unwrap_or_else(|| receiver.source_display().to_string());
            let mut violation = TypecheckViolation::value_unknown_member(field.span, &label, name);
            violation.notes.push(ViolationNote::plain(format!(
                "型引数の値から使えるのは、`where {label}: トレイト` の制約が与えるメソッドだけです。"
            )));
            state.violations.push(violation);
        } else {
            reject_undecided(value, state);
        }
        return;
    }
    let shape = expand_type_aliases(receiver, state.env, state.violations);
    if let Some(ty) = declared_record_field_type(receiver, name, state.env, state.violations)
        .or_else(|| declared_record_field_type(&shape, name, state.env, state.violations))
    {
        let result = apply_substitution_fully(state.solver.substitution(), &value.ty);
        if !matches!(result, Type::Ref { .. }) {
            unify_with_span(
                state.env,
                state.solver,
                ty,
                result,
                value.span,
                state.violations,
            );
        }
        return;
    }
    let builtin = match name {
        "starts_with" => *receiver == Type::builtin(BuiltinType::Str),
        "to_string" => type_is_stringifiable(receiver),
        _ => false,
    };
    if builtin || *receiver == Type::builtin(BuiltinType::Unknown) {
        return;
    }
    // 配列のメソッドとみなして型を仮に決めた式も、実行する操作は決まっていない。
    let assumed = matches!(receiver, Type::Slice { .. });
    if assumed || has_method(receiver, name, state) {
        reject_undecided(value, state);
    } else {
        state
            .violations
            .push(TypecheckViolation::value_unknown_member(
                field.span,
                &receiver.source_display().to_string(),
                name,
            ));
    }
}

/// 型が先に決まっていれば、このメンバーを解決できたか。
fn has_method(receiver: &Type, name: &str, state: &mut InferState<'_, '_>) -> bool {
    let methods = resolve_trait_method_by_name(
        state.context.trait_method_impls,
        name,
        receiver,
        state.context,
        state.env,
        state.solver.substitution(),
    );
    !methods.0.is_empty()
        || !matches!(
            inherent_receiver_symbol(state.env, receiver, name),
            Ok(None)
        )
        || resolve_prelude_receiver_method(receiver, name).is_some()
        || state.env.has_prop_named(name)
            && super::super::super::props::is_receiver_prop(receiver, name, state)
}

fn reject_undecided(value: &TypedExprDraft, state: &mut InferState<'_, '_>) {
    // 名前を解決できないなど、ほかの誤りのために型が決まらないことが多い。
    if !state.violations.iter().all(TypecheckViolation::is_warning) {
        return;
    }
    let TypedExprKindDraft::FieldAccess { field, .. } = &value.kind else {
        return;
    };
    let mut violation = TypecheckViolation::value_unresolved_ident(field.span, &field.name);
    violation.message = format!(
        "`{}` を調べる時点で、値の型が決まっていません。",
        field.name
    );
    violation.notes = vec![ViolationNote::plain(
        "引数に型注釈を付けてください。ラムダは `(引数: 型) => …` と書きます。",
    )];
    state.violations.push(violation);
}
