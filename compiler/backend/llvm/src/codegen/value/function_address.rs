//! Reml の関数を C の呼出規約で呼ぶ中継を作り、その番地を値として出力する。
//!
//! 中継は、通常の関数と同じように、プログラム全体で1つだけ定義する。モジュールごとに分けて
//! コンパイルしても、同じ関数の番地は等しくなる。

use super::super::{
    extract_local_name_from_summary, panic_flow, sanitize_llvm_ident, EmittedValue, LlvmBlock,
    LlvmBuilder, LlvmFunction, LlvmInstr, LlvmTerminator, MirExpr, MirExprId, MirExprKind,
};
use super::call::{extern_argument_type, extern_result_type, foreign_type};
use crate::type_mapping::{c_address_llvm_type, RemlType};
use reml_mir::c_scalar::{CDataType, CFunctionPointer};
use std::collections::HashMap;

pub(in crate::codegen) fn emit(
    ty: &str,
    function: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let name = expr_map.get(&function).and_then(|expr| match &expr.kind {
        MirExprKind::Identifier { summary } => extract_local_name_from_summary(summary),
        _ => None,
    });
    let operand = name
        .as_deref()
        .zip(CFunctionPointer::from_type_token(ty))
        .and_then(|(name, signature)| declare_entry(name, &signature, ssa))
        .unwrap_or_else(|| {
            ssa.record_recovery_error(
                "backend.mir.extern.function_address_unresolved",
                "C の関数ポインタにする Reml の関数",
                ty,
                name.as_deref().unwrap_or("関数の名前がありません"),
            );
            "null".into()
        });
    EmittedValue {
        ty: c_address_llvm_type(false).into(),
        operand,
        instrs: Vec::new(),
    }
}

fn declare_entry(
    name: &str,
    signature: &CFunctionPointer,
    ssa: &mut LlvmBuilder,
) -> Option<String> {
    let parameters = signature
        .params
        .iter()
        .map(foreign_type)
        .collect::<Vec<_>>();
    let result = signature.result.as_ref().map(foreign_type);
    // 内部の型が C の型と違う関数を、番地だけ合わせて呼ばない。
    let internal = ssa.function_signatures.get(name)?.clone();
    let matches = |ty: &RemlType, internal: &str, ssa: &LlvmBuilder| {
        internal == ssa.type_mapping.layout_of(ty).description
            // 箱に入れない番地は、内部では `ptr` の別名を使う。
            || *ty == RemlType::Pointer
                && [false, true].map(c_address_llvm_type).contains(&internal)
    };
    if internal.len() != parameters.len()
        || !parameters
            .iter()
            .zip(&internal)
            .all(|(ty, internal)| matches(ty, internal, ssa))
    {
        return None;
    }
    let internal_result = ssa
        .function_return_types
        .get(name)
        .cloned()
        .unwrap_or_else(|| "void".into());
    if result
        .as_ref()
        .is_some_and(|ty| !matches(ty, &internal_result, ssa))
    {
        return None;
    }

    let target = sanitize_llvm_ident(name);
    let entry = format!("__reml_c_entry_{target}");
    let address = format!("@{entry}");
    if !ssa
        .module_decls
        .borrow_mut()
        .c_entries
        .insert(entry.clone())
    {
        return Some(address);
    }

    // 番地は、箱と取り違えていないことを後で検査できるように、内部の型のまま受け渡す。
    let formals = parameters
        .iter()
        .zip(&internal)
        .enumerate()
        .map(|(index, (ty, internal))| match ty {
            RemlType::Pointer => format!("{internal} %argument{index}"),
            _ => format!("{} %argument{index}", extern_argument_type(ty, ssa)),
        })
        .collect();
    let pointer = ssa.pointer_type();
    ssa.register_decl("declare void @reml_panic_finish()".into());
    let finish = LlvmBlock {
        label: "finish".into(),
        instrs: vec![LlvmInstr::Call {
            result: None,
            ret_ty: "void".into(),
            callee: "@reml_panic_finish".into(),
            args: Vec::new(),
        }],
        terminator: LlvmTerminator::Unreachable,
    };
    let mut blocks = Vec::new();
    let mut label = "entry".to_owned();
    for (index, parameter) in signature.params.iter().enumerate() {
        if !matches!(parameter, CDataType::Address(address) if !address.nullable) {
            continue;
        }
        let (missing, present) = (format!("null{index}"), format!("present{index}"));
        blocks.push(LlvmBlock {
            label: std::mem::replace(&mut label, present.clone()),
            instrs: vec![LlvmInstr::Icmp {
                result: format!("%missing{index}"),
                pred: "eq".into(),
                ty: pointer.clone(),
                lhs: format!("%argument{index}"),
                rhs: "null".into(),
            }],
            terminator: LlvmTerminator::BrCond {
                cond: format!("%missing{index}"),
                then_bb: missing.clone(),
                else_bb: present,
            },
        });
        let message = format!(
            "C が関数 `{name}` の第{}引数に NULL を渡しました。NULL を受け取る引数は `Option` で包んでください",
            index + 1,
            name = name.strip_prefix("root.").unwrap_or(name),
        );
        let (data, length) = ssa.intern_string_literal(&message);
        blocks.push(LlvmBlock {
            label: missing,
            instrs: vec![panic_flow::raise_message(data, length.to_string(), ssa)],
            terminator: LlvmTerminator::Br {
                target: "finish".into(),
            },
        });
    }

    let swap = "@reml_effect_stack_swap_stack_base_v1";
    ssa.register_decl(format!("declare {pointer} {swap}({pointer})"));
    let swap_boundary = |result: &str, boundary: &str| LlvmInstr::Call {
        result: Some(result.into()),
        ret_ty: pointer.clone(),
        callee: swap.into(),
        args: vec![(pointer.clone(), boundary.into())],
    };
    let returns = internal_result != "void";
    blocks.push(LlvmBlock {
        label,
        instrs: vec![
            LlvmInstr::Alloca {
                result: "%boundary".into(),
                ty: "i8".into(),
            },
            swap_boundary("%outer", "%boundary"),
            panic_flow::read_generation("%before".into(), ssa),
            LlvmInstr::Call {
                result: returns.then(|| "%result".into()),
                ret_ty: internal_result.clone(),
                callee: format!("@{target}"),
                args: internal
                    .into_iter()
                    .enumerate()
                    .map(|(index, ty)| (ty, format!("%argument{index}")))
                    .collect(),
            },
            panic_flow::read_generation("%after".into(), ssa),
            swap_boundary("%inner", "%outer"),
            // 外側のパニックの後始末から呼ばれることがあるので、世代が進んだかで判断する。
            LlvmInstr::Icmp {
                result: "%failed".into(),
                pred: "ne".into(),
                ty: "i64".into(),
                lhs: "%before".into(),
                rhs: "%after".into(),
            },
        ],
        terminator: LlvmTerminator::BrCond {
            cond: "%failed".into(),
            then_bb: "finish".into(),
            else_bb: "returned".into(),
        },
    });
    blocks.push(finish);
    blocks.push(LlvmBlock {
        label: "returned".into(),
        instrs: Vec::new(),
        terminator: LlvmTerminator::Ret(
            result
                .is_some()
                .then(|| format!("{internal_result} %result")),
        ),
    });
    let function = LlvmFunction {
        name: entry,
        params: formals,
        ret: match &result {
            Some(RemlType::Pointer) => internal_result,
            _ => extern_result_type(result.as_ref(), ssa),
        },
        attributes: Vec::new(),
        blocks,
    };
    ssa.push_inline_lambda_function(function);
    Some(address)
}
