//! Evaluates inline assembly, lays out ABI outputs, emits the call, and writes results back.
use super::super::{
    direct_local_name, emit_unit_value, emit_value_expr, fixed_array, native_operand_alignment,
    native_operand_llvm_type, panic_flow, parse_asm_options, rebind_target_operand,
    writeback_store, EmittedValue, LlvmBuilder, LlvmInstr, MirAsmInput, MirAsmOutput, MirExpr,
    MirExprId, MirSourceSpan,
};
use std::collections::HashMap;

// Pass only borrowed metadata for this assembly instruction, without holding the builder, full MIR, or shared state.
pub(in crate::codegen) struct Source<'a> {
    pub(in crate::codegen) expr_id: MirExprId,
    pub(in crate::codegen) source_span: Option<&'a MirSourceSpan>,
    pub(in crate::codegen) template: &'a str,
    pub(in crate::codegen) outputs: &'a [MirAsmOutput],
    pub(in crate::codegen) inputs: &'a [MirAsmInput],
    pub(in crate::codegen) clobbers: &'a [String],
    pub(in crate::codegen) options: &'a [String],
}
// Where one output operand is stored and how it reaches the assembly.
struct Output {
    target: MirExprId,
    // The value of a plain variable target. Element targets have none.
    loaded: Option<(String, String)>,
    // Storage of the target: the element address, or the variable's slot.
    place: Option<String>,
    element: bool,
    ty: String,
    alignment: u64,
    constraint: String,
    // How to extend a `+` register operand narrower than a register.
    widened: Option<&'static str>,
    // `+` operands also feed their current value or storage back in as an input.
    read_write: bool,
    // Memory operands are written through a pointer instead of returned in a register.
    memory: bool,
}

impl Output {
    /// The type that the assembly sees, which differs from the target's for widened operands.
    fn register_type(&self) -> &str {
        if self.widened.is_some() {
            "i32"
        } else {
            &self.ty
        }
    }
}

struct Constraint {
    rendered: String,
    read_write: bool,
    memory: bool,
}

/// Translates a source output constraint into the form LLVM IR accepts.
fn lower_output_constraint(constraint: &str) -> Constraint {
    let constraint = constraint.trim();
    let read_write = constraint.starts_with('+');
    let body = constraint.trim_start_matches(['=', '+']);
    let core = body.trim_start_matches(['&', '%', '*', '?', '!']);
    let memory = matches!(core, "m" | "o" | "V" | "Q");
    let modifiers = body[..body.len() - core.len()].replace('*', "");
    let indirect = if memory { "*" } else { "" };
    Constraint {
        rendered: format!("={modifiers}{indirect}{core}"),
        read_write,
        memory,
    }
}

pub(in crate::codegen) fn emit(
    source: Source<'_>,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let Source {
        expr_id,
        source_span,
        template,
        outputs,
        inputs,
        clobbers,
        options,
    } = source;
    let mut instrs = Vec::new();
    let span = source_span
        .map(|span| format!("{}:{}", span.start, span.end))
        .unwrap_or_else(|| "unknown".to_string());
    instrs.push(LlvmInstr::Comment(format!(
        "reml.native asm expr#{expr_id} span={span}"
    )));
    let input_values = evaluate_inputs(inputs, expr_map, &mut instrs, ssa);
    let outputs = evaluate_outputs(outputs, expr_map, &mut instrs, ssa);

    // LLVM takes the arguments in constraint order: memory outputs, inputs, then the
    // inputs that carry `+` operands. Appending the latter keeps the template's numbering.
    let mut constraints = Vec::new();
    let mut args = Vec::new();
    for output in &outputs {
        constraints.push(output.constraint.clone());
        if output.memory {
            args.push(memory_argument(output, ssa));
        }
    }
    for (input, value) in inputs.iter().zip(input_values) {
        constraints.push(input.constraint.clone());
        args.push((value.ty, value.operand));
    }
    for (index, output) in outputs.iter().enumerate() {
        if !output.read_write {
            continue;
        }
        if output.memory {
            let core = output.constraint.rsplit('*').next().unwrap_or("m");
            constraints.push(format!("*{core}"));
            args.push(memory_argument(output, ssa));
        } else {
            constraints.push(index.to_string());
            let mut value = current_value(output, &mut instrs, ssa);
            if let Some(extension) = output.widened {
                value = widen(extension, &output.ty, value, &mut instrs, ssa);
            }
            args.push((output.register_type().into(), value));
        }
    }
    constraints.extend(clobbers.iter().map(|clobber| format!("~{{{clobber}}}")));

    let returned: Vec<&Output> = outputs.iter().filter(|output| !output.memory).collect();
    let ret_ty = match returned.as_slice() {
        [] => "void".to_string(),
        [output] => output.register_type().to_string(),
        many => {
            let types: Vec<&str> = many.iter().map(|output| output.register_type()).collect();
            format!("{{{}}}", types.join(", "))
        }
    };
    let call_result = (!returned.is_empty()).then(|| ssa.new_tmp("asm"));
    let (sideeffect, alignstack) = parse_asm_options(options);
    instrs.push(LlvmInstr::Asm {
        result: call_result.clone(),
        ret_ty: ret_ty.clone(),
        template: template.to_owned(),
        constraints: constraints.join(","),
        args,
        sideeffect,
        alignstack,
        line_marks: ssa.asm_line_marks(expr_id),
    });

    if let Some(aggregate) = call_result {
        for (index, output) in returned.iter().enumerate() {
            let value = if returned.len() == 1 {
                aggregate.clone()
            } else {
                let extracted = ssa.new_tmp("asm_out");
                instrs.push(LlvmInstr::ExtractValue {
                    result: extracted.clone(),
                    aggregate_ty: ret_ty.clone(),
                    aggregate: aggregate.clone(),
                    index,
                });
                extracted
            };
            let value = if output.widened.is_some() {
                let narrow = ssa.new_tmp("asm_narrow");
                instrs.push(LlvmInstr::Raw(format!(
                    "{narrow} = trunc i32 {value} to {}",
                    output.ty
                )));
                narrow
            } else {
                value
            };
            write_back(output, value, &mut instrs, expr_map, ssa);
        }
    }
    instrs.push(LlvmInstr::Comment(format!("asm expr#{expr_id} -> unit")));
    let mut result = emit_unit_value(ssa);
    result.instrs = instrs;
    result
}

fn evaluate_inputs(
    inputs: &[MirAsmInput],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> Vec<EmittedValue> {
    let mut input_values = Vec::new();
    for input in inputs {
        let memory = input.constraint.starts_with('*');
        // An element is passed where it is, so that the assembly can read its neighbors.
        let element = memory
            .then(|| fixed_array::assignment_place(input.expr, expr_map))
            .flatten();
        if let Some(element) = element {
            let (address, ty) = fixed_array::element_pointer(element, expr_map, ssa);
            instrs.extend(address.instrs);
            input_values.push(EmittedValue {
                ty: format!("{} elementtype({ty})", address.ty),
                operand: address.operand,
                instrs: Vec::new(),
            });
            continue;
        }
        let mut value = emit_value_expr(input.expr, expr_map, ssa);
        instrs.extend(std::mem::take(&mut value.instrs));
        if let Some(operand_type) = input.operand_type.as_ref() {
            if let Some(abi_type) = native_operand_llvm_type(operand_type) {
                value.ty = abi_type;
            }
            if is_pointer(operand_type) {
                value.operand = machine_address(value.operand, instrs, ssa);
            }
            if let Some(extension) = narrow_extension(operand_type).filter(|_| !memory) {
                value.operand = widen(extension, &value.ty, value.operand, instrs, ssa);
                value.ty = "i32".into();
            }
        }
        if memory {
            value = store_operand(value, instrs, ssa);
        }
        input_values.push(value);
    }
    input_values
}

/// Puts a value in memory for an operand that the assembly reads through an address.
fn store_operand(
    value: EmittedValue,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let slot = ssa.new_tmp("asm_operand");
    instrs.extend([
        LlvmInstr::EntryAlloca {
            result: slot.clone(),
            ty: value.ty.clone(),
        },
        LlvmInstr::Store {
            ty: value.ty.clone(),
            ptr: slot.clone(),
            value: value.operand,
        },
    ]);
    EmittedValue {
        ty: format!("{} elementtype({})", ssa.pointer_type(), value.ty),
        operand: slot,
        instrs: Vec::new(),
    }
}

fn is_pointer(operand_type: &reml_mir::NativeOperandType) -> bool {
    matches!(operand_type, reml_mir::NativeOperandType::Pointer { .. })
}

/// The instruction that extends an integer narrower than a register, if the type is one.
///
/// LLVM leaves the upper bits of such an operand undefined.
fn narrow_extension(operand_type: &reml_mir::NativeOperandType) -> Option<&'static str> {
    use reml_mir::{NativeIntegerSignedness, NativeOperandType};
    match operand_type {
        NativeOperandType::Integer {
            bits: 8 | 16,
            signedness,
        } => Some(match signedness {
            NativeIntegerSignedness::Signed => "sext",
            NativeIntegerSignedness::Unsigned => "zext",
        }),
        _ => None,
    }
}

fn widen(
    extension: &str,
    ty: &str,
    value: String,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> String {
    // A literal has its full value at any width, and an immediate constraint needs it as is.
    if !value.starts_with('%') {
        return value;
    }
    let wide = ssa.new_tmp("asm_wide");
    instrs.push(LlvmInstr::Raw(format!(
        "{wide} = {extension} {ty} {value} to i32"
    )));
    wide
}

/// Raw pointers may be registry handles, which assembly cannot dereference.
fn machine_address(value: String, instrs: &mut Vec<LlvmInstr>, ssa: &mut LlvmBuilder) -> String {
    let ptr_ty = ssa.pointer_type();
    let callee = "@reml_raw_memory_asm_address_v1";
    ssa.register_decl(format!("declare {ptr_ty} {callee}({ptr_ty})"));
    let generation = panic_flow::generation(ssa, instrs);
    let address = ssa.new_tmp("asm_address");
    instrs.push(LlvmInstr::Call {
        result: Some(address.clone()),
        ret_ty: ptr_ty.clone(),
        callee: callee.into(),
        args: vec![(ptr_ty, value)],
    });
    let changed = panic_flow::changed(generation, ssa, instrs);
    let failed = ssa.new_tmp("asm_address_failed");
    let done = ssa.new_tmp("asm_address_done");
    instrs.extend([
        LlvmInstr::Raw(format!("br i1 {changed}, label {failed}, label {done}")),
        LlvmInstr::Raw(format!("{}:", failed.trim_start_matches('%'))),
        panic_flow::finish(ssa),
        LlvmInstr::Raw("unreachable".into()),
        LlvmInstr::Raw(format!("{}:", done.trim_start_matches('%'))),
    ]);
    address
}

fn evaluate_outputs(
    outputs: &[MirAsmOutput],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> Vec<Output> {
    let mut lowered = Vec::new();
    for output in outputs {
        // An element is addressed once, so that its index is not evaluated again
        // for reading and writing back.
        let element = fixed_array::assignment_place(output.target, expr_map);
        let is_element = element.is_some();
        let (loaded, place) = if let Some(element) = element {
            let (address, _) = fixed_array::element_pointer(element, expr_map, ssa);
            instrs.extend(address.instrs);
            (None, Some(address.operand))
        } else {
            let value = emit_value_expr(output.target, expr_map, ssa);
            instrs.extend(value.instrs);
            let slot = direct_local_name(output.target, expr_map)
                .and_then(|name| ssa.resolve_local(&name))
                .map(|binding| binding.ptr);
            (Some((value.operand, value.ty)), slot)
        };
        let ty = output
            .operand_type
            .as_ref()
            .and_then(native_operand_llvm_type)
            .unwrap_or_else(|| ssa.pointer_type());
        let alignment = output
            .operand_type
            .as_ref()
            .and_then(|operand| native_operand_alignment(operand, ssa.type_mapping.data_layout()))
            .unwrap_or_else(|| {
                ssa.record_recovery_error(
                    "native.asm.alignment_unresolved",
                    "target ABI alignment",
                    "unresolved",
                    "inline asm output alignment could not be resolved",
                );
                1
            });
        let constraint = lower_output_constraint(&output.constraint);
        let mut lowered_output = Output {
            target: output.target,
            loaded,
            place,
            element: is_element,
            ty,
            alignment,
            constraint: constraint.rendered,
            read_write: constraint.read_write,
            memory: constraint.memory,
            widened: output
                .operand_type
                .as_ref()
                .filter(|_| constraint.read_write && !constraint.memory)
                .and_then(narrow_extension),
        };
        // A `+` register operand that holds a pointer is read as an address too.
        if lowered_output.read_write
            && !lowered_output.memory
            && output.operand_type.as_ref().is_some_and(is_pointer)
        {
            let value = current_value(&lowered_output, instrs, ssa);
            lowered_output.loaded = Some((
                machine_address(value, instrs, ssa),
                lowered_output.ty.clone(),
            ));
        }
        lowered.push(lowered_output);
    }
    lowered
}

/// Reads what a `+` operand holds before the assembly runs.
fn current_value(output: &Output, instrs: &mut Vec<LlvmInstr>, ssa: &mut LlvmBuilder) -> String {
    match (&output.loaded, &output.place) {
        (Some((value, _)), _) => value.clone(),
        (None, Some(place)) => {
            let value = ssa.new_tmp("asm_current");
            instrs.push(LlvmInstr::Load {
                result: value.clone(),
                ty: output.ty.clone(),
                ptr: place.clone(),
            });
            value
        }
        (None, None) => missing_storage(ssa),
    }
}

fn memory_argument(output: &Output, ssa: &mut LlvmBuilder) -> (String, String) {
    let place = output.place.clone().unwrap_or_else(|| missing_storage(ssa));
    (
        format!("{} elementtype({})", ssa.pointer_type(), output.ty),
        place,
    )
}

fn missing_storage(ssa: &mut LlvmBuilder) -> String {
    ssa.record_recovery_error(
        "native.asm.output_invalid",
        "addressable output",
        "unresolved",
        "inline asm operand needs a local variable or array element",
    );
    "null".into()
}

fn write_back(
    output: &Output,
    value: String,
    instrs: &mut Vec<LlvmInstr>,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) {
    match &output.place {
        Some(place) if output.element => instrs.push(writeback_store(
            output.ty.clone(),
            place.clone(),
            value,
            Some(output.alignment),
        )),
        _ => instrs.extend(rebind_target_operand(
            output.target,
            output.loaded.clone(),
            value,
            output.ty.clone(),
            Some(output.alignment),
            expr_map,
            ssa,
        )),
    }
}
