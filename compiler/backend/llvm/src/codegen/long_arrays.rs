//! Keeps long scalar arrays in memory instead of passing them through LLVM values.
//!
//! LLVM splits an aggregate value such as `[4096 x double]` into one node per element, and `llc`
//! then schedules and allocates each of them. The time grows much faster than the length, and
//! from 65,536 elements `llc` crashes. Lowering code can still produce whole-array values: this
//! pass runs on the finished function and turns a load whose result is only stored into a copy
//! from memory to memory.

use super::fixed_array::{llvm_shape, UNROLLED_REPEAT};
use super::ir::sanitize_llvm_label;
use super::*;
use reml_analysis_model::fixed_integer_semantics::FixedArrayElement;

/// Prefix of the tables that hold constant elements. Nothing writes to them.
pub(super) const CONSTANT_PREFIX: &str = "@.reml.array.";
pub(super) const MEMCPY: &str = "declare void @llvm.memcpy.p0.p0.i64(ptr, ptr, i64, i1)";
pub(super) const MEMSET: &str = "declare void @llvm.memset.p0.i64(ptr, i8, i64, i1)";

/// Caller-owned memory that receives a returned long array.
const RETURN_ADDRESS: &str = "%.reml.array.return";

/// Returns the element and total sizes in bytes of an array that must stay in memory.
fn long_array(ty: &str) -> Option<(u64, u64)> {
    let shape = llvm_shape(ty).filter(|shape| shape.length > UNROLLED_REPEAT)?;
    let element = match shape.element {
        FixedArrayElement::Integer(integer) => u64::from(integer.bits) / 8,
        FixedArrayElement::Float64 => 8,
    };
    Some((element, element.checked_mul(shape.length)?))
}

/// Largest total of long arrays in one function. The main thread of the supported targets has a
/// stack of about 8 MiB, and other frames need a part of it.
pub(super) const STACK_LIMIT: u64 = 7 << 20;

/// Returns the bytes that a finished function reserves on the stack for long arrays.
pub(super) fn stack_bytes(function: &LlvmFunction) -> u64 {
    function
        .blocks
        .iter()
        .flat_map(|block| &block.instrs)
        .filter_map(|instr| match inner(instr) {
            LlvmInstr::Alloca { ty, .. } | LlvmInstr::EntryAlloca { ty, .. } => long_array(ty),
            _ => None,
        })
        .fold(0, |total, (_, bytes)| total.saturating_add(bytes))
}

/// Returns the instruction without its source locations.
pub(super) fn inner(instr: &LlvmInstr) -> &LlvmInstr {
    match instr {
        LlvmInstr::Located { instr, .. } => inner(instr),
        other => other,
    }
}

fn with_location(instr: LlvmInstr, id: Option<MirExprId>) -> LlvmInstr {
    match id {
        Some(id) => instr.with_fallback_debug_expr_id(id),
        None => instr,
    }
}

fn copy(ty: &str, destination: &str, source: &str) -> Option<LlvmInstr> {
    let (align, bytes) = long_array(ty)?;
    Some(LlvmInstr::Raw(format!(
        "call void @llvm.memcpy.p0.p0.i64(ptr align {align} {destination}, ptr align {align} {source}, i64 {bytes}, i1 false)"
    )))
}

fn clear(ty: &str, destination: &str) -> Option<LlvmInstr> {
    let (align, bytes) = long_array(ty)?;
    Some(LlvmInstr::Raw(format!(
        "call void @llvm.memset.p0.i64(ptr align {align} {destination}, i8 0, i64 {bytes}, i1 false)"
    )))
}

/// Passes and returns long arrays by address. Returns whether the function changed.
///
/// The array type alone decides the convention, so a caller needs nothing but its own call to
/// match the callee. The callee must not see later changes, so a caller passes its own copy.
pub(super) fn pass_by_address(function: &mut LlvmFunction) -> bool {
    let mut parameters = Vec::new();
    for parameter in &mut function.params {
        let Some((ty, name)) = parameter.rsplit_once(' ') else {
            continue;
        };
        if long_array(ty).is_some() {
            let address = format!("{name}.address");
            parameters.push(LlvmInstr::Load {
                result: name.into(),
                ty: ty.into(),
                ptr: address.clone(),
            });
            *parameter = format!("ptr {address}");
        }
    }
    let mut changed = !parameters.is_empty();
    let returns = long_array(&function.ret).is_some();
    let mut slots = 0;
    let mut slot = |ty: &str, instrs: &mut Vec<LlvmInstr>| {
        let result = format!("%.reml.array.{slots}");
        slots += 1;
        instrs.push(LlvmInstr::EntryAlloca {
            result: result.clone(),
            ty: ty.into(),
        });
        result
    };
    for block in &mut function.blocks {
        let mut instrs = Vec::with_capacity(block.instrs.len());
        for instr in std::mem::take(&mut block.instrs) {
            let id = instr.debug_expr_id();
            let LlvmInstr::Call {
                result,
                ret_ty,
                callee,
                args,
            } = inner(&instr)
            else {
                instrs.push(instr);
                continue;
            };
            let returned = long_array(ret_ty).is_some();
            if !returned && args.iter().all(|(ty, _)| long_array(ty).is_none()) {
                instrs.push(instr);
                continue;
            }
            changed = true;
            let mut lowered = Vec::with_capacity(args.len() + 1);
            for (ty, value) in args {
                if long_array(ty).is_none() {
                    lowered.push((ty.clone(), value.clone()));
                    continue;
                }
                let address = slot(ty, &mut instrs);
                let store = LlvmInstr::Store {
                    ty: ty.clone(),
                    ptr: address.clone(),
                    value: value.clone(),
                };
                instrs.push(with_location(store, id));
                lowered.push(("ptr".into(), address));
            }
            let address = returned.then(|| slot(ret_ty, &mut instrs));
            if let Some(address) = &address {
                lowered.insert(0, ("ptr".into(), address.clone()));
            }
            let call = LlvmInstr::Call {
                result: result.clone().filter(|_| !returned),
                ret_ty: if returned { "void" } else { ret_ty }.into(),
                callee: callee.clone(),
                args: lowered,
            };
            instrs.push(with_location(call, id));
            if let Some((result, ptr)) = result.clone().zip(address) {
                let load = LlvmInstr::Load {
                    result,
                    ty: ret_ty.clone(),
                    ptr,
                };
                instrs.push(with_location(load, id));
            }
        }
        if returns {
            let id = block.terminator.debug_expr_id();
            if let Some(value) = block.terminator.returned_value_mut().and_then(Option::take) {
                // 型の違う値が来たら、黙って捨てずに LLVM の検証で止める。
                let value = value
                    .strip_prefix(function.ret.as_str())
                    .unwrap_or(value.as_str());
                let store = LlvmInstr::Store {
                    ty: function.ret.clone(),
                    ptr: RETURN_ADDRESS.into(),
                    value: value.trim().into(),
                };
                instrs.push(with_location(store, id));
            }
        }
        block.instrs = instrs;
    }
    if returns {
        function.params.insert(0, format!("ptr {RETURN_ADDRESS}"));
        function.ret = "void".into();
    }
    if let Some(entry) = function.blocks.first_mut() {
        entry.instrs.splice(..0, parameters);
    }
    changed || returns
}

/// Calls `visit` with every local name mentioned in an operand text.
fn local_names<'a>(text: &'a str, mut visit: impl FnMut(&'a str)) {
    for (start, _) in text.match_indices('%') {
        let name = &text[start..];
        let end = name[1..]
            .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '$' | '-')))
            .map_or(name.len(), |end| end + 1);
        visit(&name[..end]);
    }
}

/// Returns whether an instruction leaves every array in memory unchanged.
fn keeps_memory(instr: &LlvmInstr) -> bool {
    match inner(instr) {
        LlvmInstr::Comment(_)
        | LlvmInstr::Alloca { .. }
        | LlvmInstr::EntryAlloca { .. }
        | LlvmInstr::Load { .. }
        | LlvmInstr::BinOp { .. }
        | LlvmInstr::Icmp { .. }
        | LlvmInstr::Fcmp { .. }
        | LlvmInstr::And { .. }
        | LlvmInstr::Or { .. }
        | LlvmInstr::Select { .. }
        | LlvmInstr::ExtractValue { .. }
        | LlvmInstr::Phi { .. } => true,
        LlvmInstr::Raw(text) => text.contains(" = getelementptr "),
        _ => false,
    }
}

/// A whole-array value produced by a `load` or a `phi`.
struct Value {
    ty: String,
    /// Memory that holds the value for as long as the value is used.
    place: String,
    /// An instruction other than a store or a converted `phi` needs the value itself.
    needs_value: bool,
    /// Blocks in which each use occurs. A `phi` uses the value at the end of the incoming block.
    uses: Vec<Use>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Use {
    /// Block and instruction index.
    Store(usize, usize),
    /// Incoming block.
    Phi(usize),
}

/// Rewrites whole-array copies. Returns whether the function changed.
pub(super) fn keep_in_memory(
    function: &mut LlvmFunction,
    decls: &mut impl FnMut(&'static str),
) -> bool {
    let touches_long_array = |instr: &LlvmInstr| match inner(instr) {
        LlvmInstr::Load { ty, .. } | LlvmInstr::Store { ty, .. } | LlvmInstr::Phi { ty, .. } => {
            long_array(ty).is_some()
        }
        _ => false,
    };
    if !function
        .blocks
        .iter()
        .any(|block| block.instrs.iter().any(touches_long_array))
    {
        return false;
    }

    let labels = function
        .blocks
        .iter()
        .enumerate()
        .map(|(index, block)| (sanitize_llvm_label(&block.label), index))
        .collect::<HashMap<_, _>>();
    let mut predecessors = vec![0_usize; function.blocks.len()];
    let mut next = vec![None; function.blocks.len()];
    for (index, block) in function.blocks.iter().enumerate() {
        for target in block.terminator.targets() {
            if let Some(target) = labels.get(&sanitize_llvm_label(target)) {
                predecessors[*target] += 1;
            }
        }
        if let [target] = block.terminator.targets()[..] {
            next[index] = labels.get(&sanitize_llvm_label(target)).copied();
        }
    }

    // Collect the array values, then every place that uses them.
    let mut values = HashMap::<String, Value>::new();
    let mut phis = HashSet::new();
    for (block_index, block) in function.blocks.iter().enumerate() {
        for instr in &block.instrs {
            let (result, ty) = match inner(instr) {
                LlvmInstr::Load { result, ty, .. } if long_array(ty).is_some() => (result, ty),
                LlvmInstr::Phi {
                    result,
                    ty,
                    incomings,
                } if long_array(ty).is_some()
                    && incomings.iter().all(|(value, label)| {
                        // The copy goes at the end of the incoming block, which must lead only here.
                        // A `phi` fed by another array `phi` of this block would need parallel copies.
                        labels
                            .get(&sanitize_llvm_label(label))
                            .is_some_and(|incoming| next[*incoming] == Some(block_index))
                            && !block.instrs.iter().any(|other| {
                                matches!(inner(other), LlvmInstr::Phi { result, .. } if result == value)
                            })
                    }) =>
                {
                    phis.insert(result.clone());
                    (result, ty)
                }
                _ => continue,
            };
            values.insert(
                result.clone(),
                Value {
                    ty: ty.clone(),
                    place: format!("{result}.memory"),
                    needs_value: false,
                    uses: Vec::new(),
                },
            );
        }
    }
    for (block_index, block) in function.blocks.iter().enumerate() {
        for (index, instr) in block.instrs.iter().enumerate() {
            match inner(instr) {
                LlvmInstr::Comment(_) => {}
                LlvmInstr::Store { ptr, value, .. } if ptr != value => {
                    if let Some(value) = values.get_mut(value) {
                        value.uses.push(Use::Store(block_index, index));
                    }
                }
                LlvmInstr::Phi {
                    result, incomings, ..
                } if phis.contains(result) => {
                    for (value, label) in incomings {
                        if let Some(value) = values.get_mut(value) {
                            value
                                .uses
                                .push(Use::Phi(labels[&sanitize_llvm_label(label)]));
                        }
                    }
                }
                other => {
                    let text = other.describe();
                    let operands = match text.split_once(" = ") {
                        Some((result, operands)) if result.starts_with('%') => operands,
                        _ => &text,
                    };
                    local_names(operands, |name| {
                        if let Some(value) = values.get_mut(name) {
                            value.needs_value = true;
                        }
                    });
                }
            }
        }
        local_names(&block.terminator.describe(), |name| {
            if let Some(value) = values.get_mut(name) {
                value.needs_value = true;
            }
        });
    }

    // Copy straight from the source when nothing can change it before the last use.
    let mut borrowed = HashSet::new();
    for (block_index, block) in function.blocks.iter().enumerate() {
        for (index, instr) in block.instrs.iter().enumerate() {
            let LlvmInstr::Load { result, ptr, .. } = inner(instr) else {
                continue;
            };
            let Some(value) = values.get_mut(result) else {
                continue;
            };
            if ptr.starts_with(CONSTANT_PREFIX)
                || uses_precede_writes(
                    function,
                    &value.uses,
                    result,
                    (block_index, index + 1),
                    &next,
                    &predecessors,
                )
            {
                value.place.clone_from(ptr);
                borrowed.insert(result.clone());
            }
        }
    }

    let mut changed = false;
    let mut slots = Vec::new();
    let mut at_block_end = HashMap::<usize, Vec<LlvmInstr>>::new();
    for block in &mut function.blocks {
        let mut instrs = Vec::with_capacity(block.instrs.len());
        let mut after_phis = Vec::new();
        for instr in std::mem::take(&mut block.instrs) {
            let id = instr.debug_expr_id();
            let is_phi = matches!(inner(&instr), LlvmInstr::Phi { .. });
            if !is_phi && !matches!(inner(&instr), LlvmInstr::Comment(_)) {
                instrs.append(&mut after_phis);
            }
            match inner(&instr) {
                LlvmInstr::Load { result, ptr, .. } if values.contains_key(result) => {
                    let value = &values[result];
                    changed |= !value.needs_value;
                    if !value.uses.is_empty() && !borrowed.contains(result) {
                        slots.push((value.place.clone(), value.ty.clone()));
                        if let Some(copy) = copy(&value.ty, &value.place, ptr) {
                            decls(MEMCPY);
                            instrs.push(with_location(copy, id));
                        }
                    }
                    if value.needs_value {
                        instrs.push(instr);
                    }
                }
                LlvmInstr::Phi {
                    result, incomings, ..
                } if phis.contains(result) => {
                    changed = true;
                    let value = &values[result];
                    slots.push((value.place.clone(), value.ty.clone()));
                    for (incoming, label) in incomings {
                        let write = write(incoming, &value.ty, &value.place, &values, decls);
                        at_block_end
                            .entry(labels[&sanitize_llvm_label(label)])
                            .or_default()
                            .push(with_location(write, id));
                    }
                    if value.needs_value {
                        after_phis.push(with_location(
                            LlvmInstr::Load {
                                result: result.clone(),
                                ty: value.ty.clone(),
                                ptr: value.place.clone(),
                            },
                            id,
                        ));
                    }
                }
                LlvmInstr::Store { ty, ptr, value } if long_array(ty).is_some() => {
                    let write = write(value, ty, ptr, &values, decls);
                    changed |= !matches!(write, LlvmInstr::Store { .. });
                    instrs.push(with_location(write, id));
                }
                _ => instrs.push(instr),
            }
        }
        instrs.append(&mut after_phis);
        block.instrs = instrs;
    }
    for (index, copies) in at_block_end {
        function.blocks[index].instrs.extend(copies);
    }
    function.blocks[0].instrs.splice(
        ..0,
        slots
            .into_iter()
            .map(|(result, ty)| LlvmInstr::EntryAlloca { result, ty }),
    );
    changed
}

/// Writes an array value to memory without loading it when its memory is known.
fn write(
    value: &str,
    ty: &str,
    destination: &str,
    values: &HashMap<String, Value>,
    decls: &mut impl FnMut(&'static str),
) -> LlvmInstr {
    let write = if value == "zeroinitializer" {
        decls(MEMSET);
        clear(ty, destination)
    } else {
        values.get(value).and_then(|value| {
            decls(MEMCPY);
            copy(ty, destination, &value.place)
        })
    };
    write.unwrap_or_else(|| LlvmInstr::Store {
        ty: ty.into(),
        ptr: destination.into(),
        value: value.into(),
    })
}

/// Follows the only path from a load and checks that all uses come before any other write.
fn uses_precede_writes(
    function: &LlvmFunction,
    uses: &[Use],
    result: &str,
    (mut block, mut index): (usize, usize),
    next: &[Option<usize>],
    predecessors: &[usize],
) -> bool {
    let mut remaining = uses.iter().collect::<Vec<_>>();
    for _ in 0..=function.blocks.len() {
        while let Some(instr) = function.blocks[block].instrs.get(index) {
            if remaining.is_empty() {
                return true;
            }
            remaining.retain(|used| **used != Use::Store(block, index));
            // Storing this value leaves its source unchanged: whole arrays never overlap partly.
            let stores_result =
                matches!(inner(instr), LlvmInstr::Store { value, .. } if value == result);
            if !stores_result && !keeps_memory(instr) {
                return remaining.is_empty();
            }
            index += 1;
        }
        remaining.retain(|used| **used != Use::Phi(block));
        if remaining.is_empty() {
            return true;
        }
        match next[block] {
            Some(target) if predecessors[target] == 1 => (block, index) = (target, 0),
            _ => return false,
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    const TY: &str = "[32 x double]";

    fn load(result: &str, ptr: &str) -> LlvmInstr {
        LlvmInstr::Load {
            result: result.into(),
            ty: TY.into(),
            ptr: ptr.into(),
        }
    }

    fn store(value: &str, ptr: &str) -> LlvmInstr {
        LlvmInstr::Store {
            ty: TY.into(),
            ptr: ptr.into(),
            value: value.into(),
        }
    }

    fn rewritten(blocks: Vec<(&str, Vec<LlvmInstr>, LlvmTerminator)>) -> String {
        let mut function = LlvmFunction {
            name: "probe".into(),
            params: Vec::new(),
            ret: "void".into(),
            attributes: Vec::new(),
            blocks: blocks
                .into_iter()
                .map(|(label, instrs, terminator)| LlvmBlock {
                    label: label.into(),
                    instrs,
                    terminator,
                })
                .collect(),
        };
        assert!(keep_in_memory(&mut function, &mut |_| {}));
        function.describe()
    }

    fn position(ir: &str, needle: &str) -> usize {
        ir.find(needle).unwrap_or_else(|| panic!("{needle}: {ir}"))
    }

    fn br(target: &str) -> LlvmTerminator {
        LlvmTerminator::Br {
            target: target.into(),
        }
    }

    #[test]
    fn a_copy_reads_its_source_directly_until_something_may_write() {
        let direct = rewritten(vec![
            ("entry", vec![load("%v", "%a")], br("next")),
            ("next", vec![store("%v", "%b")], LlvmTerminator::Ret(None)),
        ]);
        assert!(
            direct.contains("ptr align 8 %b, ptr align 8 %a, i64 256"),
            "{direct}"
        );
        assert!(!direct.contains(TY), "{direct}");

        // `%a` may change through the pointer passed to the call, so the value is saved first.
        let call = LlvmInstr::Raw("call void @change(ptr %a)".into());
        let saved = rewritten(vec![(
            "entry",
            vec![load("%v", "%a"), call, store("%v", "%b")],
            LlvmTerminator::Ret(None),
        )]);
        assert!(!saved.contains(&format!("load {TY}")), "{saved}");
        let save = position(&saved, "ptr align 8 %v.memory, ptr align 8 %a");
        let change = position(&saved, "@change");
        let write = position(&saved, "ptr align 8 %b, ptr align 8 %v.memory");
        assert!(save < change && change < write, "{saved}");
    }

    #[test]
    fn a_swap_saves_the_value_that_is_overwritten() {
        let ir = rewritten(vec![(
            "entry",
            vec![
                load("%x", "%a"),
                load("%y", "%b"),
                store("%y", "%a"),
                store("%x", "%b"),
            ],
            LlvmTerminator::Ret(None),
        )]);
        assert!(ir.contains("ptr align 8 %b, ptr align 8 %x.memory"), "{ir}");
        assert!(ir.contains("ptr align 8 %a, ptr align 8 %b"), "{ir}");
    }

    #[test]
    fn branches_write_their_array_before_they_join() {
        let ir = rewritten(vec![
            (
                "entry",
                Vec::new(),
                LlvmTerminator::BrCond {
                    cond: "%c".into(),
                    then_bb: "left".into(),
                    else_bb: "right".into(),
                },
            ),
            ("left", vec![load("%l", "%a")], br("join")),
            ("right", Vec::new(), br("join")),
            (
                "join",
                vec![
                    LlvmInstr::Phi {
                        result: "%v".into(),
                        ty: TY.into(),
                        incomings: vec![
                            ("%l".into(), "left".into()),
                            ("zeroinitializer".into(), "right".into()),
                        ],
                    },
                    store("%v", "%b"),
                ],
                LlvmTerminator::Ret(None),
            ),
        ]);
        assert!(!ir.contains("phi"), "{ir}");
        assert!(ir.contains("ptr align 8 %v.memory, ptr align 8 %a"), "{ir}");
        assert!(ir.contains("memset.p0.i64(ptr align 8 %v.memory"), "{ir}");
        assert!(ir.contains("ptr align 8 %b, ptr align 8 %v.memory"), "{ir}");
    }

    #[test]
    fn long_arrays_cross_functions_by_address_and_short_ones_by_value() {
        let long = "[32 x double]";
        let short = "[4 x double]";
        let mut function = LlvmFunction {
            name: "probe".into(),
            params: vec![format!("{long} %a"), format!("{short} %b")],
            ret: long.into(),
            attributes: Vec::new(),
            blocks: vec![LlvmBlock {
                label: "entry".into(),
                instrs: vec![LlvmInstr::Call {
                    result: Some("%r".into()),
                    ret_ty: long.into(),
                    callee: "@probe".into(),
                    args: vec![(long.into(), "%a".into()), (short.into(), "%b".into())],
                }],
                terminator: LlvmTerminator::Ret(Some(format!("{long} %r"))),
            }],
        };
        assert!(pass_by_address(&mut function));
        let ir = function.describe();
        assert!(ir.contains("define void @probe("), "{ir}");
        assert!(ir.contains("ptr %a.address"), "{ir}");
        assert!(ir.contains(&format!("{short} %b")), "{ir}");
        assert!(ir.contains("call void @probe(ptr "), "{ir}");
        assert!(position(&ir, "call void @probe(") < position(&ir, "ptr %.reml.array.return\n"));
        assert!(ir.contains("ret void"), "{ir}");
    }

    #[test]
    fn a_returned_array_keeps_its_value() {
        let ir = rewritten(vec![(
            "entry",
            vec![load("%unused", "%a"), load("%v", "%a"), store("%v", "%b")],
            LlvmTerminator::Ret(Some(format!("{TY} %v"))),
        )]);
        assert!(!ir.contains("%unused"), "{ir}");
        assert!(ir.contains(&format!("%v = load {TY}, ptr %a")), "{ir}");
        assert!(ir.contains("ptr align 8 %b, ptr align 8 %a"), "{ir}");
    }
}
