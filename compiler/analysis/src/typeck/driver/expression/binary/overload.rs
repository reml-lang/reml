//! 利用者の型の算術演算子を、標準トレイトの実装の呼び出しへ置き換える。

use super::super::super::{
    accepts_numeric_literal_type, apply_numeric_literal_type, apply_substitution_fully,
    argument_accepts, expand_type_aliases, immutable, lookup_type_decl_with_qualified_fallback,
    operator_traits::{self, OperatorTrait},
    pattern_referent, register_dict_ref, requirement_label, resolve_trait_method_impl,
    trait_method_targets, trait_witness_from_proof, typed, unify_with_span, InferState, Span,
    TraitMethodImpl, Type, TypeDeclKind, TypecheckViolation, TypedExprDraft, TypedExprKindDraft,
};
use super::super::comparison::{identifier, invoke};
use super::BuiltinType;

/// 宣言された型の値か、宣言された型の構造を表すレコードかを返す。
fn is_nominal(ty: &Type) -> bool {
    match pattern_referent(ty) {
        Type::App { constructor, .. } => constructor.as_str() != "Tuple",
        Type::Record { .. } => true,
        _ => false,
    }
}

fn operand_type(operand: &TypedExprDraft, state: &InferState<'_, '_>) -> Type {
    apply_substitution_fully(state.solver.substitution(), &operand.ty)
}

/// `type Real = float` のような別名と標準ライブラリ内部の型名を、組み込みの型として扱う。
fn transparent_alias(ty: Type, state: &InferState<'_, '_>) -> Type {
    if !matches!(ty, Type::App { .. }) {
        return ty;
    }
    // レコードの別名は、実装や診断で使う名前を残す。
    match expand_type_aliases(&ty, state.env, &mut Vec::new()) {
        Type::Record { .. } => ty,
        expanded => expanded,
    }
}

fn is_literal(operand: &TypedExprDraft) -> bool {
    matches!(operand.kind, TypedExprKindDraft::Literal(_))
}

/// 左辺の型に、この演算子の実装があるか。
pub(super) fn is_implemented(
    operator: OperatorTrait,
    ty: &Type,
    state: &InferState<'_, '_>,
) -> bool {
    trait_method_targets(
        state.context.trait_method_impls,
        operator.qualified,
        operator.method,
        state.env,
    )
    .is_some_and(|targets| {
        targets
            .values()
            .flatten()
            .any(|candidate| candidate.head_target == *ty)
    })
}

/// 被演算子の型の組に合う実装を選び、その呼び出しを返す。
///
/// 宣言された型を含まない演算と、合う実装がない演算では `None` を返し、組み込みの検査に任せる。
pub(in crate::typeck::driver) fn resolve(
    span: Span,
    operator: OperatorTrait,
    symbol: &str,
    operands: &mut [TypedExprDraft],
    state: &mut InferState<'_, '_>,
) -> Option<TypedExprDraft> {
    let types = operands
        .iter()
        .map(|operand| operand_type(operand, state))
        .map(|ty| transparent_alias(ty, state))
        .collect::<Vec<_>>();
    if let Some(call) = resolve_bound(span, operator, operands, &types, state) {
        return Some(call);
    }
    if !types.iter().any(is_nominal) {
        return None;
    }
    let targets = trait_method_targets(
        state.context.trait_method_impls,
        operator.qualified,
        operator.method,
        state.env,
    )?;
    let mut matching = targets
        .values()
        .flatten()
        .filter(|candidate| {
            operands
                .iter()
                .zip(&types)
                .zip(std::iter::once(&candidate.head_target).chain(&candidate.head_arguments))
                .all(|((operand, ty), parameter)| {
                    argument_accepts(operand, ty, parameter, state.env)
                })
        })
        .collect::<Vec<_>>();
    if matching.len() > 1 {
        // リテラルの型を選べるときは、書いたままの型の実装を優先する。
        let written = |candidate: &&TraitMethodImpl| {
            operands
                .iter()
                .zip(std::iter::once(&candidate.head_target).chain(&candidate.head_arguments))
                .all(|(operand, parameter)| !is_literal(operand) || operand.ty == *parameter)
        };
        if matching.iter().any(written) {
            matching.retain(written);
        }
    }
    let mut candidates = Vec::new();
    let mut blocked = Vec::new();
    for candidate in matching {
        let receiver = pattern_referent(&types[0]);
        let target = if receiver.free_type_variables().is_empty() && !is_literal(&operands[0]) {
            receiver
        } else {
            &candidate.head_target
        };
        let (resolved, rejected) = resolve_trait_method_impl(
            state.context.trait_method_impls,
            operator.qualified,
            operator.method,
            target,
            state.context,
            state.env,
            state.solver.substitution(),
        );
        candidates.extend(
            resolved
                .into_iter()
                .filter(|resolved| resolved.impl_id == candidate.impl_id),
        );
        blocked.extend(rejected);
    }
    candidates.sort_by(|left, right| left.impl_id.cmp(&right.impl_id));
    candidates.dedup_by(|left, right| left.impl_id == right.impl_id);
    let candidate = match candidates.as_slice() {
        [candidate] => candidate,
        [] => {
            // 実装がない型の診断は、組み込みの演算の検査が出す。
            if blocked.is_empty() {
                return None;
            }
            blocked.sort();
            blocked.dedup();
            state
                .violations
                .push(TypecheckViolation::trait_impl_missing(
                    span,
                    operator.name,
                    operator.method,
                    &labels(&types),
                    blocked,
                ));
            return Some(failed(span, operands));
        }
        _ => {
            let mut violation = TypecheckViolation::trait_impl_ambiguous(
                span,
                operator.name,
                operator.method,
                &labels(&types),
                candidates
                    .iter()
                    .map(|candidate| expression(symbol, candidate))
                    .collect(),
            );
            violation.message = format!(
                "演算子 `{symbol}` に合う実装が複数あります。被演算子に型注釈を付けてください。ラムダの引数は `fn(引数: 型) = …` と書きます。"
            );
            state.violations.push(violation);
            return Some(failed(span, operands));
        }
    };
    let (Some(proof), Some(binding)) = (
        candidate.proof.as_ref(),
        state.env.lookup(&candidate.function_name),
    ) else {
        return None;
    };
    let signature = binding.scheme.instantiate(state.var_gen);
    let Type::Arrow {
        parameters, result, ..
    } = &signature
    else {
        return None;
    };
    for (operand, parameter) in operands.iter_mut().zip(parameters) {
        let expected = apply_substitution_fully(state.solver.substitution(), parameter);
        if is_literal(operand) && accepts_numeric_literal_type(operand, &expected) {
            apply_numeric_literal_type(operand, &expected);
        }
        read_shared(operand, state);
        unify_with_span(
            state.env,
            state.solver,
            expected,
            operand.ty.clone(),
            operand.span,
            state.violations,
        );
    }
    let receiver = apply_substitution_fully(state.solver.substitution(), &parameters[0]);
    let id = register_dict_ref(
        state.dict_refs,
        span,
        candidate.impl_id.clone(),
        &receiver,
        candidate
            .requirements
            .iter()
            .map(requirement_label)
            .collect(),
        Some(trait_witness_from_proof(proof, Some(candidate))),
    );
    let result = apply_substitution_fully(state.solver.substitution(), result);
    let callee = identifier(
        span,
        &candidate.function_name,
        apply_substitution_fully(state.solver.substitution(), &signature),
        vec![id],
    );
    Some(invoke(callee, operands.to_vec(), result))
}

/// `where T: Add` のような制約に合う演算を、辞書を通した呼び出しにする。
fn resolve_bound(
    span: Span,
    operator: OperatorTrait,
    operands: &mut [TypedExprDraft],
    types: &[Type],
    state: &mut InferState<'_, '_>,
) -> Option<TypedExprDraft> {
    let bounds = bounds(operator, state);
    let types = types.iter().map(pattern_referent).collect::<Vec<_>>();
    let mut matching =
        bounds.iter().filter(|bound| {
            // 型の決まっていない被演算子だけでは、どの制約を使うかを選ばない。
            types.iter().zip(*bound).any(|(ty, parameter)| *ty == parameter)
            && operands
                .iter()
                .zip(&types)
                .zip(*bound)
                .all(|((operand, ty), parameter)| {
                    *ty == parameter
                        || matches!(ty, Type::Var(variable) if !state.solver.is_rigid(*variable))
                        || (is_literal(operand) && accepts_numeric_literal_type(operand, parameter))
                })
        });
    let parameters = matching.next()?.clone();
    if matching.next().is_some() {
        return None;
    }
    for (operand, parameter) in operands.iter_mut().zip(&parameters) {
        if is_literal(operand) {
            apply_numeric_literal_type(operand, parameter);
        }
        read_shared(operand, state);
        unify_with_span(
            state.env,
            state.solver,
            parameter.clone(),
            operand.ty.clone(),
            operand.span,
            state.violations,
        );
    }
    let result = operator_traits::bound_result(&parameters[0], &parameters[1..]).clone();
    let name = format!("{}.{}", operator.qualified, operator.method);
    let callee = identifier(
        span,
        &name,
        Type::arrow(parameters, result.clone()),
        Vec::new(),
    );
    let mut call = invoke(callee, operands.to_vec(), result);
    if let TypedExprKindDraft::Call { qualified, .. } = &mut call.kind {
        *qualified = Some(typed::QualifiedCall {
            kind: typed::QualifiedCallKind::TraitMethod,
            owner: Some(operator.qualified.into()),
            name: Some(operator.method.into()),
            impl_id: None,
            witness: None,
            identity: None,
            evaluation: None,
        });
    }
    Some(call)
}

/// `a.add(b)` のように、制約の演算子をメソッドの名前で呼ぶ式か。
pub(in crate::typeck::driver) fn bound_method(
    receiver: &TypedExprDraft,
    method: &str,
    arguments: usize,
    state: &InferState<'_, '_>,
) -> Option<OperatorTrait> {
    let operator = operator_traits::by_method(method, arguments)?;
    let ty = operand_type(receiver, state);
    let ty = pattern_referent(&ty);
    if ty.free_type_variables().is_empty()
        || !bounds(operator, state).iter().any(|bound| bound[0] == *ty)
    {
        return None;
    }
    // 利用者のトレイトにも同じ名前のメソッドがあれば、通常の解決に任せる。
    let shadowed =
        state.context.where_trait_obligations.iter().any(|bound| {
            !operator_traits::is_operator_trait(&bound.trait_identity)
                && state.context.trait_method_impls.keys().any(|key| {
                    key.trait_identity == bound.trait_identity && key.method_name == method
                })
        });
    (!shadowed).then_some(operator)
}

/// 関数の `where` が認める被演算子の型の組。
fn bounds(operator: OperatorTrait, state: &InferState<'_, '_>) -> Vec<Vec<Type>> {
    let Some(identity) = state.env.trait_identity(operator.qualified) else {
        return Vec::new();
    };
    let mut bounds = Vec::new();
    for bound in state.context.where_trait_obligations {
        if &bound.trait_identity != identity {
            continue;
        }
        let types = std::iter::once(&bound.target_ty)
            .chain(&bound.arguments)
            .map(|ty| apply_substitution_fully(state.solver.substitution(), ty))
            .collect::<Vec<_>>();
        if !bounds.contains(&types) {
            bounds.push(types);
        }
    }
    bounds
}

/// 制約のない型パラメータの演算に、必要な制約を示す診断を出す。
///
/// `settled` は、型がこれ以上決まらない段階で調べているかを表す。
pub(super) fn reject_unbound(
    span: Span,
    operator: OperatorTrait,
    symbol: &str,
    types: &[Type],
    settled: bool,
    state: &mut InferState<'_, '_>,
) -> bool {
    let types = types
        .iter()
        .map(|ty| apply_substitution_fully(state.solver.substitution(), ty))
        .map(|ty| pattern_referent(&ty).clone())
        .collect::<Vec<_>>();
    let rigid = |ty: &Type| matches!(ty, Type::Var(variable) if state.solver.is_rigid(*variable));
    if !types.iter().any(rigid) {
        if !settled || !types.iter().any(|ty| matches!(ty, Type::Var(_))) {
            return false;
        }
        // 名前を解決できないなど、ほかの誤りのために型が決まらないことが多い。
        if state
            .violations
            .iter()
            .any(|violation| !violation.is_warning())
        {
            return true;
        }
        let mut violation = TypecheckViolation::type_mismatch(
            span,
            Type::builtin(BuiltinType::Float),
            types[0].clone(),
            Some("引数に型注釈を付けてください。ラムダは `fn(引数: 型) = …` と書きます。どの型にも使うときは、`fn 名前<T>(…) … where T: …` と宣言して制約を付けます。".into()),
        );
        violation.message = format!("演算子 `{symbol}` の被演算子の型が決まりません。");
        state.violations.push(violation);
        return true;
    }
    let name = |ty: &Type| {
        let declared = match ty {
            Type::Var(variable) => state.context.type_generics.and_then(|generics| {
                generics
                    .iter()
                    .find_map(|(name, candidate)| (candidate == variable).then(|| name.clone()))
            }),
            _ => None,
        };
        declared.unwrap_or_else(|| ty.source_display().to_string())
    };
    let trait_name = if state.env.trait_identity(operator.name)
        == state.env.trait_identity(operator.qualified)
    {
        operator.name
    } else {
        operator.qualified
    };
    let left = name(&types[0]);
    let note = match types.get(1) {
        _ if state.context.in_trait_impl => {
            "トレイトの実装のメソッドの中では、実装の `where` が示す演算を使えません。型を具体的に決めた実装を書いてください。".into()
        }
        Some(Type::Var(variable)) if !state.solver.is_rigid(*variable) => {
            format!("関数に `where {left}: {trait_name}` を付けてください。")
        }
        Some(right) if *right != types[0] => format!(
            "関数に `where {left}: {trait_name}<{}>` を付けてください。",
            name(right)
        ),
        _ => format!("関数に `where {left}: {trait_name}` を付けてください。"),
    };
    let message = match types.get(1) {
        Some(right) if *right != types[0] => format!(
            "演算子 `{symbol}` を `{left}` と `{}` に使うには、型パラメータの制約が必要です。",
            name(right)
        ),
        _ => format!("演算子 `{symbol}` を型パラメータ `{left}` に使うには、制約が必要です。"),
    };
    let message = if state.context.in_trait_impl {
        format!("トレイトの実装の中で、演算子 `{symbol}` を型パラメータに使えません。")
    } else {
        message
    };
    let mut violation = TypecheckViolation::type_mismatch(
        span,
        types[0].clone(),
        types.last().expect("被演算子は1つ以上").clone(),
        Some(note),
    );
    violation.message = message;
    state.violations.push(violation);
    true
}

/// 型が決まる前に組み込みの演算とした式を、決まった型の実装の呼び出しへ置き換える。
pub(in crate::typeck::driver) fn specialize(
    value: &mut TypedExprDraft,
    state: &mut InferState<'_, '_>,
) {
    let TypedExprKindDraft::Binary {
        operator: symbol,
        left,
        right,
    } = &value.kind
    else {
        return;
    };
    let Some(operator) = operator_traits::binary(symbol) else {
        return;
    };
    let types = [left, right].map(|operand| operand_type(operand, state));
    let bounded = bounds(operator, state)
        .iter()
        .any(|bound| types.iter().any(|ty| bound.contains(pattern_referent(ty))));
    if !bounded && !is_implemented(operator, pattern_referent(&types[0]), state) {
        return;
    }
    let mut operands = [left.as_ref().clone(), right.as_ref().clone()];
    let symbol = symbol.clone();
    let Some(call) = resolve(value.span, operator, &symbol, &mut operands, state) else {
        return;
    };
    // 周りの式は、結果が被演算子と同じ型だとみなして調べてある。
    if operand_type(&call, state) == operand_type(value, state) {
        *value = call;
    }
}

/// 実装が受け取る被演算子の組を、式の形で示す。
fn expression(symbol: &str, candidate: &TraitMethodImpl) -> String {
    let target = candidate.head_target.source_display();
    match candidate.head_arguments.first() {
        Some(right) => format!("`{target} {symbol} {}`", right.source_display()),
        None => format!("`{symbol}{target}`"),
    }
}

/// 宣言された型に使える実装がない演算の診断を出す。
///
/// 片方の型が決まっていない演算と、組み込みの型だけの演算では `None` を返す。
pub(in crate::typeck::driver) fn reject(
    span: Span,
    operator: OperatorTrait,
    symbol: &str,
    operands: &[TypedExprDraft],
    state: &mut InferState<'_, '_>,
) -> Option<TypedExprDraft> {
    let types = operands
        .iter()
        .map(|operand| operand_type(operand, state))
        .map(|ty| transparent_alias(pattern_referent(&ty).clone(), state))
        .collect::<Vec<_>>();
    if reject_unbound(span, operator, symbol, &types, false, state) {
        return Some(failed(span, operands));
    }
    // 宣言のない標準の型には、従来の検査を使う。
    let rejected = |ty: &Type| match ty {
        Type::App { constructor, .. } if constructor.as_str() != "Tuple" => {
            lookup_type_decl_with_qualified_fallback(state.env, constructor).is_some()
        }
        ty => is_nominal(ty),
    };
    if !types.iter().any(rejected)
        || types
            .iter()
            .any(|ty| matches!(ty, Type::Var(_) | Type::Builtin(BuiltinType::Unknown)))
    {
        return None;
    }
    let declared = |ty: &Type| {
        matches!(ty, Type::App { constructor, .. }
            if lookup_type_decl_with_qualified_fallback(state.env, constructor)
                .is_some_and(|declaration| declaration.kind != TypeDeclKind::Alias
                    && declaration.span != Span::default()))
    };
    let mut known = trait_method_targets(
        state.context.trait_method_impls,
        operator.qualified,
        operator.method,
        state.env,
    )
    .into_iter()
    .flat_map(|targets| targets.values().flatten())
    .filter(|candidate| {
        std::iter::once(&candidate.head_target)
            .chain(&candidate.head_arguments)
            .any(|ty| {
                types
                    .iter()
                    .any(|operand| is_nominal(operand) && operand == ty)
            })
    })
    .map(|candidate| expression(symbol, candidate))
    .collect::<Vec<_>>();
    known.sort();
    known.dedup();
    let mut notes = Vec::new();
    if !known.is_empty() {
        notes.push(format!("使える組み合わせ: {}。", known.join("、")));
    }
    if types.iter().any(declared) {
        let argument = types
            .get(1)
            .map(|right| format!("<{}>", right.source_display()))
            .unwrap_or_default();
        notes.push(format!(
            "この演算を定義するには `impl {}{argument} for {}` を書きます。",
            // 同じ名前のトレイトが宣言されていれば、標準のものを完全な名前で示す。
            if state.env.trait_identity(operator.name)
                == state.env.trait_identity(operator.qualified)
            {
                operator.name
            } else {
                operator.qualified
            },
            types[0].source_display()
        ));
    }
    let mut violation = TypecheckViolation::type_mismatch(
        span,
        types[0].clone(),
        types.last().expect("被演算子は1つ以上").clone(),
        (!notes.is_empty()).then(|| notes.join(" ")),
    );
    violation.message = match types.as_slice() {
        [left, right] if left != right => format!(
            "演算子 `{symbol}` は `{}` と `{}` に適用できません。",
            left.source_display(),
            right.source_display()
        ),
        [ty, ..] => format!(
            "演算子 `{symbol}` は `{}` に適用できません。",
            ty.source_display()
        ),
        [] => unreachable!("被演算子は1つ以上"),
    };
    state.violations.push(violation);
    Some(failed(span, operands))
}

/// 共有借用した不変の値を、参照先の値として読む。実行時の表現は同じ。
fn read_shared(operand: &mut TypedExprDraft, state: &InferState<'_, '_>) {
    let ty = operand_type(operand, state);
    let Type::Ref { target, .. } = &ty else {
        return;
    };
    let proof = immutable::requirement_proof(
        state.env,
        state.context.where_trait_obligations,
        state.solver.substitution(),
    );
    if proof(&immutable::identity(), target) == Some(true)
        && proof(&immutable::shareable_identity(), target) == Some(true)
    {
        operand.ty = target.as_ref().clone();
    }
}

fn labels(types: &[Type]) -> String {
    types
        .iter()
        .map(Type::source_display)
        .map(|label| label.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

/// 診断を出した式。宣言された型を結果とみなし、同じ原因の診断を重ねない。
pub(super) fn failed(span: Span, operands: &[TypedExprDraft]) -> TypedExprDraft {
    let ty = operands
        .iter()
        .map(|operand| pattern_referent(&operand.ty))
        .find(|ty| is_nominal(ty) || matches!(ty, Type::Var(_)))
        .cloned()
        .unwrap_or_else(|| Type::builtin(BuiltinType::Unknown));
    let mut value = identifier(span, "", ty, Vec::new());
    value.kind = TypedExprKindDraft::Unknown;
    value.dict_ref_ids = operands
        .iter()
        .flat_map(|operand| operand.dict_ref_ids.iter().copied())
        .collect();
    value
}
