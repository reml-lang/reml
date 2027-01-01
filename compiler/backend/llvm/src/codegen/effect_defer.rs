//! 継続の放棄時にも実行できるよう、到達した defer をネイティブランタイムへ登録する。

use super::*;

const PUSH: &str = "@reml_effect_defer_push";
const REMOVE: &str = "@reml_effect_defer_remove_v1";
const RELEASE_OWNER_SLOT: &str = "@reml_effect_release_owner_slot_v1";

#[derive(Clone, Debug)]
pub(super) struct Registration {
    record: String,
    action: String,
    env: String,
}

/// Returns true for a fixed-size `alloca` written as raw text, such as `%x = alloca [32 x i8], align 8`.
/// An element count operand (`alloca T, i64 %n`) makes the size dynamic, so it is left in place.
fn is_static_raw_alloca(text: &str) -> bool {
    let Some((_, rest)) = text.split_once(" = alloca ") else {
        return false;
    };
    !rest.contains(", i32 ") && !rest.contains(", i64 ")
}

/// Moves stack slots to the start of the entry block.
///
/// A fixed-size `alloca` outside the entry block takes new stack every time its block runs, and
/// the space is only returned when the function does. Inside a loop that exhausts the stack after
/// enough iterations. Every slot here is a fixed size and used only within one iteration or as a
/// binding that the loop reuses, so one slot per function is enough.
pub(super) fn place_entry_slots(function: &mut LlvmFunction) -> bool {
    let mut slots = Vec::new();
    for (index, block) in function.blocks.iter_mut().enumerate() {
        block.instrs.retain(|instr| {
            let inner = match instr {
                LlvmInstr::Located { instr, .. } => instr.as_ref(),
                other => other,
            };
            match inner {
                LlvmInstr::EntryAlloca { result, ty } => {
                    slots.push(LlvmInstr::Alloca {
                        result: result.clone(),
                        ty: ty.clone(),
                    });
                    false
                }
                LlvmInstr::Alloca { .. } if index > 0 => {
                    slots.push(inner.clone());
                    false
                }
                LlvmInstr::Raw(text) if index > 0 && is_static_raw_alloca(text) => {
                    slots.push(inner.clone());
                    false
                }
                _ => true,
            }
        });
    }
    if slots.is_empty() {
        return false;
    }
    function.blocks[0].instrs.splice(..0, slots);
    true
}

pub(super) fn register(
    id: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Vec<LlvmInstr> {
    if ssa.is_wasm_target() {
        return Vec::new();
    }
    let mut free = HashSet::new();
    collect_free_identifiers(
        id,
        expr_map,
        &mut vec![HashSet::new()],
        &mut free,
        &mut HashSet::new(),
    );
    let mut names: Vec<_> = free.into_iter().collect();
    names.sort();
    let record = ssa.new_tmp("effect_defer");
    let name = sanitize_llvm_symbol(&format!(
        "@reml_defer_{}_{}_{}",
        sanitize_llvm_ident(&ssa.current_function_name),
        id,
        ssa.counter
    ));
    let mut captures = Vec::new();
    let mut instrs = vec![LlvmInstr::EntryAlloca {
        result: record.clone(),
        ty: "{ ptr, ptr, ptr }".into(),
    }];
    if let Some(ty) = ssa.resolve_param("resume").cloned() {
        let binding = capture_parameter("resume", ty);
        captures.push((None, spill_value(binding, ssa, &mut instrs)));
    }
    for name in names {
        let binding = ssa.resolve_local(&name).or_else(|| {
            ssa.resolve_param(&name)
                .cloned()
                .map(|ty| capture_parameter(&name, ty))
        });
        if let Some(binding) = binding {
            captures.push((Some(name), spill_value(binding, ssa, &mut instrs)));
        }
    }
    let env = if captures.is_empty() {
        "null".to_owned()
    } else {
        let env = ssa.new_tmp("defer_env");
        instrs.push(LlvmInstr::EntryAlloca {
            result: env.clone(),
            ty: format!("[{} x ptr]", captures.len()),
        });
        for (index, (_, captured)) in captures.iter().enumerate() {
            let slot = capture_slot(&env, index, ssa, &mut instrs);
            instrs.push(LlvmInstr::Store {
                ty: ssa.pointer_type(),
                ptr: slot,
                value: captured.ptr.clone(),
            });
        }
        env
    };
    let action = build_action(&name, id, captures, expr_map, ssa);
    ssa.push_inline_lambda_function(action);
    ssa.register_decl(format!("declare void {PUSH}(ptr, ptr, ptr)"));
    instrs.push(LlvmInstr::Call {
        result: None,
        ret_ty: "void".into(),
        callee: PUSH.into(),
        args: vec![
            (ssa.pointer_type(), record.clone()),
            (ssa.pointer_type(), name.clone()),
            (ssa.pointer_type(), env.clone()),
        ],
    });
    ssa.return_scopes
        .last_mut()
        .expect("有効なスコープ")
        .effect_defers
        .insert(
            id,
            Registration {
                record,
                action: name,
                env,
            },
        );
    instrs
}

fn capture_parameter(name: &str, ty: String) -> LocalBinding {
    LocalBinding {
        ptr: String::new(),
        value_operand: Some(format!("%{}", llvm_parameter_name(name))),
        ty,
        source_ty: None,
        is_parse_parser: false,
    }
}

fn spill_value(
    mut binding: LocalBinding,
    ssa: &mut LlvmBuilder,
    instrs: &mut Vec<LlvmInstr>,
) -> LocalBinding {
    if let Some(value) = binding.value_operand.take() {
        binding.ptr = ssa.new_tmp("defer_value");
        instrs.push(LlvmInstr::EntryAlloca {
            result: binding.ptr.clone(),
            ty: binding.ty.clone(),
        });
        instrs.push(LlvmInstr::Store {
            ty: binding.ty.clone(),
            ptr: binding.ptr.clone(),
            value,
        });
    }
    binding
}

fn registration(id: MirExprId, ssa: &LlvmBuilder) -> Option<&Registration> {
    ssa.return_scopes
        .iter()
        .rev()
        .find_map(|scope| scope.effect_defers.get(&id))
}

pub(super) fn unregister(id: MirExprId, ssa: &LlvmBuilder) -> Option<LlvmInstr> {
    let registered = registration(id, ssa)?;
    Some(remove_registration(&registered.record, ssa))
}

pub(super) fn run_registered(id: MirExprId, ssa: &LlvmBuilder) -> Option<[LlvmInstr; 2]> {
    let registered = registration(id, ssa)?;
    Some([
        remove_registration(&registered.record, ssa),
        LlvmInstr::Call {
            result: None,
            ret_ty: "void".into(),
            callee: registered.action.clone(),
            args: vec![(ssa.pointer_type(), registered.env.clone())],
        },
    ])
}

pub(super) fn remove_registration(record: &str, ssa: &LlvmBuilder) -> LlvmInstr {
    ssa.module_decls
        .borrow_mut()
        .insert(format!("declare void {REMOVE}(ptr)"));
    LlvmInstr::Call {
        result: None,
        ret_ty: "void".into(),
        callee: REMOVE.into(),
        args: vec![(ssa.pointer_type(), record.into())],
    }
}

pub(super) fn register_io_owner(slot: &str, ssa: &mut LlvmBuilder, instrs: &mut Vec<LlvmInstr>) {
    if ssa.is_wasm_target() {
        return;
    }
    let record = ssa.new_tmp("io_owner_defer");
    register_owner_slot(slot, &record, ssa, instrs);
    ssa.return_scopes
        .last_mut()
        .expect("有効なスコープ")
        .io_owner_defers
        .push((slot.into(), record));
}

pub(super) fn register_owner_slot(
    slot: &str,
    record: &str,
    ssa: &mut LlvmBuilder,
    instrs: &mut Vec<LlvmInstr>,
) {
    register_slot(slot, record, RELEASE_OWNER_SLOT, ssa, instrs);
}

pub(super) fn register_slot(
    slot: &str,
    record: &str,
    action: &str,
    ssa: &mut LlvmBuilder,
    instrs: &mut Vec<LlvmInstr>,
) {
    ssa.register_decl(format!("declare void {PUSH}(ptr, ptr, ptr)"));
    ssa.register_decl(format!("declare void {action}(ptr)"));
    instrs.push(LlvmInstr::EntryAlloca {
        result: record.into(),
        ty: "{ ptr, ptr, ptr }".into(),
    });
    instrs.push(LlvmInstr::Call {
        result: None,
        ret_ty: "void".into(),
        callee: PUSH.into(),
        args: vec![
            (ssa.pointer_type(), record.into()),
            (ssa.pointer_type(), action.into()),
            (ssa.pointer_type(), slot.into()),
        ],
    });
}

pub(super) fn release_registered_owner(
    slot: &str,
    record: &str,
    ssa: &LlvmBuilder,
) -> Vec<LlvmInstr> {
    vec![
        remove_registration(record, ssa),
        LlvmInstr::Call {
            result: None,
            ret_ty: "void".into(),
            callee: RELEASE_OWNER_SLOT.into(),
            args: vec![(ssa.pointer_type(), slot.into())],
        },
    ]
}

pub(super) fn tracks_io_owner(slot: &str, ssa: &LlvmBuilder) -> bool {
    ssa.return_scopes
        .last()
        .is_some_and(|scope| scope.io_owner_defers.iter().any(|(owner, _)| owner == slot))
}

/// Checks whether a slot in any enclosing scope owns its value.
pub(super) fn owns_io_slot(slot: &str, ssa: &LlvmBuilder) -> bool {
    ssa.return_scopes.iter().any(|scope| {
        scope
            .io_owner_defers
            .iter()
            .any(|(owner, _)| owner == slot)
    })
}

pub(super) fn release_owner_slot(slot: String, ssa: &LlvmBuilder) -> LlvmInstr {
    LlvmInstr::Call {
        result: None,
        ret_ty: "void".into(),
        callee: RELEASE_OWNER_SLOT.into(),
        args: vec![(ssa.pointer_type(), slot)],
    }
}

pub(super) fn release_passed_io_owner(slot: String, ssa: &LlvmBuilder) -> Option<LlvmInstr> {
    owns_io_slot(&slot, ssa).then(|| release_owner_slot(slot, ssa))
}

pub(super) fn release_io_owners(escaped: Option<&str>, ssa: &LlvmBuilder) -> Vec<LlvmInstr> {
    let escaped_slot = escaped
        .and_then(|name| ssa.scopes.last()?.get(name))
        .map(|binding| binding.ptr.as_str());
    let mut instrs = abandonment::unregister_current_scope(ssa);
    if let Some(scope) = ssa.return_scopes.last() {
        for (slot, record) in scope.io_owner_defers.iter().rev() {
            instrs.push(remove_registration(record, ssa));
            if escaped_slot != Some(slot.as_str()) {
                instrs.push(LlvmInstr::Call {
                    result: None,
                    ret_ty: "void".into(),
                    callee: RELEASE_OWNER_SLOT.into(),
                    args: vec![(ssa.pointer_type(), slot.clone())],
                });
            }
        }
    }
    instrs
}

fn capture_slot(
    env: &str,
    index: usize,
    ssa: &mut LlvmBuilder,
    instrs: &mut Vec<LlvmInstr>,
) -> String {
    let slot = ssa.new_tmp("defer_slot");
    instrs.push(LlvmInstr::Raw(format!(
        "{slot} = getelementptr ptr, ptr {env}, i64 {index}"
    )));
    slot
}

fn build_action(
    name: &str,
    id: MirExprId,
    captures: Vec<(Option<String>, LocalBinding)>,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    outer: &LlvmBuilder,
) -> LlvmFunction {
    let mut ssa = spawn_builder_from_outer(outer, name);
    let mut entry = Vec::new();
    for (index, (name, mut binding)) in captures.into_iter().enumerate() {
        let slot = capture_slot("%env", index, &mut ssa, &mut entry);
        let captured = ssa.new_tmp("defer_capture");
        entry.push(LlvmInstr::Load {
            result: captured.clone(),
            ty: ssa.pointer_type(),
            ptr: slot,
        });
        if let Some(name) = name {
            binding.ptr = captured;
            ssa.bind_local(name, binding);
        } else {
            entry.push(LlvmInstr::Load {
                result: "%resume".into(),
                ty: ssa.pointer_type(),
                ptr: captured,
            });
            ssa.register_param("resume".into(), ssa.pointer_type());
        }
    }
    // 通常の defer と同じ式の lowering を使い、その値は破棄する。
    ssa.running_defer = true;
    ssa.return_abi = Some(explicit_return::ReturnAbi::Direct("void".into()));
    let done = "defer.done";
    let (_, mut blocks, operand, terminated) =
        lower_expr_to_operand_blocks("entry".into(), id, expr_map, &mut ssa, done, None);
    if let Some(first) = blocks.first_mut() {
        first.instrs.splice(..0, entry);
    }
    if !terminated {
        let releases = operand.as_ref().map_or_else(Vec::new, |(value, _)| {
            release_borrowed_call_temporary(id, value, expr_map, &mut ssa)
        });
        blocks.push(LlvmBlock {
            label: done.into(),
            instrs: releases,
            terminator: LlvmTerminator::Ret(None),
        });
    }
    LlvmFunction {
        name: name.into(),
        params: vec!["ptr %env".into()],
        ret: "void".into(),
        attributes: Vec::new(),
        blocks,
    }
}
