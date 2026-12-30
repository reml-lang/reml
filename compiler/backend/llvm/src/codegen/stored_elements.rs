//! `Buffer` から読んだ小さい `struct` を、そのまま別の位置へ書くときの受け渡し。
//!
//! 要素は箱で格納される。読んだ箱を開いて同じ中身の箱を作り直す代わりに、
//! 総称関数の要素と同じ型に置き換え、読んだ箱を渡す。箱の中身は変わらないので共有できる。

use super::*;
use reml_contracts::stdlib::v3::{BUFFER_GET, BUFFER_PUSH, BUFFER_SET};
use std::borrow::Cow;

const GET: StdApiId = StdApiId::from_canonical_path(BUFFER_GET);
const SET: StdApiId = StdApiId::from_canonical_path(BUFFER_SET);
const PUSH: StdApiId = StdApiId::from_canonical_path(BUFFER_PUSH);

/// 型を消した要素の型。型検査が割り当てる型変数とは番号が重ならない。
const BOXED_ELEMENT: &str = "'t18446744073709551615";

pub(super) fn forward<'a>(
    function: &'a MirFunction,
    mapping: &TypeMappingContext,
) -> Cow<'a, MirFunction> {
    let stored: HashSet<MirExprId> = function
        .exprs
        .iter()
        .filter_map(|expr| match (&expr.kind, expr.std_api_id?) {
            (MirExprKind::Call { args, .. }, SET) if args.len() == 3 => Some(args[2]),
            (MirExprKind::Call { args, .. }, PUSH) if args.len() == 2 => Some(args[1]),
            _ => None,
        })
        .collect();
    let forwarded = |expr: &MirExpr| {
        expr.std_api_id == Some(GET)
            && matches!(expr.kind, MirExprKind::Call { .. })
            && stored.contains(&expr.id)
            && inline_aggregate::struct_name(&expr.ty, mapping).is_some()
    };
    if stored.is_empty() || !function.exprs.iter().any(forwarded) {
        return Cow::Borrowed(function);
    }
    let mut function = function.clone();
    for expr in &mut function.exprs {
        if forwarded(expr) {
            expr.ty = BOXED_ELEMENT.into();
        }
    }
    Cow::Owned(function)
}
