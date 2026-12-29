//! `FnPtr` が必要な位置に書いた Reml の関数の名前を、C の関数ポインタに変換する。
use super::super::{
    core_constructors, expand_type_aliases, unify_with_span, InferState, Type, TypecheckViolation,
    TypedExprDraft, TypedExprKindDraft,
};
use super::{c_function_pointer_parts, function_pointer_type, optional_function_pointer};

const CLOSURE: &str = "クロージャは C の関数ポインタにできません。C は関数の番地だけを受け取り、捕まえた値を渡せないためです。\
    トップレベルの関数の名前を書き、状態は C の API が渡すポインタの引数で受け取ってください。\
    呼び出しの間だけ使うなら `CallbackHandle` に登録できます";

/// 値が関数の名前なら、関数を C の呼出規約で呼ぶ番地に変える。
///
/// `Option<FnPtr>` が必要な位置では、`Some(関数名)` の中の名前を変える。
///
/// 変換しなかった値は、後の型の照合で `type.mismatch` になる。
pub(in crate::typeck::driver) fn coerce(
    value: &mut TypedExprDraft,
    expected: &Type,
    state: &mut InferState<'_, '_>,
) {
    let ty = state.solver.substitution().apply(&value.ty);
    if !matches!(ty, Type::Arrow { .. }) && !optional_function(&ty) {
        return;
    }
    // `FnPtr` に付けた別名も受ける。
    let expected = expand_type_aliases(expected, state.env, &mut Vec::new());
    if is_function_address(&expected) {
        convert(value, &expected, false, state);
    }
}

fn convert(
    value: &mut TypedExprDraft,
    expected: &Type,
    nested: bool,
    state: &mut InferState<'_, '_>,
) {
    let ty = state.solver.substitution().apply(&value.ty);
    if let Some(pointer) = optional_function_pointer(expected) {
        // 関数を包んでいない値は、そのまま照合する。
        if !optional_function(&ty) || convert_option(value, pointer, expected, nested, state) {
            return;
        }
    } else if !matches!(ty, Type::Arrow { .. }) {
        return;
    }
    match &mut value.kind {
        TypedExprKindDraft::Lambda { .. } => {
            reject(
                value,
                expected,
                "ffi.contract.function_pointer_closure",
                CLOSURE,
                "クロージャ",
                state,
            );
        }
        TypedExprKindDraft::Identifier { ident } => {
            let name = ident.name.clone();
            // 囲むブロックの変数は、ここではもう環境にない。関数が使う名前から判断する。
            // `モジュール名.関数名` は変数ではない。
            let local = !name.contains('.')
                && (state.env.lookup_local(&name).is_some()
                    || nested && state.stats.local_bindings.contains(&name));
            let Some(binding) = state
                .env
                .lookup(&name)
                .filter(|binding| !local && !binding.module_value)
            else {
                return;
            };
            if !binding.scheme.quantifiers.is_empty() {
                reject(
                    value,
                    expected,
                    "ffi.contract.function_pointer_generic",
                    "総称関数は C の関数ポインタにできません。型を決めて呼ぶ関数を別に書き、その名前を渡してください",
                    &name,
                    state,
                );
                return;
            }
            let Type::Arrow {
                parameters, result, ..
            } = &ty
            else {
                return;
            };
            if matches!(result.as_ref(), Type::App { constructor, .. } if constructor == "Future")
                || matches!(result.as_ref(), Type::Future { .. })
            {
                reject(
                    value,
                    expected,
                    "ffi.contract.function_pointer_async",
                    "非同期の関数は C の関数ポインタにできません。C は `Future` の完了を待てないためです",
                    &name,
                    state,
                );
                return;
            }
            let Some(ty) = function_pointer_type(parameters, result) else {
                return;
            };
            // 署名の違いは、食い違った部分だけでなく、関数ポインタの型全体で報告する。
            let mut trial = state.solver.clone();
            let mut differences = Vec::new();
            unify_with_span(
                state.env,
                &mut trial,
                expected.clone(),
                ty.clone(),
                value.span,
                &mut differences,
            );
            if !differences.is_empty() {
                state.violations.push(TypecheckViolation::type_mismatch(
                    value.span,
                    expected.clone(),
                    ty,
                    Some(format!(
                        "`{}` の引数と戻り値の型を、`FnPtr` の型と同じにしてください。",
                        source_name(&name)
                    )),
                ));
                value.kind = TypedExprKindDraft::Unknown;
                value.ty = expected.clone();
                return;
            }
            state.env.record_function_pointer(value.span, parameters, result);
            let mut function = value.clone();
            function.ty = Type::arrow(parameters.clone(), result.as_ref().clone());
            value.kind = TypedExprKindDraft::FunctionAddress {
                function: Box::new(function),
            };
            value.ty = ty;
            value.std_api_id = None;
            value.runtime_call_id = None;
        }
        TypedExprKindDraft::Block {
            tail: Some(tail), ..
        } => {
            convert(tail, expected, true, state);
            value.ty = tail.ty.clone();
        }
        TypedExprKindDraft::Unsafe { body } => {
            convert(body, expected, true, state);
            value.ty = body.ty.clone();
        }
        TypedExprKindDraft::IfElse {
            then_branch,
            else_branch,
            ..
        } => {
            convert(then_branch, expected, true, state);
            convert(else_branch, expected, true, state);
            value.ty = common_type(&[then_branch, else_branch], ty);
        }
        TypedExprKindDraft::Match { arms, .. } => {
            for arm in arms.iter_mut() {
                convert(&mut arm.body, expected, true, state);
            }
            value.ty = common_type(&arms.iter().map(|arm| &arm.body).collect::<Vec<_>>(), ty);
        }
        _ => {}
    }
}

fn is_function_address(ty: &Type) -> bool {
    c_function_pointer_parts(ty).is_some() || optional_function_pointer(ty).is_some()
}

fn optional_function(ty: &Type) -> bool {
    matches!(ty, Type::App { constructor, arguments }
        if constructor == "Option" && matches!(arguments.as_slice(), [Type::Arrow { .. }]))
}

/// `Some(関数名)` と、関数の `None` を変換する。それ以外の式なら `false` を返す。
fn convert_option(
    value: &mut TypedExprDraft,
    pointer: &Type,
    expected: &Type,
    nested: bool,
    state: &mut InferState<'_, '_>,
) -> bool {
    match &mut value.kind {
        TypedExprKindDraft::Call {
            callee,
            args,
            is_constructor: true,
            ..
        } => {
            let [function] = args.as_mut_slice() else {
                return true;
            };
            convert(function, pointer, nested, state);
            if c_function_pointer_parts(&function.ty).is_some() {
                let ty = Type::app("Option", vec![function.ty.clone()]);
                callee.ty = Type::arrow(vec![function.ty.clone()], ty.clone());
                value.ty = ty;
            }
            true
        }
        TypedExprKindDraft::Identifier { ident } => {
            if core_constructors::written_leaf(&ident.name) == "None" {
                value.ty = expected.clone();
            }
            true
        }
        _ => false,
    }
}

/// すべての分岐を変換できたときの型。できなかった分岐があれば元の型を残し、照合で報告する。
fn common_type(branches: &[&TypedExprDraft], original: Type) -> Type {
    let mut converted = branches.iter().filter(|branch| !branch.ty.is_never());
    match converted.next() {
        Some(first)
            if is_function_address(&first.ty)
                && converted.all(|branch| is_function_address(&branch.ty)) =>
        {
            first.ty.clone()
        }
        _ => original,
    }
}

fn reject(
    value: &mut TypedExprDraft,
    expected: &Type,
    code: &'static str,
    message: &str,
    name: &str,
    state: &mut InferState<'_, '_>,
) {
    state.violations.push(TypecheckViolation::ffi_call_boundary(
        value.span,
        source_name(name),
        code,
        message,
    ));
    // 同じ値を型の不一致としても報告しない。
    value.kind = TypedExprKindDraft::Unknown;
    value.ty = expected.clone();
}

/// 診断に出す関数の名前。モジュールの内部での名前に付く `root.` を省く。
pub(in crate::typeck::driver) fn source_name(name: &str) -> &str {
    name.strip_prefix("root.").unwrap_or(name)
}
