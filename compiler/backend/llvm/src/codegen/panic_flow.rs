//! Propagates a panic into caller cleanup while preserving the call ABI.

use super::*;
use reml_analysis_model::fixed_integer_semantics::FixedIntegerType;

mod integer;

pub(super) fn effect_can_panic(effect: &str) -> bool {
    // `scope_close` は後始末から呼ぶ。続く `defer` を飛ばさないよう、後始末の終わりで確かめる。
    matches!(
        effect,
        "effect.async.join"
            | "effect.async.race_arm"
            | "effect.async.race_take"
            | "effect.async.race_wait"
            | "effect.async.scope_finish"
    )
}

pub(super) const MATH_CLAMP: StdApiId = StdApiId::from_canonical_path("std.math.clamp");

pub(super) fn resource_callback_can_panic(symbol: &str) -> bool {
    super::adt_method::can_panic(symbol)
        || library_callbacks::can_panic(symbol)
        || matches!(
            symbol,
            "reml_std_interop_resource_borrow_v1"
                | "reml_std_interop_resource_close_v1"
                | "reml_std_system_process_with_child_v1"
                | "reml_std_gpu_with_device_v1"
                | "reml_std_gui_with_frame_v1"
                | "reml_buffer_from_list_checked_v2"
                | "reml_buffer_from_iter_checked_v1"
                | reml_contracts::stdlib::v3::PARALLEL_GENERATE_SYMBOL
                | reml_contracts::stdlib::v3::PARALLEL_REDUCE_CHUNKS_SYMBOL
                | reml_contracts::stdlib::v3::PARALLEL_REDUCE_RANGE_SYMBOL
                | "reml_std_collections_iter_range_v1"
                | "reml_buffer_generate_checked_v1"
                | "reml_buffer_max_by_key_checked_v1"
                | "reml_std_collections_list_fold"
                | "reml_std_collections_array_map_v1"
                | "reml_std_text_generate_v1"
                | reml_mir::BUFFER_READ_BORROW_SYMBOL
                | "reml_std_collections_iter_collect_buffer_v1"
                | "reml_slot_borrow_checked_v1"
                | "reml_buffer_borrow_at_checked_v1"
                | "reml_read_view_borrow_at_checked_v1"
                | "reml_buffer_get_checked_v1"
                | "reml_buffer_get_i64_checked_v1"
                | "reml_buffer_get_f64_checked_v1"
                | "reml_buffer_read_at_checked_v1"
                | "reml_buffer_set_checked_v1"
                | "reml_buffer_set_i64_checked_v1"
                | "reml_buffer_set_f64_checked_v1"
                | "reml_buffer_swap_checked_v1"
                | "reml_buffer_len_checked_v1"
                | "reml_buffer_push_checked_v1"
                | "reml_buffer_push_i64_checked_v1"
                | "reml_buffer_push_f64_checked_v1"
                | "reml_buffer_pop_checked_v1"
                | "reml_queue_new_checked_v1"
                | "reml_queue_len_checked_v1"
                | "reml_queue_push_back_checked_v1"
                | "reml_queue_pop_front_checked_v1"
                | "reml_buffer_reserve_checked_v1"
                | "reml_buffer_shrink_to_fit_checked_v1"
                | "reml_std_random_shuffle_buffer_v2"
                | "reml_buffer_share_checked_v1"
                | "reml_buffer_view_checked_v1"
                | "reml_buffer_freeze_checked_v1"
                | "reml_slot_new_checked_v1"
                | "reml_slot_get_checked_v1"
                | "reml_slot_set_checked_v1"
                | "reml_slot_share_checked_v1"
                | "reml_slot_freeze_checked_v1"
                | "reml_table_new_checked_v2"
                | "reml_table_new_typed_v2"
                | "reml_table_insert_checked_v2"
                | "reml_table_remove_checked_v2"
                | "reml_table_get_checked_v2"
                | "reml_table_contains_key_checked_v2"
                | "reml_table_len_checked_v2"
                | "reml_table_update_checked_v2"
                | "reml_std_collections_map_update"
                | "reml_table_iter_checked_v2"
                | "reml_table_share_checked_v2"
                | "reml_table_freeze_checked_v2"
                | "reml_read_view_get_checked_v1"
                | "reml_read_view_len_checked_v1"
                | "reml_std_io_reader_read_buffer_v2"
                | "reml_std_io_file_reader_read_buffer_v2"
                | "reml_std_io_read_line_v2"
        )
}

pub(super) fn primitive_can_panic(expr: &MirExpr) -> bool {
    if [
        reml_contracts::stdlib::v3::PARALLEL_GENERATE,
        reml_contracts::stdlib::v3::PARALLEL_REDUCE_CHUNKS,
        reml_contracts::stdlib::v3::PARALLEL_REDUCE_RANGE,
        "base.builtin.iter.range",
        "std.math.div_ceil",
        reml_contracts::value_reads::BYTES_AT,
    ]
        .iter()
        .any(|name| expr.std_api_id == Some(StdApiId::from_canonical_path(name)))
    {
        return true;
    }
    const MATH_ABS: StdApiId = StdApiId::from_canonical_path("std.math.abs");
    const MATH_POW: StdApiId = StdApiId::from_canonical_path("std.math.pow");
    if matches!(expr.std_api_id, Some(MATH_ABS | MATH_POW))
        && FixedIntegerType::from_type_token(&expr.ty).is_some()
    {
        return true;
    }
    const BIT_IS_SET: StdApiId = StdApiId::from_canonical_path("base.intrinsics.bits.is_set");
    const LOGICAL_SHIFT_RIGHT: StdApiId =
        StdApiId::from_canonical_path("base.intrinsics.bits.logical_shift_right");
    const MODULAR_MUL: StdApiId = StdApiId::from_canonical_path("std.math.modular.mul");
    const MODULAR_POW: StdApiId = StdApiId::from_canonical_path("std.math.modular.pow");
    const FOLD: StdApiId = StdApiId::from_canonical_path("base.builtin.iter.fold");
    const TRY_FOLD: StdApiId = StdApiId::from_canonical_path("base.builtin.iter.try_fold");
    const TRY_COLLECT: StdApiId = StdApiId::from_canonical_path("base.builtin.iter.try_collect");
    const COLLECT_LIST: StdApiId =
        StdApiId::from_canonical_path("base.builtin.iter.collect_list");
    const COLLECT_BUFFER: StdApiId =
        StdApiId::from_canonical_path(reml_contracts::stdlib::v3::ITER_COLLECT_BUFFER);
    const BUFFER_FROM_ITER: StdApiId =
        StdApiId::from_canonical_path(reml_contracts::stdlib::v3::BUFFER_FROM_ITER);
    const COLLECT_SET: StdApiId = StdApiId::from_canonical_path("std.collections.iter.collect_set");
    const COLLECT_MAP: StdApiId = StdApiId::from_canonical_path("base.builtin.iter.collect_map");
    const COLLECT_TABLE: StdApiId =
        StdApiId::from_canonical_path("std.collections.iter.collect_table");
    const WITH_LINES: StdApiId = StdApiId::from_canonical_path("std.io.with_lines");
    const WITH_STDIN_LINES: StdApiId = StdApiId::from_canonical_path("std.io.with_stdin_lines");
    const WITH_READER: StdApiId = StdApiId::from_canonical_path("std.io.with_reader");
    const WITH_WRITER: StdApiId = StdApiId::from_canonical_path("std.io.with_writer");
    const WITH_ATOMIC_WRITER: StdApiId = StdApiId::from_canonical_path("std.io.fs.with_atomic_writer");
    const STREAM_READ: StdApiId = StdApiId::from_canonical_path("std.io.stream.read");
    const READ_LINE: StdApiId = StdApiId::from_canonical_path("std.io.read_line");
    const WITH_CHILD: StdApiId = StdApiId::from_canonical_path("std.os.process.with_child");
    const WITH_GUI_FRAME: StdApiId = StdApiId::from_canonical_path("std.gui.native.with_frame");
    const WITH_GPU_DEVICE: StdApiId = StdApiId::from_canonical_path("std.gpu.with_device");
    const CHAR_AT: StdApiId = StdApiId::from_canonical_path("std.text.char_at");
    const ARRAY_MAP: StdApiId =
        StdApiId::from_canonical_path(reml_contracts::stdlib::v3::ARRAY_MAP);
    const TEXT_GENERATE: StdApiId =
        StdApiId::from_canonical_path(reml_contracts::stdlib::v3::TEXT_GENERATE);
    const STRING_CHAR_AT: StdApiId = StdApiId::from_canonical_path("std.text.string.char_at");
    const STRING_SLICE: StdApiId = StdApiId::from_canonical_path("std.text.string.slice_by_scalar");
    const STRING_SLICE_FROM: StdApiId =
        StdApiId::from_canonical_path("std.text.string.slice_from_scalar");
    const UTF8_DECODER: StdApiId = StdApiId::from_canonical_path("std.text.utf8.decoder");
    const UTF8_DECODER_LOSSY: StdApiId =
        StdApiId::from_canonical_path("std.text.utf8.decoder_lossy");
    const CIVIL_IN_ZONE: StdApiId = StdApiId::from_canonical_path("official.time.civil.in_zone");
    const CIVIL_TO_TIMESTAMP: StdApiId =
        StdApiId::from_canonical_path("official.time.civil.to_timestamp");
    const JSON_NUMBER: StdApiId = StdApiId::from_canonical_path("std.encode.json.number");
    const RESOURCE_BORROW: StdApiId = StdApiId::from_canonical_path("std.c.resource.borrow");
    const RESOURCE_CLOSE: StdApiId = StdApiId::from_canonical_path("std.c.resource.close");
    if matches!(
        expr.std_api_id,
        Some(
            MATH_CLAMP
                | BIT_IS_SET
                | LOGICAL_SHIFT_RIGHT
                | MODULAR_MUL
                | MODULAR_POW
                | FOLD
                | TRY_FOLD
                | TRY_COLLECT
                | COLLECT_LIST
                | COLLECT_BUFFER
                | BUFFER_FROM_ITER
                | COLLECT_SET
                | COLLECT_MAP
                | COLLECT_TABLE
                | WITH_LINES
                | WITH_STDIN_LINES
                | WITH_READER
                | WITH_WRITER
                | WITH_ATOMIC_WRITER
                | STREAM_READ
                | READ_LINE
                | WITH_CHILD
                | WITH_GUI_FRAME
                | WITH_GPU_DEVICE
                | CHAR_AT
                | STRING_CHAR_AT
                | STRING_SLICE
                | STRING_SLICE_FROM
                | UTF8_DECODER
                | UTF8_DECODER_LOSSY
                | CIVIL_IN_ZONE
                | CIVIL_TO_TIMESTAMP
                | JSON_NUMBER
                | RESOURCE_BORROW
                | RESOURCE_CLOSE
                | TEXT_GENERATE
                | ARRAY_MAP
        )
    ) {
        return true;
    }
    if library_callbacks::reference_can_panic(expr)
        || expr
            .std_api_id
            .and_then(builtin_api_routes::resolve_direct_symbol)
            .is_some_and(resource_callback_can_panic)
    {
        return true;
    }
    match &expr.kind {
        MirExprKind::ExternCallee {
            pointer_arguments,
            owned,
            checked_function_pointer_result,
            ..
        } => pointer_arguments.iter().any(|(_, parameter)| {
            !matches!(parameter, CParameterType::Address(_))
        }) || owned.is_some() || *checked_function_pointer_result,
        MirExprKind::Binary { operator, .. } => {
            matches!(
                operator.as_str(),
                "+" | "-" | "*" | "/" | "%" | "**" | "<<" | ">>" | "lshr"
            ) && FixedIntegerType::from_type_token(&expr.ty).is_some()
        }
        MirExprKind::AsCast { target, .. } => matches!(
            target,
            MirCastTarget::SignedInt { .. }
                | MirCastTarget::UnsignedInt { .. }
                | MirCastTarget::Char
        ),
        MirExprKind::Index { .. }
        | MirExprKind::Handle { .. }
        | MirExprKind::Resume { .. }
        | MirExprKind::IterOpen { .. }
        | MirExprKind::IterNext { .. } => true,
        MirExprKind::PerformCall { effect, .. } => effect_can_panic(effect),
        _ => false,
    }
}

#[derive(Clone, Debug)]
pub(super) enum PendingValue {
    Temporary(MirExprId, String),
    Owned(String, Option<String>),
    Boxed(String),
    ReturnedResult {
        value: String,
        temporary: Option<MirExprId>,
    },
}

pub(super) fn generation(ssa: &mut LlvmBuilder, instrs: &mut Vec<LlvmInstr>) -> String {
    let result = ssa.new_tmp("panic_generation");
    instrs.push(read_generation(result.clone(), ssa));
    result
}

pub(super) fn read_generation(result: String, ssa: &mut LlvmBuilder) -> LlvmInstr {
    // On Mach-O and ELF the generation is the first field of the runtime's thread-local
    // panic state. Reading it inline lets LLVM keep the TLS address in a register and
    // drop repeated reads between calls, where a `reml_panic_generation()` call into
    // the static runtime could be neither inlined nor merged.
    if matches!(
        ssa.triple,
        Triple::LinuxGNU | Triple::LinuxGNUArm64 | Triple::AppleDarwin | Triple::AppleDarwinArm64
    ) {
        ssa.register_decl("@reml_panic_state_tls = external thread_local global i64".into());
        return LlvmInstr::Load {
            result,
            ty: "i64".into(),
            ptr: "@reml_panic_state_tls".into(),
        };
    }
    ssa.register_decl("declare i64 @reml_panic_generation()".into());
    LlvmInstr::Call {
        result: Some(result),
        ret_ty: "i64".into(),
        callee: "@reml_panic_generation".into(),
        args: Vec::new(),
    }
}

pub(super) fn changed(old: String, ssa: &mut LlvmBuilder, instrs: &mut Vec<LlvmInstr>) -> String {
    let current = generation(ssa, instrs);
    let different = ssa.new_tmp("panic_changed");
    instrs.push(LlvmInstr::Icmp {
        result: different.clone(),
        pred: "ne".into(),
        ty: "i64".into(),
        lhs: old,
        rhs: current,
    });
    different
}

pub(super) fn check_boxed_callback(
    previous: Option<String>,
    result: &str,
    ssa: &mut LlvmBuilder,
    instrs: &mut Vec<LlvmInstr>,
    blocks: &mut Vec<LlvmBlock>,
) -> &'static str {
    let Some(previous) = previous else {
        return "entry";
    };
    let condition = changed(previous, ssa, instrs);
    blocks.push(LlvmBlock {
        label: "entry".into(),
        instrs: std::mem::take(instrs),
        terminator: LlvmTerminator::BrCond {
            cond: condition,
            then_bb: "failed".into(),
            else_bb: "convert".into(),
        },
    });
    blocks.push(LlvmBlock {
        label: "failed".into(),
        instrs: vec![release_inline_arc(result.into(), ssa)],
        terminator: LlvmTerminator::Ret(Some(format!("{} null", ssa.pointer_type()))),
    });
    "convert"
}

pub(super) fn finish(ssa: &mut LlvmBuilder) -> LlvmInstr {
    ssa.register_decl("declare void @reml_panic_finish()".into());
    LlvmInstr::Call {
        result: None,
        ret_ty: "void".into(),
        callee: "@reml_panic_finish".into(),
        args: Vec::new(),
    }
}

pub(super) fn placeholder(ty: &str) -> LlvmTerminator {
    LlvmTerminator::ExplicitReturn((ty != "void").then(|| format!("{ty} zeroinitializer")))
}

fn panic_return(ssa: &LlvmBuilder) -> LlvmTerminator {
    match ssa.return_abi.as_ref().expect("関数の戻り値 ABI") {
        explicit_return::ReturnAbi::Direct(ty) => placeholder(ty),
        explicit_return::ReturnAbi::Boxed => placeholder(&ssa.pointer_type()),
    }
}

pub(super) fn propagate(
    label: String,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Vec<LlvmBlock> {
    if !returns_scope_error(expr_map, ssa) {
        return unwind(label, expr_map, ssa, None, panic_return(ssa), true);
    }
    // `try spawn` の子が返した `Err` を、`scope` を抜けた関数の戻り値にする。
    let exit = format!("{label}.scope_return");
    let terminal = LlvmTerminator::Br {
        target: exit.clone(),
    };
    let mut blocks = unwind(label, expr_map, ssa, None, terminal, true);
    if ssa.in_handle_target {
        blocks.push(handle_escape::leave_scope_error(exit, ssa));
        return blocks;
    }
    let ptr = ssa.pointer_type();
    let callee = "@reml_panic_take_scope_return_v1";
    ssa.register_decl(format!("declare {ptr} {callee}()"));
    let value = ssa.new_tmp("scope_error");
    blocks.push(LlvmBlock {
        label: exit,
        instrs: vec![LlvmInstr::Call {
            result: Some(value.clone()),
            ret_ty: ptr.clone(),
            callee: callee.into(),
            args: Vec::new(),
        }],
        terminator: LlvmTerminator::ExplicitReturn(Some(format!("{ptr} {value}"))),
    });
    blocks
}

/// この関数が `scope` の子の `Err` を返しうるか。`defer` の中の失敗は、その後始末へ戻る。
fn returns_scope_error(expr_map: &HashMap<MirExprId, &MirExpr>, ssa: &mut LlvmBuilder) -> bool {
    if ssa.is_wasm_target() || ssa.defer_exit.is_some() {
        return false;
    }
    let returns_pointer = match ssa.return_abi.as_ref().expect("関数の戻り値 ABI") {
        explicit_return::ReturnAbi::Direct(ty) => *ty == ssa.pointer_type(),
        explicit_return::ReturnAbi::Boxed => true,
    };
    returns_pointer
        && *ssa.has_task_scope.get_or_insert_with(|| {
            expr_map.values().any(|expr| {
                matches!(&expr.kind, MirExprKind::PerformCall { effect, .. }
                    if effect == "effect.async.scope_enter")
            })
        })
}

pub(super) fn cancellation_checkpoint(
    label: String,
    next: String,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Vec<LlvmBlock> {
    let cancelled = format!("{label}.cancelled");
    let test = ssa.new_tmp("task_cancelled");
    let poll = "@reml_native_task_poll_cancellation_v1";
    ssa.register_decl(format!("declare zeroext i1 {poll}()"));
    let mut blocks = vec![LlvmBlock {
        label,
        instrs: vec![LlvmInstr::Call {
            result: Some(test.clone()),
            ret_ty: "zeroext i1".into(),
            callee: poll.into(),
            args: Vec::new(),
        }],
        terminator: LlvmTerminator::BrCond {
            cond: test,
            then_bb: cancelled.clone(),
            else_bb: next,
        },
    }];
    blocks.extend(propagate(cancelled, expr_map, ssa));
    blocks
}

fn branch(label: String, instrs: Vec<LlvmInstr>, target: String) -> LlvmBlock {
    LlvmBlock {
        label,
        instrs,
        terminator: LlvmTerminator::Br { target },
    }
}

fn summary(blocks: &[LlvmBlock]) -> Vec<BasicBlock> {
    blocks.iter().map(llvm_block_to_basic_block).collect()
}

#[derive(Clone, Debug)]
pub(super) struct DeferExit {
    scope_depth: usize,
    pending_depth: usize,
    continuation: String,
}

fn cleanup_marker(ssa: &mut LlvmBuilder, symbol: &str) -> LlvmInstr {
    ssa.register_decl(format!("declare void @{symbol}()"));
    LlvmInstr::Call {
        result: None,
        ret_ty: "void".into(),
        callee: format!("@{symbol}"),
        args: Vec::new(),
    }
}

/// This location excludes reservations that have already started.
fn run_scope_defers(
    mut label: String,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    blocks: &mut Vec<LlvmBlock>,
) -> String {
    let scope = ssa.return_scopes.last_mut().expect("有効なスコープ");
    let actions = std::mem::take(&mut scope.defers);
    let was_running = std::mem::replace(&mut ssa.running_defer, true);
    for (index, id) in actions.into_iter().rev().enumerate() {
        let next = format!("{label}.defer{index}");
        let action = format!("{next}.action");
        let completed = format!("{next}.completed");
        let mut start: Vec<_> = effect_defer::unregister(id, ssa).into_iter().collect();
        start.push(cleanup_marker(ssa, "reml_panic_cleanup_enter"));
        blocks.push(branch(label, start, action.clone()));
        let boundary = DeferExit {
            scope_depth: ssa.scopes.len(),
            pending_depth: ssa.pending_exit.len(),
            continuation: completed.clone(),
        };
        let previous = ssa.defer_exit.replace(boundary);
        let (_, mut code, operand, terminated) =
            lower_expr_to_operand_blocks(action, id, expr_map, ssa, &completed, None);
        ssa.defer_exit = previous;
        if !terminated {
            if let (Some((value, _)), Some(block)) = (operand, code.last_mut()) {
                block
                    .instrs
                    .extend(release_borrowed_call_temporary(id, &value, expr_map, ssa));
            }
        }
        blocks.extend(code);
        let end = cleanup_marker(ssa, "reml_panic_cleanup_leave");
        blocks.push(branch(completed, vec![end], next.clone()));
        label = next;
    }
    ssa.running_defer = was_running;
    label
}

fn checked_scope_defers(
    label: String,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    blocks: &mut Vec<LlvmBlock>,
) -> String {
    if ssa
        .return_scopes
        .last()
        .is_none_or(|scope| scope.defers.is_empty())
    {
        return label;
    }
    let actions = format!("{label}.actions");
    let mut instrs = Vec::new();
    let before = generation(ssa, &mut instrs);
    blocks.push(branch(label, instrs, actions.clone()));
    let after = run_scope_defers(actions, expr_map, ssa, blocks);
    let failed = format!("{after}.failed");
    let continued = format!("{after}.continued");
    let mut instrs = Vec::new();
    let changed = changed(before.clone(), ssa, &mut instrs);
    blocks.push(LlvmBlock {
        label: after,
        instrs,
        terminator: LlvmTerminator::BrCond {
            cond: changed,
            then_bb: failed.clone(),
            else_bb: continued.clone(),
        },
    });
    let pending_depth = ssa
        .defer_exit
        .as_ref()
        .map_or(0, |boundary| boundary.pending_depth);
    let pending_result =
        ssa.pending_exit[pending_depth..]
            .iter()
            .rev()
            .find_map(|value| match value {
                PendingValue::ReturnedResult { value, .. } => Some(value.clone()),
                _ => None,
            });
    let mut failure = propagate(failed, expr_map, ssa);
    if let Some(value) = pending_result {
        let ptr = ssa.pointer_type();
        let callee = "@reml_panic_keep_returned_error_v1";
        ssa.register_decl(format!("declare void {callee}({ptr}, i64)"));
        failure[0].instrs.insert(
            0,
            LlvmInstr::Call {
                result: None,
                ret_ty: "void".into(),
                callee: callee.into(),
                args: vec![(ptr, value), ("i64".into(), before)],
            },
        );
    }
    blocks.extend(failure);
    continued
}

pub(super) fn unwind(
    label: String,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    escaping: Option<&str>,
    terminal: LlvmTerminator,
    panicking: bool,
) -> Vec<LlvmBlock> {
    unwind_to(label, expr_map, ssa, escaping, terminal, panicking, (0, 0))
}

/// `break` が運ぶ値。
pub(super) enum JumpValue {
    Expr(MirExprId),
    /// `handle` の対象の計算から受け取った、所有権付きの値とその型。
    Received(EmittedValue, Option<String>),
}

pub(super) fn loop_jump(
    label: String,
    expr_id: MirExprId,
    action: reml_mir::MirLoopAction,
    value: Option<JumpValue>,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> OperandBlockLowering {
    use reml_mir::MirLoopAction;
    let Some(target) = ssa.loop_targets.last().cloned().filter(|target| {
        ssa.defer_exit
            .as_ref()
            .is_none_or(|defer| target.scope_depth >= defer.scope_depth)
    }) else {
        if ssa.in_handle_target && ssa.defer_exit.is_none() {
            return leave_enclosing_loop(label, expr_id, action, value, expr_map, ssa);
        }
        ssa.record_recovery_error(
            "backend.lowering.loop_context_missing",
            "ループ内の退出先",
            "退出先を持たない式",
            "MIRのループ制御には同じ実行境界のループが必要です",
        );
        return (Vec::new(), Vec::new(), None, true);
    };
    let destination = match action {
        MirLoopAction::Break => &target.exit,
        MirLoopAction::Continue => &target.head,
    };
    let terminal = LlvmTerminator::Br {
        target: destination.clone(),
    }
    .with_debug_expr_id(expr_id);
    if target.result.is_none() && value.is_none() || action == MirLoopAction::Continue {
        let blocks = unwind_to(
            label,
            expr_map,
            ssa,
            None,
            terminal,
            false,
            (target.scope_depth, target.pending_depth),
        );
        return (summary(&blocks), blocks, None, true);
    }

    let mut received = None;
    let mut evaluated_id = None;
    let (evaluated, mut blocks, mut operand) = match value {
        Some(JumpValue::Expr(id)) => {
            evaluated_id = Some(id);
            let evaluated = format!("{label}.value");
            let (basic_blocks, blocks, operand, terminated) =
                lower_expr_to_operand_blocks(label, id, expr_map, ssa, &evaluated, None);
            if terminated {
                return (basic_blocks, blocks, None, true);
            }
            let (operand, ty) = recover_missing_body_operand(operand, ssa);
            (
                evaluated,
                blocks,
                EmittedValue {
                    ty,
                    operand,
                    instrs: Vec::new(),
                },
            )
        }
        Some(JumpValue::Received(value, ty)) => {
            received = ty;
            (label, Vec::new(), value)
        }
        None => (label, Vec::new(), emit_unit_value(ssa)),
    };
    let Some(result) = target.result else {
        ssa.record_recovery_error(
            "backend.lowering.loop_result_missing",
            "値を受け取るループ",
            "値の受け取り先がないループ",
            "値付きの break が完了するにはループの結果の受け取り先が必要です",
        );
        return (summary(&blocks), blocks, None, true);
    };

    let mut exit = ssa.clone();
    let source_ty = evaluated_id
        .and_then(|id| expr_map.get(&id))
        .map(|expr| expr.ty.as_str())
        .or(received.as_deref());
    if evaluated_id.is_some_and(|id| {
        prepare_binding_ownership(id, source_ty, expr_map, &mut exit, &mut operand.instrs)
    }) {
        operand.instrs.extend(if operand.ty == exit.string_type() {
            emit_raw_string_owner_call(&operand.operand, true, &mut exit)
        } else {
            emit_returned_parameter_retain(&operand.operand, &operand.ty, source_ty, &mut exit)
        });
    }
    let operand = coerce_emitted_value_to_llvm_type(
        operand,
        &result.llvm_ty,
        source_ty,
        &mut exit,
        "break",
    );
    let cleanup = format!("{evaluated}.cleanup");
    let commit = format!("{evaluated}.commit");
    blocks.push(branch(evaluated, operand.instrs, cleanup.clone()));
    // Keep the result live during successful cleanup and release it if cleanup panics.
    exit.pending_exit.insert(
        target.pending_depth,
        PendingValue::Owned(operand.operand.clone(), source_ty.map(str::to_owned)),
    );
    blocks.extend(unwind_to(
        cleanup,
        expr_map,
        &mut exit,
        None,
        LlvmTerminator::Br {
            target: commit.clone(),
        },
        false,
        (target.scope_depth, target.pending_depth + 1),
    ));
    ssa.counter = exit.counter;
    blocks.push(LlvmBlock {
        label: commit,
        instrs: vec![LlvmInstr::Store {
            ty: result.llvm_ty,
            ptr: result.slot,
            value: operand.operand,
        }],
        terminator: terminal,
    });
    (summary(&blocks), blocks, None, true)
}

/// `handle` の対象の中から、`handle` を囲むループを抜けるか、次の回へ進む。
fn leave_enclosing_loop(
    label: String,
    expr_id: MirExprId,
    action: reml_mir::MirLoopAction,
    value: Option<JumpValue>,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> OperandBlockLowering {
    use handle_escape::Kind;
    let blocks = match value {
        Some(JumpValue::Expr(id)) => {
            return explicit_return::lower(
                label,
                expr_id,
                Some(id),
                Kind::BreakValue,
                expr_map,
                ssa,
            )
        }
        Some(JumpValue::Received(value, ty)) => explicit_return::conclude(
            label,
            expr_id,
            value,
            ty.as_deref(),
            Kind::BreakValue,
            expr_map,
            ssa,
        ),
        None => {
            let kind = match action {
                reml_mir::MirLoopAction::Break => Kind::Break,
                reml_mir::MirLoopAction::Continue => Kind::Continue,
            };
            let leave = handle_escape::leave(kind, None, &label, ssa);
            let terminal = leave.terminal.with_debug_expr_id(expr_id);
            let mut blocks = unwind(label, expr_map, ssa, None, terminal, false);
            blocks.extend(leave.block);
            blocks
        }
    };
    (summary(&blocks), blocks, None, true)
}

fn unwind_to(
    mut label: String,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    mut escaping: Option<&str>,
    terminal: LlvmTerminator,
    panicking: bool,
    (target_scope, target_pending): (usize, usize),
) -> Vec<LlvmBlock> {
    let mut exit = ssa.clone();
    exit.evaluated_operands.clear();
    let mut blocks = Vec::new();
    let boundary = if panicking {
        exit.defer_exit.clone()
    } else {
        None
    };
    let scope_depth = boundary
        .as_ref()
        .map_or(target_scope, |boundary| boundary.scope_depth);
    let terminal = boundary
        .as_ref()
        .map_or(terminal, |boundary| LlvmTerminator::Br {
            target: boundary.continuation.clone(),
        });
    if panicking || target_scope != 0 {
        let mut instrs = Vec::new();
        let pending_depth = boundary
            .as_ref()
            .map_or(target_pending, |boundary| boundary.pending_depth);
        for value in exit.pending_exit.split_off(pending_depth).into_iter().rev() {
            instrs.extend(match value {
                PendingValue::Temporary(id, value)
                | PendingValue::ReturnedResult {
                    value,
                    temporary: Some(id),
                } => release_borrowed_call_temporary(id, &value, expr_map, &mut exit),
                PendingValue::Owned(value, ty) => {
                    if matches!(ty.as_deref(), Some("Str" | "String")) {
                        emit_raw_string_owner_call(&value, false, &mut exit)
                    } else {
                        exit.release_discarded_owned_value(&value, ty.as_deref())
                    }
                }
                PendingValue::Boxed(value)
                | PendingValue::ReturnedResult {
                    value,
                    temporary: None,
                } => {
                    vec![release_inline_arc(value, &mut exit)]
                }
            });
        }
        if !instrs.is_empty() {
            let next = format!("{label}.discard");
            blocks.push(branch(label, instrs, next.clone()));
            label = next;
        }
    }
    loop {
        if exit.scopes.len() == scope_depth {
            blocks.push(LlvmBlock {
                label,
                instrs: Vec::new(),
                terminator: terminal,
            });
            break;
        }
        // 引数の途中で退出するときは、確立済みの要素借用を先に終える。
        let releases = storage_loans::release_scope_projections(expr_map, &mut exit);
        if !releases.is_empty() {
            let next = format!("{label}.storage_released");
            blocks.push(branch(label, releases, next.clone()));
            label = next;
        }
        let after_defers = if panicking {
            run_scope_defers(label, expr_map, &mut exit, &mut blocks)
        } else {
            checked_scope_defers(label, expr_map, &mut exit, &mut blocks)
        };
        let escaped = escaping.filter(|name| {
            exit.scopes
                .last()
                .is_some_and(|scope| scope.contains_key(*name))
        });
        if escaped.is_some() {
            escaping = None;
        }
        let releases = explicit_return::scope_releases(expr_map, &mut exit, escaped);
        if exit.scopes.len() == scope_depth + 1 {
            blocks.push(LlvmBlock {
                label: after_defers,
                instrs: releases,
                terminator: terminal,
            });
            break;
        }
        let outer = format!("{after_defers}.outer");
        blocks.push(branch(after_defers, releases, outer.clone()));
        label = outer;
        exit.pop_scope();
    }
    ssa.counter = exit.counter;
    blocks
}

pub(super) fn emit_checked_blocks(
    label: String,
    expr: &MirExpr,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    next_label: &str,
) -> OperandBlockLowering {
    if !ssa.is_wasm_target() {
        if let Some(lowered) = integer::lower(&label, expr, expr_map, ssa, next_label) {
            return lowered;
        }
        if let Some(lowered) =
            fixed_array::lower_checked_read(&label, expr, expr_map, ssa, next_label)
        {
            return lowered;
        }
    }
    ssa.record_panic_checkpoint = true;
    let mut result = emit_value_expr(expr.id, expr_map, ssa);
    ssa.record_panic_checkpoint = false;
    let mut checkpoint = ssa.panic_checkpoint.take();
    let escape_slot = ssa.handle_escape_slot.take();
    abandonment::hold_across_calls(
        expr,
        &mut result.instrs,
        checkpoint.as_mut(),
        expr_map,
        ssa,
    );
    let diverges = expr.ty == "Never";
    let success = |label, instrs| {
        if diverges {
            LlvmBlock {
                label,
                instrs,
                terminator: LlvmTerminator::Unreachable.with_debug_expr_id(expr.id),
            }
        } else {
            branch(label, instrs, next_label.into())
        }
    };
    let Some(checkpoint) = checkpoint else {
        let blocks = vec![success(label, result.instrs)];
        return (
            summary(&blocks),
            blocks,
            (!diverges).then_some((result.operand, result.ty)),
            diverges,
        );
    };
    // 呼び出しの後に結果を使う命令があると、パニック時の無効な値を読む。
    if checkpoint == result.instrs.len()
        && explicit_return::can_elide_tail_panic_check(expr, expr_map, ssa)
    {
        let blocks = vec![success(label, result.instrs)];
        return (
            summary(&blocks),
            blocks,
            (!diverges).then_some((result.operand, result.ty)),
            diverges,
        );
    }
    let continued = format!("{label}.call_ok");
    let failed = format!("{label}.panic");
    let rest = result.instrs.split_off(checkpoint);
    let mut before = Vec::new();
    let previous = generation(ssa, &mut before);
    before.extend(result.instrs);
    let failed_test = changed(previous, ssa, &mut before);
    let mut blocks = vec![LlvmBlock {
        label,
        instrs: before,
        terminator: LlvmTerminator::BrCond {
            cond: failed_test,
            then_bb: failed.clone(),
            else_bb: continued.clone(),
        }
        .with_debug_expr_id(expr.id),
    }];
    blocks.extend(propagate_checked(failed, expr, expr_map, ssa));
    if let Some(slot) = escape_slot {
        let completed = format!("{continued}.completed");
        blocks.extend(handle_escape::dispatch(
            continued,
            completed.clone(),
            &slot,
            expr,
            expr_map,
            ssa,
        ));
        blocks.push(success(completed, rest));
    } else {
        blocks.push(success(continued, rest));
    }
    (
        summary(&blocks),
        blocks,
        (!diverges).then_some((result.operand, result.ty)),
        diverges,
    )
}

pub(super) fn propagate_checked(
    failed: String,
    expr: &MirExpr,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Vec<LlvmBlock> {
    let mark = ssa.pending_exit.len();
    if let MirExprKind::Index { target, .. } = expr.kind {
        // 範囲外では要素を取得せず、評価済みの対象だけを解放する。
        // `m.rows[y][x]` は `m` を先に評価している。
        let owner = inline_aggregate::element_operands(expr.id, expr_map, ssa)
            .map_or(target, |operands| operands[0]);
        if let Some((_, value)) = ssa.evaluated_operands.get(&owner) {
            ssa.pending_exit
                .push(PendingValue::Temporary(owner, value.clone()));
        }
    }
    let cleanup = propagate(failed, expr_map, ssa);
    ssa.pending_exit.truncate(mark);
    cleanup
}

pub(super) fn raise(
    label: String,
    expr: &MirExpr,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> OperandBlockLowering {
    let MirExprKind::Panic { argument } = expr.kind else {
        unreachable!()
    };
    let (mut instrs, data, length, owner) = if let Some(id) = argument {
        let message = emit_value_expr(id, expr_map, ssa);
        let string_ty = ssa.string_type();
        let message = coerce_emitted_value_to_llvm_type(message, &string_ty, None, ssa, "panic");
        let data = ssa.new_tmp("panic_data");
        let length = ssa.new_tmp("panic_length");
        let mut instrs = message.instrs;
        instrs.push(LlvmInstr::Raw(format!(
            "{data} = extractvalue {string_ty} {}, 0",
            message.operand
        )));
        instrs.push(LlvmInstr::Raw(format!(
            "{length} = extractvalue {string_ty} {}, 1",
            message.operand
        )));
        let length_ty = ssa.type_mapping.target_sized_integer_type();
        let length = if length_ty == "i64" {
            length
        } else {
            let wide = ssa.new_tmp("panic_length_wide");
            instrs.push(LlvmInstr::Raw(format!(
                "{wide} = sext {length_ty} {length} to i64"
            )));
            wide
        };
        (instrs, data, length, Some((id, message.operand)))
    } else {
        (Vec::new(), "null".into(), "0".into(), None)
    };
    instrs.push(raise_message(data, length, ssa));
    if let Some((id, value)) = owner {
        instrs.extend(release_borrowed_call_temporary(id, &value, expr_map, ssa));
    }
    let after = format!("{label}.raised");
    let mut blocks = vec![branch(label, instrs, after.clone())];
    blocks.extend(propagate(after, expr_map, ssa));
    (summary(&blocks), blocks, None, true)
}

pub(super) fn null_result_failure_message(symbol: &str) -> Option<&'static str> {
    match symbol {
        "reml_std_text_char_at_v1" | "reml_std_text_string_char_at_v1" => {
            Some("string character index is outside the string")
        }
        "reml_std_text_utf8_decoder_v1" | "reml_std_text_utf8_decoder_lossy_v1" => {
            Some("UTF-8 decoder limits must be between 1 byte and 16 MiB")
        }
        "reml_official_time_in_zone_v1" => {
            Some("official time in_zone requires a representable wall-clock Timestamp and TimeZone")
        }
        "reml_official_time_to_timestamp_v1" => {
            Some("official time to_timestamp requires a valid ZonedDateTime")
        }
        "reml_std_encode_json_number_v1" => Some("Json.number requires a finite numeric value"),
        _ => None,
    }
}

pub(super) fn raise_on_null_result(
    value: &str,
    message: &str,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) {
    let missing = ssa.new_tmp("result_missing");
    let failed = ssa.new_tmp("result_invalid");
    let joined = ssa.new_tmp("result_checked");
    let (data, len) = ssa.intern_string_literal(message);
    instrs.extend([
        LlvmInstr::Icmp {
            result: missing.clone(),
            pred: "eq".into(),
            ty: ssa.pointer_type(),
            lhs: value.into(),
            rhs: "null".into(),
        },
        LlvmInstr::Raw(format!("br i1 {missing}, label {failed}, label {joined}")),
        LlvmInstr::Raw(format!("{}:", failed.trim_start_matches('%'))),
        raise_message(data, len.to_string(), ssa),
        LlvmInstr::Raw(format!("br label {joined}")),
        LlvmInstr::Raw(format!("{}:", joined.trim_start_matches('%'))),
    ]);
}

pub(super) fn raise_message(data: String, length: String, ssa: &mut LlvmBuilder) -> LlvmInstr {
    ssa.register_decl("declare void @reml_panic_raise(ptr, i64)".into());
    LlvmInstr::Call {
        result: None,
        ret_ty: "void".into(),
        callee: "@reml_panic_raise".into(),
        args: vec![(ssa.pointer_type(), data), ("i64".into(), length)],
    }
}

pub(super) fn block_tail(
    label: String,
    block: MirExprId,
    tail: Option<MirExprId>,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    next_label: &str,
) -> OperandBlockLowering {
    let defer_label = format!("{label}.cleanup");
    let (mut blocks, operand) = if let Some(tail) = tail {
        let (basic, llvm, operand, terminated) =
            lower_expr_to_operand_blocks(label, tail, expr_map, ssa, &defer_label, None);
        if terminated {
            return (basic, llvm, None, true);
        }
        (llvm, operand)
    } else {
        (
            vec![branch(label, Vec::new(), defer_label.clone())],
            Some(("null".into(), ssa.pointer_type())),
        )
    };
    let mark = ssa.pending_exit.len();
    if let (Some(tail), Some((value, ty))) = (tail, operand.as_ref()) {
        let pending = if *ty == ssa.pointer_type()
            && ssa.return_positions.contains(&block)
            && expr_map
                .get(&tail)
                .and_then(|expr| result_ok_type_label(&expr.ty))
                .is_some()
        {
            PendingValue::ReturnedResult {
                value: value.clone(),
                temporary: Some(tail),
            }
        } else {
            PendingValue::Temporary(tail, value.clone())
        };
        ssa.pending_exit.push(pending);
    }
    let continuation = checked_scope_defers(defer_label, expr_map, ssa, &mut blocks);
    ssa.pending_exit.truncate(mark);
    let escaped = tail.and_then(|id| direct_local_name(id, expr_map));
    let mut releases = Vec::new();
    if let (Some(tail), Some((value, ty))) = (tail, operand.as_ref()) {
        super::retain_block_tail(
            tail,
            value,
            ty,
            escaped.as_deref(),
            expr_map,
            ssa,
            &mut releases,
        );
    }
    releases.extend(explicit_return::scope_releases(
        expr_map,
        ssa,
        escaped.as_deref(),
    ));
    blocks.push(branch(continuation, releases, next_label.into()));
    (summary(&blocks), blocks, operand, false)
}
