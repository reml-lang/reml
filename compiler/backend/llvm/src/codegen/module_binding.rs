//! モジュール直下の変数への代入と、代入される変数の読み出しを生成する。
//!
//! 代入のない束縛は、キャッシュが持つ値を借用して読む。代入される変数の値は、読んだ後に
//! 呼び出し先やほかのタスクが解放しうる。そこで読み出しごとに所有者を一つ増やし、読み出しの
//! 位置に対応する関数内のスロットへ預ける。スロットの値は、同じ位置を次に読むときか、
//! 関数を抜けるときに解放する。

use super::*;

const LOCK: &str = "@__reml_module_binding_lock";
const READ: &str = "__reml_module_binding_read__";
const ASSIGN: &str = "__reml_module_binding_assign__";
const DROP: &str = "__reml_module_binding_drop__";

/// 代入の対象になる束縛に印を付ける。
pub(crate) fn mark_assigned(
    bindings: &mut HashMap<String, ModuleBindingInfo>,
    functions: &[MirFunction],
) {
    for function in functions {
        let targets = function
            .exprs
            .iter()
            .filter_map(|expr| match &expr.kind {
                MirExprKind::Block { statements, .. } => Some(statements),
                _ => None,
            })
            .flatten()
            .filter_map(|statement| match &statement.kind {
                MirStmtKind::Assign { target, .. } => Some(*target),
                _ => None,
            })
            .collect::<HashSet<_>>();
        for expr in function
            .exprs
            .iter()
            .filter(|expr| targets.contains(&expr.id))
        {
            if let MirExprKind::Identifier { summary } = &expr.kind {
                if let Some(binding) = extract_local_name_from_summary(summary)
                    .and_then(|name| bindings.get_mut(&name))
                {
                    binding.assigned = true;
                }
            }
        }
    }
}

/// 代入先がモジュール直下の変数なら、その名前を返す。同名の局所変数と引数を優先する。
pub(super) fn assignment_target(
    target: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &LlvmBuilder,
) -> Option<String> {
    direct_local_name(target, expr_map).filter(|name| {
        ssa.resolve_local(name).is_none()
            && ssa.resolve_param(name).is_none()
            && ssa.resolve_module_binding(name).is_some()
    })
}

/// 束縛の値を借用として読む。
pub(super) fn read(name: &str, ssa: &mut LlvmBuilder) -> Option<EmittedValue> {
    let binding = ssa.resolve_module_binding(name)?.clone();
    let ty = module_binding_llvm_type(&binding.ty, ssa);
    let result = ssa.new_tmp("module_binding");
    let (function, args) = if binding.assigned && !is_direct_scalar_local_type(&ty) {
        let slot = ssa.new_tmp("module_binding_owner");
        (format!("{READ}{name}"), vec![(ssa.pointer_type(), slot)])
    } else {
        (module_binding_cached_function_name(name), Vec::new())
    };
    Some(EmittedValue {
        ty: ty.clone(),
        operand: result.clone(),
        instrs: vec![
            LlvmInstr::Comment(format!("module binding {name} -> {function}")),
            LlvmInstr::Call {
                result: Some(result),
                ret_ty: ty,
                callee: format!("@{}", sanitize_llvm_ident(&function)),
                args,
            },
        ],
    })
}

/// 評価済みの値の所有権を変数へ移す。
pub(super) fn assign(
    name: &str,
    value_id: MirExprId,
    value: (String, String),
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Vec<LlvmInstr> {
    let source_ty = ssa
        .resolve_module_binding(name)
        .expect("代入先の束縛")
        .ty
        .clone();
    let ty = module_binding_llvm_type(&source_ty, ssa);
    let (operand, value_ty) = value;
    let fresh = ssa.owned_closure_temporaries.remove(&operand)
        | ssa.owned_parse_temporaries.remove(&operand);
    let value = coerce_emitted_value_to_llvm_type(
        EmittedValue {
            ty: value_ty,
            operand,
            instrs: Vec::new(),
        },
        &ty,
        Some(&source_ty),
        ssa,
        "module binding assignment",
    );
    let mut instrs = value.instrs;
    if !fresh
        && !is_owned_url_string_projection(value_id, expr_map, ssa)
        && prepare_binding_ownership(value_id, Some(&source_ty), expr_map, ssa, &mut instrs)
    {
        instrs.extend(retain(&value.operand, &ty, &source_ty, ssa));
    }
    instrs.push(LlvmInstr::Call {
        result: None,
        ret_ty: "void".into(),
        callee: format!("@{}", sanitize_llvm_ident(&format!("{ASSIGN}{name}"))),
        args: vec![(ty, value.operand)],
    });
    instrs
}

fn retain(operand: &str, ty: &str, source_ty: &str, ssa: &mut LlvmBuilder) -> Vec<LlvmInstr> {
    if ty == ssa.string_type() {
        emit_raw_string_owner_call(operand, true, ssa)
    } else {
        emit_managed_value_retain(operand, ty, Some(source_ty), ssa)
    }
}

/// 束縛が所有する値を解放する。
pub(super) fn release(
    operand: &str,
    ty: &str,
    source_ty: &str,
    ssa: &mut LlvmBuilder,
) -> Vec<LlvmInstr> {
    if ty == ssa.string_type() {
        return emit_raw_string_owner_call(operand, false, ssa);
    }
    if is_closure_type_token(source_ty) {
        ssa.owned_closure_temporaries.insert(operand.to_string());
    } else if ssa.is_parse_parser(source_ty) {
        ssa.owned_parse_temporaries.insert(operand.to_string());
    }
    ssa.release_discarded_owned_value(operand, Some(source_ty))
}

/// 読み出しのスロットを関数の入口で空にし、すべての出口で解放する。
pub(super) fn release_read_slots(function: &mut LlvmFunction) -> bool {
    let prefix = format!("@{READ}");
    let slots = function
        .blocks
        .iter()
        .flat_map(|block| &block.instrs)
        .filter_map(|instr| match long_arrays::inner(instr) {
            LlvmInstr::Call {
                callee,
                ret_ty,
                args,
                ..
            } => {
                let name = callee.strip_prefix(&prefix)?;
                let [(pointer, slot)] = args.as_slice() else {
                    return None;
                };
                Some((
                    name.to_string(),
                    ret_ty.clone(),
                    pointer.clone(),
                    slot.clone(),
                ))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    if slots.is_empty() {
        return false;
    }
    for block in &mut function.blocks {
        let mut terminator = &block.terminator;
        while let LlvmTerminator::Located {
            terminator: inner, ..
        } = terminator
        {
            terminator = inner;
        }
        if matches!(
            terminator,
            LlvmTerminator::Ret(_) | LlvmTerminator::ExplicitReturn(_)
        ) {
            block
                .instrs
                .extend(
                    slots
                        .iter()
                        .rev()
                        .map(|(name, _, pointer, slot)| LlvmInstr::Call {
                            result: None,
                            ret_ty: "void".into(),
                            callee: format!("@{DROP}{name}"),
                            args: vec![(pointer.clone(), slot.clone())],
                        }),
                );
        }
    }
    let entry = slots.into_iter().flat_map(|(_, ty, _, slot)| {
        [
            LlvmInstr::Alloca {
                result: slot.clone(),
                ty: ty.clone(),
            },
            LlvmInstr::Store {
                ty,
                ptr: slot,
                value: "zeroinitializer".into(),
            },
        ]
    });
    function.blocks[0].instrs.splice(..0, entry);
    true
}

/// 代入される束縛の読み出し・代入・解放の関数を作る。
pub(super) fn functions(
    name: &str,
    source_ty: &str,
    ssa: &mut LlvmBuilder,
) -> (Vec<LlvmFunction>, Option<String>) {
    let ty = module_binding_llvm_type(source_ty, ssa);
    let global = module_binding_value_global_name(name);
    let pointer = ssa.pointer_type();
    let scalar = is_direct_scalar_local_type(&ty);
    // スカラー以外は、読み取りと所有者の追加の間に、別のスレッドが値を置き換えないようにする。
    let locked = !scalar && !ssa.is_wasm_target();
    let mut functions = vec![accessor(
        format!("{ASSIGN}{name}"),
        name,
        &ty,
        ("%value".into(), ty.clone()),
        None,
        locked,
        ssa,
        |ssa| {
            let old = ssa.new_tmp("module_binding_old");
            let instrs = vec![
                LlvmInstr::Load {
                    result: old.clone(),
                    ty: ty.clone(),
                    ptr: global.clone(),
                },
                LlvmInstr::Store {
                    ty: ty.clone(),
                    ptr: global.clone(),
                    value: "%value".into(),
                },
            ];
            (instrs, release(&old, &ty, source_ty, ssa))
        },
        |ssa| release("%value", &ty, source_ty, ssa),
    )];
    if !scalar {
        let owns = !is_unique_binding_type(source_ty, ssa)
            && !retain("%probe", &ty, source_ty, ssa).is_empty();
        let mut drop = Vec::new();
        if owns {
            let held = ssa.new_tmp("module_binding_held");
            drop.push(LlvmInstr::Load {
                result: held.clone(),
                ty: ty.clone(),
                ptr: "%slot".into(),
            });
            drop.extend(release(&held, &ty, source_ty, ssa));
        }
        let drop_name = sanitize_llvm_ident(&format!("{DROP}{name}"));
        functions.push(LlvmFunction {
            name: drop_name.clone(),
            params: vec![format!("{pointer} %slot")],
            ret: "void".into(),
            attributes: Vec::new(),
            blocks: vec![LlvmBlock {
                label: "entry".into(),
                instrs: drop,
                terminator: LlvmTerminator::Ret(None),
            }],
        });
        functions.push(accessor(
            format!("{READ}{name}"),
            name,
            &ty,
            ("%slot".into(), pointer.clone()),
            Some("%current".into()),
            locked,
            ssa,
            |ssa| {
                let mut instrs = vec![LlvmInstr::Load {
                    result: "%current".into(),
                    ty: ty.clone(),
                    ptr: global.clone(),
                }];
                let mut publish = Vec::new();
                if owns {
                    instrs.extend(retain("%current", &ty, source_ty, ssa));
                    publish.push(LlvmInstr::Call {
                        result: None,
                        ret_ty: "void".into(),
                        callee: format!("@{drop_name}"),
                        args: vec![(pointer.clone(), "%slot".into())],
                    });
                    publish.push(LlvmInstr::Store {
                        ty: ty.clone(),
                        ptr: "%slot".into(),
                        value: "%current".into(),
                    });
                }
                (instrs, publish)
            },
            |_| Vec::new(),
        ));
    }
    (
        functions,
        locked.then(|| format!("{LOCK} = internal global i8 0")),
    )
}

/// 束縛を初期化してから `critical` の前半を排他で実行する関数を作る。
#[allow(clippy::too_many_arguments)]
fn accessor(
    function: String,
    binding: &str,
    ty: &str,
    (parameter, parameter_ty): (String, String),
    result: Option<String>,
    locked: bool,
    ssa: &mut LlvmBuilder,
    critical: impl FnOnce(&mut LlvmBuilder) -> (Vec<LlvmInstr>, Vec<LlvmInstr>),
    abandon: impl FnOnce(&mut LlvmBuilder) -> Vec<LlvmInstr>,
) -> LlvmFunction {
    let returned =
        |value: Option<&str>| LlvmTerminator::Ret(value.map(|value| format!("{ty} {value}")));
    let mut entry = Vec::new();
    let before = ssa
        .panic_propagation
        .then(|| panic_flow::generation(ssa, &mut entry));
    entry.push(LlvmInstr::Call {
        result: Some("%initialized".into()),
        ret_ty: ty.into(),
        callee: format!(
            "@{}",
            sanitize_llvm_ident(&module_binding_cached_function_name(binding))
        ),
        args: Vec::new(),
    });
    let body = if locked { "acquire" } else { "access" };
    let mut blocks = Vec::new();
    let mut failed = None;
    let terminator = if let Some(before) = before {
        // 初期化に失敗した変数には触れない。
        failed = Some(LlvmBlock {
            label: "failed".into(),
            instrs: abandon(ssa),
            terminator: returned(result.as_ref().map(|_| "zeroinitializer")),
        });
        LlvmTerminator::BrCond {
            cond: panic_flow::changed(before, ssa, &mut entry),
            then_bb: "failed".into(),
            else_bb: body.into(),
        }
    } else {
        LlvmTerminator::Br {
            target: body.into(),
        }
    };
    blocks.push(LlvmBlock {
        label: "entry".into(),
        instrs: entry,
        terminator,
    });
    if locked {
        blocks.push(LlvmBlock {
            label: "acquire".into(),
            instrs: vec![
                LlvmInstr::Raw(format!("%held = atomicrmw xchg ptr {LOCK}, i8 1 acquire")),
                LlvmInstr::Raw("%free = icmp eq i8 %held, 0".into()),
            ],
            terminator: LlvmTerminator::BrCond {
                cond: "%free".into(),
                then_bb: "access".into(),
                else_bb: "acquire".into(),
            },
        });
    }
    let (mut instrs, after) = critical(ssa);
    if locked {
        instrs.push(LlvmInstr::Raw(format!(
            "store atomic i8 0, ptr {LOCK} release, align 1"
        )));
    }
    instrs.extend(after);
    blocks.push(LlvmBlock {
        label: "access".into(),
        instrs,
        terminator: returned(result.as_deref()),
    });
    blocks.extend(failed);
    LlvmFunction {
        name: sanitize_llvm_ident(&function),
        params: vec![format!("{parameter_ty} {parameter}")],
        ret: if result.is_some() { ty } else { "void" }.into(),
        attributes: Vec::new(),
        blocks,
    }
}
