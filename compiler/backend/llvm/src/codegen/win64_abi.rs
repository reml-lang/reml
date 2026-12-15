//! Converts Reml's 16-byte carrier to the external Windows x64 C ABI.

use super::ir::{LlvmFunction, LlvmInstr};
use crate::debug_metadata::split_llvm_param_list;
use std::collections::HashSet;

fn is_indirect_carrier(ty: &str) -> bool {
    matches!(ty, "{ptr, i64}" | "{ptr, ptr}")
}

fn return_pointer_type(ty: &str) -> String {
    format!("ptr sret({ty}) align 8")
}

pub(super) fn lower_declarations(declarations: &mut [String]) -> HashSet<String> {
    let mut indirect_calls = HashSet::new();
    for declaration in declarations {
        let Some(signature) = declaration.strip_prefix("declare ") else {
            continue;
        };
        let Some((return_ty, symbol_and_args)) = signature.split_once(" @") else {
            continue;
        };
        let Some((symbol, args)) = symbol_and_args.split_once('(') else {
            continue;
        };
        let Some(args) = args.strip_suffix(')') else {
            continue;
        };
        let mut args: Vec<_> = split_llvm_param_list(args)
            .into_iter()
            .map(str::trim)
            .collect();
        let indirect_return = is_indirect_carrier(return_ty);
        if !indirect_return && !args.iter().copied().any(is_indirect_carrier) {
            continue;
        }
        indirect_calls.insert(format!("@{symbol}"));
        for ty in &mut args {
            if is_indirect_carrier(ty) {
                *ty = "ptr";
            }
        }
        let result_pointer_ty;
        let return_ty = if indirect_return {
            result_pointer_ty = return_pointer_type(return_ty);
            if args == [""] {
                args.clear();
            }
            args.insert(0, &result_pointer_ty);
            "void"
        } else {
            return_ty
        };
        *declaration = format!("declare {return_ty} @{symbol}({})", args.join(", "));
    }
    indirect_calls
}

fn allocate_carrier(slots: &mut Vec<LlvmInstr>, ty: &str) -> String {
    let slot = format!("%.reml.win64.{}", slots.len());
    slots.push(LlvmInstr::Raw(format!("{slot} = alloca {ty}, align 16")));
    slot
}

pub(super) fn lower_calls(function: &mut LlvmFunction, indirect_calls: &HashSet<String>) -> bool {
    let mut slots = Vec::new();
    for block in &mut function.blocks {
        let mut instructions = Vec::new();
        for instruction in std::mem::take(&mut block.instrs) {
            let debug_expr_id = instruction.debug_expr_id();
            let instruction = match instruction {
                LlvmInstr::Located { instr, .. } => *instr,
                instruction => instruction,
            };
            let mut emit = |instruction: LlvmInstr| {
                instructions.push(match debug_expr_id {
                    Some(id) => instruction.with_fallback_debug_expr_id(id),
                    None => instruction,
                });
            };
            match instruction {
                LlvmInstr::Call {
                    result,
                    ret_ty,
                    callee,
                    mut args,
                } if indirect_calls.contains(&callee) => {
                    for (ty, value) in &mut args {
                        if is_indirect_carrier(ty) {
                            let slot = allocate_carrier(&mut slots, ty);
                            emit(LlvmInstr::Store {
                                ty: std::mem::replace(ty, "ptr".into()),
                                ptr: slot.clone(),
                                value: std::mem::replace(value, slot),
                            });
                        }
                    }
                    if is_indirect_carrier(&ret_ty) {
                        let slot = allocate_carrier(&mut slots, &ret_ty);
                        args.insert(0, (return_pointer_type(&ret_ty), slot.clone()));
                        emit(LlvmInstr::Call {
                            result: None,
                            ret_ty: "void".into(),
                            callee,
                            args,
                        });
                        if let Some(result) = result {
                            emit(LlvmInstr::Load {
                                result,
                                ty: ret_ty,
                                ptr: slot,
                            });
                        }
                    } else {
                        emit(LlvmInstr::Call {
                            result,
                            ret_ty,
                            callee,
                            args,
                        });
                    }
                }
                instruction => emit(instruction),
            }
        }
        block.instrs = instructions;
    }
    if slots.is_empty() {
        return false;
    }
    // This can run inside a loop, so allocate storage only once at function entry.
    function.blocks[0].instrs.splice(0..0, slots);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen::ir::{LlvmBlock, LlvmTerminator};

    #[test]
    fn external_aggregate_arguments_and_returns_use_indirect_carriers() {
        let mut declarations = [
            "declare {ptr, i64} @runtime_concat({ptr, i64}, {ptr, i64})".to_owned(),
            "declare {ptr, ptr} @runtime_result()".to_owned(),
            "declare i64 @runtime_scalar(i64)".to_owned(),
        ];
        let indirect_calls = lower_declarations(&mut declarations);
        assert_eq!(
            declarations,
            [
                "declare void @runtime_concat(ptr sret({ptr, i64}) align 8, ptr, ptr)",
                "declare void @runtime_result(ptr sret({ptr, ptr}) align 8)",
                "declare i64 @runtime_scalar(i64)",
            ]
        );

        let call = |callee: &str, result: &str| LlvmInstr::Call {
            result: Some(result.into()),
            ret_ty: "{ptr, i64}".into(),
            callee: callee.into(),
            args: vec![
                ("{ptr, i64}".into(), "%left".into()),
                ("{ptr, i64}".into(), "%right".into()),
            ],
        };
        let mut function = LlvmFunction {
            name: "combine".into(),
            params: vec!["{ptr, i64} %left".into(), "{ptr, i64} %right".into()],
            ret: "{ptr, i64}".into(),
            attributes: Vec::new(),
            blocks: vec![LlvmBlock {
                label: "entry".into(),
                instrs: vec![
                    call("@internal_concat", "%internal"),
                    call("@runtime_concat", "%external").with_fallback_debug_expr_id(7),
                ],
                terminator: LlvmTerminator::Ret(Some("{ptr, i64} %external".into())),
            }],
        };
        assert!(lower_calls(&mut function, &indirect_calls));
        let ir = function.describe();
        assert!(ir.contains("%.reml.win64.0 = alloca {ptr, i64}, align 16"));
        assert!(
            ir.contains("call {ptr, i64} @internal_concat({ptr, i64} %left, {ptr, i64} %right)")
        );
        assert!(ir.contains("call void @runtime_concat(ptr sret({ptr, i64}) align 8 %.reml.win64.2, ptr %.reml.win64.0, ptr %.reml.win64.1)"));
        assert!(ir.contains("%external = load {ptr, i64}, ptr %.reml.win64.2"));
        assert_eq!(
            function.blocks[0].instrs.last().unwrap().debug_expr_id(),
            Some(7)
        );
    }
}
