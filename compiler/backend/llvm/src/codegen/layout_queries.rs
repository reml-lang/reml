//! 総称関数の中の `type(MemoryLayout<T>)` を、呼び出し元から受け取るレイアウトで求める。

use super::*;
use reml_contracts::target_layout::MemoryLayoutQuery;

/// 関数ごとの、レイアウトを調べる型引数。
pub(super) type LayoutQueries = HashMap<String, HashSet<String>>;

/// レイアウトを調べる型引数を集める。別の総称関数に渡して調べる型引数も含める。
pub(super) fn collect(functions: &[MirFunction]) -> LayoutQueries {
    let mut queries = LayoutQueries::new();
    for function in functions {
        for expr in &function.exprs {
            let Some(name) = identifier_name(expr) else {
                continue;
            };
            if let Some(query) = MemoryLayoutQuery::parse(&name) {
                if is_type_variable(query.type_token) {
                    queries
                        .entry(function.name.clone())
                        .or_default()
                        .insert(query.type_token.to_owned());
                }
            }
        }
    }
    if queries.is_empty() {
        return queries;
    }
    let templates: HashMap<&str, &MirFunction> = functions
        .iter()
        .map(|function| (function.name.as_str(), function))
        .collect();
    loop {
        let mut found = Vec::new();
        for function in functions
            .iter()
            .filter(|function| !function.generic_layout_params.is_empty())
        {
            for expr in &function.exprs {
                let Some(name) = identifier_name(expr) else {
                    continue;
                };
                let (Some(variables), Some(template)) =
                    (queries.get(&name), templates.get(name.as_str()))
                else {
                    continue;
                };
                for variable in variables {
                    let Some(bound) = bound_type(template, &expr.ty, variable) else {
                        continue;
                    };
                    let known = queries
                        .get(&function.name)
                        .is_some_and(|known| known.contains(&bound));
                    if is_type_variable(&bound) && !known {
                        found.push((function.name.clone(), bound));
                    }
                }
            }
        }
        if found.is_empty() {
            return queries;
        }
        for (function, variable) in found {
            queries.entry(function).or_default().insert(variable);
        }
    }
}

fn identifier_name(expr: &MirExpr) -> Option<String> {
    match &expr.kind {
        MirExprKind::Identifier { summary } => extract_local_name_from_summary(summary),
        _ => None,
    }
}

fn bound_type(template: &MirFunction, signature: &str, variable: &str) -> Option<String> {
    let (params, result) = instantiated_function_type(signature)?;
    template
        .param_type_tokens
        .iter()
        .map(String::as_str)
        .zip(params.iter().map(String::as_str))
        .chain(template.return_type_token.as_deref().map(|ty| (ty, result)))
        .find_map(|(formal, actual)| infer_type_variable_binding(formal, actual, variable))
}

fn is_type_variable(token: &str) -> bool {
    token
        .strip_prefix('\'')
        .is_some_and(|name| name.chars().all(|ch| ch.is_alphanumeric() || ch == '_'))
}

/// 複製する関数の問い合わせに、決まった型を当てはめる。
pub(super) fn specialize(summary: &mut String, replace: &impl Fn(&str) -> String) {
    let Some(name) = extract_local_name_from_summary(summary) else {
        return;
    };
    let Some(query) = MemoryLayoutQuery::parse(&name) else {
        return;
    };
    let token = replace(query.type_token);
    if token != query.type_token {
        let (_, item) = name.rsplit_once(">)::").expect("照合済みの問い合わせ");
        *summary = serde_json::json!({ "name": format!("type(MemoryLayout<{token}>)::{item}") })
            .to_string();
    }
}

/// 型引数のレイアウトを渡せるか調べる。調べられない型を、ポインタの大きさとして扱わない。
pub(super) fn check_argument(call_name: &str, variable: &str, concrete: &str, ssa: &LlvmBuilder) {
    if concrete.contains('\'') || !ssa.queries_layout(call_name, variable) {
        return;
    }
    let query = format!("type(MemoryLayout<{concrete}>)::size");
    if memory_layout_query_value(&query, ssa).is_none() {
        unsupported(concrete, call_name, ssa);
    }
}

fn unsupported(token: &str, context: &str, ssa: &LlvmBuilder) {
    let message = if token.contains('\'') {
        format!(
            "`{context}` で大きさを調べる型引数が決まりません。引数か結果の型を指定してください"
        )
    } else {
        format!("`{context}` で大きさを調べる型 `{token}` には、メモリ上の配置がありません")
    };
    ssa.record_recovery_error(
        "backend.memory_layout.type_unsupported",
        "対象のデータレイアウトで大きさが決まる型",
        token,
        &message,
    );
}

/// 具体的な型は定数に、型引数は受け取ったレイアウトの値にする。
pub(super) fn emit(name: &str, ssa: &mut LlvmBuilder) -> Option<EmittedValue> {
    let query = MemoryLayoutQuery::parse(name)?;
    let ty = ssa.target_sized_integer_type();
    if let Some(value) = evaluate_memory_layout_query(&ssa.type_mapping, query) {
        return Some(EmittedValue {
            ty,
            operand: value.to_string(),
            instrs: vec![LlvmInstr::Comment(format!(
                "compile-time memory layout query: {name}"
            ))],
        });
    }
    let layout = (query.field().is_none() && ssa.incoming_layout(query.type_token).is_some())
        .then(|| loaded_layout_operands(query.type_token, "query", ssa))
        .flatten();
    let Some(layout) = layout else {
        let context = ssa.current_function_name().to_owned();
        unsupported(query.type_token, &context, ssa);
        return Some(EmittedValue {
            ty,
            operand: "0".into(),
            instrs: Vec::new(),
        });
    };
    let mut instrs = layout.instrs;
    guard(&layout.size, &layout.carrier_kind, &mut instrs, ssa);
    let mut operand = if name.ends_with("::size") {
        layout.size
    } else if name.ends_with("::alignment") {
        layout.align
    } else {
        // 間隔は、大きさを整列の倍数に切り上げた値。
        let rounded = ssa.new_tmp("layout_rounded");
        let last = ssa.new_tmp("layout_last");
        let mask = ssa.new_tmp("layout_mask");
        let stride = ssa.new_tmp("layout_stride");
        instrs.extend([
            LlvmInstr::Raw(format!("{last} = sub i64 {}, 1", layout.align)),
            LlvmInstr::Raw(format!("{rounded} = add i64 {}, {last}", layout.size)),
            LlvmInstr::Raw(format!("{mask} = sub i64 0, {}", layout.align)),
            LlvmInstr::Raw(format!("{stride} = and i64 {rounded}, {mask}")),
        ]);
        stride
    };
    if ty != "i64" {
        let narrowed = ssa.new_tmp("layout_value");
        instrs.push(LlvmInstr::Raw(format!(
            "{narrowed} = trunc i64 {operand} to {ty}"
        )));
        operand = narrowed;
    }
    Some(EmittedValue {
        ty,
        operand,
        instrs,
    })
}

/// 返されたクロージャなどでは、呼び出すまで型が決まらない。配置のない型なら、誤った値を返さずに止める。
fn guard(size: &str, carrier: &str, instrs: &mut Vec<LlvmInstr>, ssa: &mut LlvmBuilder) {
    let empty = ssa.new_tmp("layout_empty");
    let boxed = ssa.new_tmp("layout_boxed");
    let missing = ssa.new_tmp("layout_missing");
    let failed = ssa.new_tmp("layout_failed");
    let known = ssa.new_tmp("layout_known");
    let (data, len) =
        ssa.intern_string_literal("the type argument has no memory layout to measure");
    instrs.extend([
        LlvmInstr::Raw(format!("{empty} = icmp eq i64 {size}, 0")),
        LlvmInstr::Raw(format!(
            "{boxed} = icmp eq i32 {carrier}, {RAW_CARRIER_BOXED}"
        )),
        LlvmInstr::Raw(format!("{missing} = and i1 {empty}, {boxed}")),
        LlvmInstr::Raw(format!("br i1 {missing}, label {failed}, label {known}")),
        LlvmInstr::Raw(format!("{}:", failed.trim_start_matches('%'))),
    ]);
    if ssa.is_wasm_target() {
        ssa.register_decl("declare void @panic(ptr)".into());
        instrs.push(LlvmInstr::Call {
            result: None,
            ret_ty: "void".into(),
            callee: "@panic".into(),
            args: vec![(ssa.pointer_type(), data)],
        });
    } else {
        instrs.push(panic_flow::raise_message(data, len.to_string(), ssa));
        instrs.push(panic_flow::finish(ssa));
    }
    instrs.push(LlvmInstr::Raw("unreachable".into()));
    instrs.push(LlvmInstr::Raw(format!(
        "{}:",
        known.trim_start_matches('%')
    )));
}
