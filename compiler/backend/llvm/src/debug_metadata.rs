//! Crate-private implementation of debug metadata generation for backend snapshots.

use reml_mir::MirDebugInfo as SharedDebugInfo;
use std::collections::HashMap;
use std::path::Path;

use crate::codegen::{
    MirExpr, MirExprKind, MirFunction, MirHandlerEntry, MirPattern, MirPatternKind, MirStmt,
    MirStmtKind,
};
use crate::integration::BackendDiffSnapshot;
use crate::type_mapping::RemlType;

pub(crate) fn mir_expr_location<'a>(
    map: &'a SharedDebugInfo,
    function: &str,
    expr: usize,
) -> Option<&'a reml_mir::MirDebugLocation> {
    map.locations.iter().find(|location| {
        location.kind == "expr"
            && location.mir_id == Some(expr)
            && location.scope.function == function
    })
}

pub(crate) fn mir_expr_source_location<'a>(
    map: &'a SharedDebugInfo,
    function: &str,
    expr: usize,
) -> Option<(&'a str, u32, u32)> {
    let location = mir_expr_location(map, function, expr)?;
    let range = &location.source;
    let file = map.sources.iter().find(|file| file.id == range.file_id)?;
    Some((
        file.workspace_relative_path
            .as_deref()
            .unwrap_or(&file.path),
        range.start_line,
        range.start_column,
    ))
}

#[derive(Clone, Debug)]
pub(super) struct MirLocalBindingDebugInfo {
    pub(super) name: String,
    pub(super) value_expr_id: usize,
    pub(super) ty: String,
}

pub(super) struct DebugMetadataContext {
    pub(super) next_id: usize,
    pub(super) metadata: Vec<String>,
    type_ids: HashMap<String, usize>,
}

impl DebugMetadataContext {
    pub(super) fn new(metadata: Vec<String>, next_id: usize) -> Self {
        Self {
            next_id,
            metadata,
            type_ids: HashMap::from([("reml.value".to_string(), 2usize)]),
        }
    }

    pub(super) fn allocate_id(&mut self) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub(super) fn ensure_type_id(&mut self, label: &str) -> usize {
        let normalized = normalize_debug_type_label(label);
        if let Some(id) = self.type_ids.get(&normalized).copied() {
            return id;
        }
        let id = self.allocate_id();
        self.metadata
            .push(render_debug_type_metadata(id, &normalized));
        self.type_ids.insert(normalized, id);
        id
    }
}

pub(super) struct FunctionDebugContext<'a> {
    pub(super) function: &'a MirFunction,
    pub(super) llvm_ir: &'a str,
    pub(super) instruction_expr_ids: &'a [Option<usize>],
    pub(super) subprogram_id: usize,
    pub(super) fallback_location_id: usize,
    pub(super) expr_location_ids: &'a HashMap<usize, usize>,
    pub(super) expr_source_locations: Option<&'a HashMap<usize, (u64, u64)>>,
    pub(super) line: u64,
}

pub(super) struct FunctionDebugAttachmentContext<'a> {
    pub(super) subprogram_id: usize,
    pub(super) fallback_location_id: usize,
    pub(super) expr_location_ids: &'a HashMap<usize, usize>,
    pub(super) instruction_expr_ids: &'a [Option<usize>],
    pub(super) param_debug_values: &'a [DebugParamValue],
    pub(super) local_debug_declares: &'a [DebugLocalDeclare],
    pub(super) local_debug_values: &'a [DebugLocalValue],
}

#[derive(Clone, Debug)]
pub(super) struct DebugParamValue {
    pub(super) llvm_ty: String,
    pub(super) llvm_operand: String,
    pub(super) variable_id: usize,
    pub(super) location_id: usize,
}

#[derive(Clone, Debug)]
pub(super) struct DebugLocalDeclare {
    pub(super) alloca_operand: String,
    pub(super) variable_id: usize,
    pub(super) location_id: usize,
}

#[derive(Clone, Debug)]
pub(super) struct DebugLocalValue {
    pub(super) llvm_ty: String,
    pub(super) llvm_operand: String,
    pub(super) variable_id: usize,
    pub(super) location_id: usize,
}

pub(super) fn build_function_param_debug_values(
    function_context: &FunctionDebugContext<'_>,
    debug_context: &mut DebugMetadataContext,
) -> Vec<DebugParamValue> {
    let function = function_context.function;
    if function.param_names.is_empty() {
        return Vec::new();
    }
    let llvm_params = parse_llvm_function_params(function_context.llvm_ir);
    function
        .param_names
        .iter()
        .enumerate()
        .filter_map(|(index, name)| {
            let name = name.as_ref()?;
            let (llvm_ty, llvm_operand) = llvm_params.get(index)?.clone();
            let variable_id = debug_context.allocate_id();
            let type_label = function
                .params
                .get(index)
                .map(reml_type_debug_label)
                .unwrap_or_else(|| "reml.value".to_string());
            let type_id = debug_context.ensure_type_id(&type_label);
            debug_context.metadata.push(format!(
                "!{variable_id} = !DILocalVariable(name: \"{}\", arg: {}, scope: !{}, file: !1, line: {}, type: !{type_id})",
                escape_llvm_metadata_string(name),
                index + 1,
                function_context.subprogram_id,
                function_context.line,
            ));
            Some(DebugParamValue {
                llvm_ty,
                llvm_operand,
                variable_id,
                location_id: function_context.fallback_location_id,
            })
        })
        .collect()
}

pub(super) fn collect_function_local_binding_debug_info(
    function: &MirFunction,
) -> Vec<MirLocalBindingDebugInfo> {
    let expr_map = function
        .exprs
        .iter()
        .map(|expr| (expr.id, expr))
        .collect::<HashMap<_, _>>();
    let mut bindings = Vec::new();
    if let Some(body) = function.body {
        collect_local_bindings_from_expr(body, &expr_map, &mut bindings);
    }
    bindings
}

fn collect_local_bindings_from_expr(
    expr_id: usize,
    expr_map: &HashMap<usize, &MirExpr>,
    bindings: &mut Vec<MirLocalBindingDebugInfo>,
) {
    let Some(expr) = expr_map.get(&expr_id) else {
        return;
    };
    match &expr.kind {
        MirExprKind::Tuple { elements } | MirExprKind::Array { elements } => {
            for element in elements {
                collect_local_bindings_from_expr(*element, expr_map, bindings);
            }
        }
        MirExprKind::Record { fields, .. } => {
            for field in fields {
                collect_local_bindings_from_expr(field.value, expr_map, bindings);
            }
        }
        MirExprKind::Block {
            statements, tail, ..
        } => {
            for stmt in statements {
                collect_local_bindings_from_stmt(stmt, expr_map, bindings);
            }
            if let Some(tail) = tail {
                collect_local_bindings_from_expr(*tail, expr_map, bindings);
            }
        }
        MirExprKind::Call { callee, args } => {
            collect_local_bindings_from_expr(*callee, expr_map, bindings);
            for arg in args {
                collect_local_bindings_from_expr(*arg, expr_map, bindings);
            }
        }
        MirExprKind::Binary { left, right, .. } => {
            collect_local_bindings_from_expr(*left, expr_map, bindings);
            collect_local_bindings_from_expr(*right, expr_map, bindings);
        }
        MirExprKind::IfElse {
            condition,
            then_branch,
            else_branch,
        } => {
            for id in [condition, then_branch, else_branch] {
                collect_local_bindings_from_expr(*id, expr_map, bindings);
            }
        }
        MirExprKind::While { condition, body } => {
            collect_local_bindings_from_expr(*condition, expr_map, bindings);
            collect_local_bindings_from_expr(*body, expr_map, bindings);
        }
        MirExprKind::Loop { body }
        | MirExprKind::WhileMatch { matched: body }
        | MirExprKind::IterOpen { source: body }
        | MirExprKind::IterNext { cursor: body }
        | MirExprKind::BreakValue { value: body } => {
            collect_local_bindings_from_expr(*body, expr_map, bindings);
        }
        MirExprKind::Return { value } => {
            if let Some(value) = value {
                collect_local_bindings_from_expr(*value, expr_map, bindings);
            }
        }
        MirExprKind::Propagate { expr }
        | MirExprKind::Panic {
            argument: Some(expr),
        }
        | MirExprKind::AsCast { expr, .. }
        | MirExprKind::Rec { target: expr, .. }
        | MirExprKind::PerformCall { argument: expr, .. }
        | MirExprKind::Resume { value: expr }
        | MirExprKind::EffectBlock { body: expr }
        | MirExprKind::Unsafe { body: expr }
        | MirExprKind::FieldAccess { target: expr, .. }
        | MirExprKind::ArrayLength { target: expr }
        | MirExprKind::ArrayRepeat { value: expr, .. }
        | MirExprKind::TupleAccess { target: expr, .. } => {
            collect_local_bindings_from_expr(*expr, expr_map, bindings);
        }
        MirExprKind::Index { target, index } => {
            collect_local_bindings_from_expr(*target, expr_map, bindings);
            collect_local_bindings_from_expr(*index, expr_map, bindings);
        }
        MirExprKind::Match { target, arms, .. } => {
            collect_local_bindings_from_expr(*target, expr_map, bindings);
            for arm in arms {
                if let Some(guard) = arm.guard {
                    collect_local_bindings_from_expr(guard, expr_map, bindings);
                }
                collect_local_bindings_from_expr(arm.body, expr_map, bindings);
            }
        }
        MirExprKind::Handle { target, handler } => {
            collect_local_bindings_from_expr(*target, expr_map, bindings);
            for entry in &handler.entries {
                let body = match entry {
                    MirHandlerEntry::Operation { body, .. }
                    | MirHandlerEntry::Return { body, .. } => body,
                };
                collect_local_bindings_from_expr(*body, expr_map, bindings);
            }
        }
        MirExprKind::FormatCall { args, .. } => {
            for arg in args {
                collect_local_bindings_from_expr(*arg, expr_map, bindings);
            }
        }
        MirExprKind::Asm {
            outputs, inputs, ..
        } => {
            for output in outputs {
                collect_local_bindings_from_expr(output.target, expr_map, bindings);
            }
            for input in inputs {
                collect_local_bindings_from_expr(input.expr, expr_map, bindings);
            }
        }
        MirExprKind::LlvmIr { inputs, .. } => {
            for input in inputs {
                collect_local_bindings_from_expr(*input, expr_map, bindings);
            }
        }
        MirExprKind::Panic { argument: None }
        | MirExprKind::LoopControl { .. }
        | MirExprKind::Lambda { .. }
        | MirExprKind::Identifier { .. }
        | MirExprKind::ExternCallee { .. }
        | MirExprKind::FunctionAddress { .. }
        | MirExprKind::Literal { .. }
        | MirExprKind::Unknown => {}
    }
}

fn collect_local_bindings_from_stmt(
    stmt: &MirStmt,
    expr_map: &HashMap<usize, &MirExpr>,
    bindings: &mut Vec<MirLocalBindingDebugInfo>,
) {
    match &stmt.kind {
        MirStmtKind::Let { pattern, value, .. } => {
            let ty = expr_map
                .get(value)
                .map(|expr| expr.ty.clone())
                .unwrap_or_else(|| "reml.value".to_string());
            collect_simple_pattern_bindings(pattern, *value, &ty, bindings);
            collect_local_bindings_from_expr(*value, expr_map, bindings);
        }
        MirStmtKind::Expr { expr } | MirStmtKind::Defer { expr } => {
            collect_local_bindings_from_expr(*expr, expr_map, bindings)
        }
        MirStmtKind::Assign { target, value } => {
            collect_local_bindings_from_expr(*target, expr_map, bindings);
            collect_local_bindings_from_expr(*value, expr_map, bindings);
        }
    }
}

fn collect_simple_pattern_bindings(
    pattern: &MirPattern,
    value_expr_id: usize,
    ty: &str,
    bindings: &mut Vec<MirLocalBindingDebugInfo>,
) {
    match &pattern.kind {
        MirPatternKind::Var { name } | MirPatternKind::Binding { name, .. } => {
            bindings.push(MirLocalBindingDebugInfo {
                name: name.clone(),
                value_expr_id,
                ty: ty.to_string(),
            });
            if let MirPatternKind::Binding { pattern, .. } = &pattern.kind {
                collect_simple_pattern_bindings(pattern, value_expr_id, ty, bindings);
            }
        }
        MirPatternKind::Tuple { elements } => {
            for value in elements {
                collect_simple_pattern_bindings(value, value_expr_id, ty, bindings);
            }
        }
        MirPatternKind::Record { fields, .. } => {
            for field in fields {
                if let Some(value) = &field.value {
                    collect_simple_pattern_bindings(value, value_expr_id, ty, bindings);
                } else {
                    bindings.push(MirLocalBindingDebugInfo {
                        name: field.key.clone(),
                        value_expr_id,
                        ty: ty.to_string(),
                    });
                }
            }
        }
        MirPatternKind::Constructor { args, .. } | MirPatternKind::Or { variants: args } => {
            for value in args {
                collect_simple_pattern_bindings(value, value_expr_id, ty, bindings);
            }
        }
        MirPatternKind::Slice(slice) => {
            for value in &slice.head {
                collect_simple_pattern_bindings(value, value_expr_id, ty, bindings);
            }
            if let Some(name) = slice.rest.as_ref().and_then(|rest| rest.binding.as_ref()) {
                bindings.push(MirLocalBindingDebugInfo {
                    name: name.clone(),
                    value_expr_id,
                    ty: ty.to_string(),
                });
            }
            for value in &slice.tail {
                collect_simple_pattern_bindings(value, value_expr_id, ty, bindings);
            }
        }
        MirPatternKind::Active(call) => {
            if let Some(name) = &call.input_binding {
                bindings.push(MirLocalBindingDebugInfo {
                    name: name.clone(),
                    value_expr_id,
                    ty: ty.to_string(),
                });
            }
            if let Some(value) = &call.argument {
                collect_simple_pattern_bindings(value, value_expr_id, ty, bindings);
            }
        }
        MirPatternKind::Unknown { .. }
        | MirPatternKind::Wildcard
        | MirPatternKind::Literal { .. }
        | MirPatternKind::Range { .. }
        | MirPatternKind::Regex { .. } => {}
    }
}

pub(super) fn build_function_local_debug_declares(
    function_context: &FunctionDebugContext<'_>,
    debug_context: &mut DebugMetadataContext,
) -> Vec<DebugLocalDeclare> {
    let local_bindings = collect_function_local_binding_debug_info(function_context.function);
    if local_bindings.is_empty() {
        return Vec::new();
    }
    let allocas = parse_llvm_alloca_operands(function_context.llvm_ir);
    local_bindings
        .into_iter()
        .filter_map(|binding| {
            let alloca_operand = find_alloca_for_local_binding(&allocas, &binding.name)?;
            let variable_id = debug_context.allocate_id();
            let location_id = function_context
                .expr_location_ids
                .get(&binding.value_expr_id)
                .copied()
                .unwrap_or(function_context.fallback_location_id);
            let variable_line = function_context
                .expr_source_locations
                .and_then(|locations| locations.get(&binding.value_expr_id))
                .map(|(line, _)| *line)
                .unwrap_or(function_context.line);
            let type_id = debug_context.ensure_type_id(&binding.ty);
            debug_context.metadata.push(format!(
                "!{variable_id} = !DILocalVariable(name: \"{}\", scope: !{}, file: !1, line: {variable_line}, type: !{type_id})",
                escape_llvm_metadata_string(&binding.name),
                function_context.subprogram_id,
            ));
            Some(DebugLocalDeclare {
                alloca_operand,
                variable_id,
                location_id,
            })
        })
        .collect()
}

pub(super) fn build_function_local_debug_values(
    function_context: &FunctionDebugContext<'_>,
    debug_context: &mut DebugMetadataContext,
) -> Vec<DebugLocalValue> {
    let local_bindings = collect_function_local_binding_debug_info(function_context.function);
    if local_bindings.is_empty() {
        return Vec::new();
    }
    let allocas = parse_llvm_alloca_operands(function_context.llvm_ir);
    let value_results = parse_llvm_value_results_by_expr_id(
        function_context.llvm_ir,
        function_context.instruction_expr_ids,
    );
    local_bindings
        .into_iter()
        .filter(|binding| find_alloca_for_local_binding(&allocas, &binding.name).is_none())
        .filter_map(|binding| {
            let (llvm_ty, llvm_operand) = value_results.get(&binding.value_expr_id)?.clone();
            let variable_id = debug_context.allocate_id();
            let location_id = function_context
                .expr_location_ids
                .get(&binding.value_expr_id)
                .copied()
                .unwrap_or(function_context.fallback_location_id);
            let variable_line = function_context
                .expr_source_locations
                .and_then(|locations| locations.get(&binding.value_expr_id))
                .map(|(line, _)| *line)
                .unwrap_or(function_context.line);
            let type_id = debug_context.ensure_type_id(&binding.ty);
            debug_context.metadata.push(format!(
                "!{variable_id} = !DILocalVariable(name: \"{}\", scope: !{}, file: !1, line: {variable_line}, type: !{type_id})",
                escape_llvm_metadata_string(&binding.name),
                function_context.subprogram_id,
            ));
            Some(DebugLocalValue {
                llvm_ty,
                llvm_operand,
                variable_id,
                location_id,
            })
        })
        .collect()
}

fn normalize_debug_type_label(label: &str) -> String {
    let trimmed = label.trim();
    if trimmed.is_empty() || trimmed == "unknown" {
        "reml.value".to_string()
    } else {
        trimmed.to_string()
    }
}

pub(super) fn render_debug_type_metadata(id: usize, label: &str) -> String {
    let (name, size, encoding) = match label {
        "bool" | "Bool" => ("bool".to_string(), 1, "DW_ATE_boolean"),
        "i8" | "Int8" => ("i8".to_string(), 8, "DW_ATE_signed"),
        "i16" | "Int16" => ("i16".to_string(), 16, "DW_ATE_signed"),
        "i32" | "Int32" => ("i32".to_string(), 32, "DW_ATE_signed"),
        "i64" | "Int" | "Int64" => ("i64".to_string(), 64, "DW_ATE_signed"),
        "u8" | "UInt8" => ("u8".to_string(), 8, "DW_ATE_unsigned"),
        "u16" | "UInt16" => ("u16".to_string(), 16, "DW_ATE_unsigned"),
        "u32" | "UInt32" => ("u32".to_string(), 32, "DW_ATE_unsigned"),
        "u64" | "UInt" | "UInt64" => ("u64".to_string(), 64, "DW_ATE_unsigned"),
        "f32" | "Float32" => ("f32".to_string(), 32, "DW_ATE_float"),
        "f64" | "Float" | "Float64" => ("f64".to_string(), 64, "DW_ATE_float"),
        "ptr" | "pointer" => ("ptr".to_string(), 64, "DW_ATE_unsigned"),
        "str" | "Str" | "String" => ("str".to_string(), 128, "DW_ATE_unsigned"),
        "unit" | "Unit" => ("unit".to_string(), 0, "DW_ATE_unsigned"),
        "reml.value" => ("reml.value".to_string(), 64, "DW_ATE_unsigned"),
        other => (format!("reml.{other}"), 64, "DW_ATE_unsigned"),
    };
    format!(
        "!{id} = !DIBasicType(name: \"{}\", size: {size}, encoding: {encoding})",
        escape_llvm_metadata_string(&name)
    )
}

pub(super) fn attach_function_debug_metadata(
    llvm_ir: &str,
    context: &FunctionDebugAttachmentContext<'_>,
) -> String {
    let Some(attached) = attach_function_debug_attachment(llvm_ir, context.subprogram_id) else {
        return llvm_ir.to_string();
    };
    let mut instruction_index = 0usize;
    let with_locations = attached
        .lines()
        .map(|line| {
            if is_llvm_instruction_line(line) {
                let location_id = context
                    .instruction_expr_ids
                    .get(instruction_index)
                    .and_then(|expr_id| {
                        expr_id.and_then(|id| context.expr_location_ids.get(&id).copied())
                    })
                    .unwrap_or(context.fallback_location_id);
                instruction_index += 1;
                attach_instruction_debug_location(line, location_id)
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let with_params =
        insert_function_param_debug_values(&with_locations, context.param_debug_values);
    let with_declares =
        insert_function_local_debug_declares(&with_params, context.local_debug_declares);
    insert_function_local_debug_values(&with_declares, context.local_debug_values)
}

pub(super) fn parse_llvm_alloca_operands(llvm_ir: &str) -> Vec<String> {
    llvm_ir
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            let (result, rest) = trimmed.split_once(" = alloca ")?;
            (result.starts_with('%') && !rest.trim().is_empty()).then(|| result.to_string())
        })
        .collect()
}

pub(super) fn parse_llvm_value_results_by_expr_id(
    llvm_ir: &str,
    instruction_expr_ids: &[Option<usize>],
) -> HashMap<usize, (String, String)> {
    let mut results = HashMap::new();
    let mut instruction_index = 0usize;
    for line in llvm_ir.lines() {
        if !is_llvm_instruction_line(line) {
            continue;
        }
        let expr_id = instruction_expr_ids
            .get(instruction_index)
            .and_then(|id| *id);
        instruction_index += 1;
        let (Some(expr_id), Some(result)) = (expr_id, parse_llvm_value_result(line)) else {
            continue;
        };
        results.entry(expr_id).or_insert(result);
    }
    results
}

pub(super) fn parse_llvm_value_result(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim();
    let (result, rest) = trimmed.split_once(" = ")?;
    if !result.starts_with('%') {
        return None;
    }
    Some((parse_llvm_result_type(rest)?, result.to_string()))
}

fn parse_llvm_result_type(rest: &str) -> Option<String> {
    let rest = rest.trim();
    if rest.starts_with("alloca ") {
        return None;
    }
    if rest.starts_with("icmp ") {
        return Some("i1".to_string());
    }
    if rest.starts_with("getelementptr ") {
        return Some("ptr".to_string());
    }
    if let Some(value) = rest.strip_prefix("call ") {
        return leading_llvm_type(value);
    }
    if let Some(value) = rest.strip_prefix("load ") {
        let value = value.strip_prefix("atomic ").unwrap_or(value);
        return leading_llvm_type(value.strip_prefix("volatile ").unwrap_or(value));
    }
    for opcode in ["trunc ", "zext ", "sext "] {
        if let Some(value) = rest.strip_prefix(opcode) {
            return value
                .rsplit_once(" to ")
                .map(|(_, ty)| ty.trim().to_string());
        }
    }
    let mut parts = rest.split_whitespace();
    match parts.next()? {
        "add" | "sub" | "mul" | "sdiv" | "udiv" | "srem" | "urem" | "and" | "or" | "xor"
        | "shl" | "lshr" | "ashr" | "fadd" | "fsub" | "fmul" | "fdiv" => {
            parts.next().map(str::to_string)
        }
        _ => None,
    }
}

/// Reads the type at the start of `text`, keeping aggregates such as `{ptr, i64}` whole.
fn leading_llvm_type(text: &str) -> Option<String> {
    let mut depth = 0usize;
    let end = text
        .char_indices()
        .find(|(_, ch)| {
            match ch {
                '{' | '<' | '[' | '(' => depth += 1,
                '}' | '>' | ']' | ')' => depth = depth.saturating_sub(1),
                _ => {}
            }
            depth == 0 && (*ch == ',' || ch.is_whitespace())
        })
        .map_or(text.len(), |(index, _)| index);
    (end > 0).then(|| text[..end].to_string())
}

pub(super) fn find_alloca_for_local_binding(allocas: &[String], name: &str) -> Option<String> {
    let prefix = format!("%{}_addr", sanitize_llvm_ident_for_debug_lookup(name));
    allocas
        .iter()
        .find(|operand| operand.starts_with(&prefix))
        .cloned()
}

fn sanitize_llvm_ident_for_debug_lookup(source: &str) -> String {
    let mut buf = String::new();
    for ch in source.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            buf.push(ch);
        } else {
            let code = ch as u32;
            if code <= 0xFFFF {
                buf.push_str(&format!("_u{code:04X}"));
            } else {
                buf.push_str(&format!("_u{code:06X}"));
            }
        }
    }
    if buf.is_empty() {
        return "_u0000".to_string();
    }
    if buf.chars().next().is_some_and(|ch| ch.is_ascii_digit()) {
        buf.insert(0, '_');
    }
    buf
}

pub(super) fn collect_debug_function_lines(debug: &SharedDebugInfo) -> HashMap<String, (u64, u64)> {
    debug
        .functions
        .iter()
        .map(|function| {
            (
                function.name.clone(),
                (
                    u64::from(function.source.start_line),
                    u64::from(function.source.start_column),
                ),
            )
        })
        .collect()
}

pub(super) fn collect_debug_expr_locations(
    debug: &SharedDebugInfo,
) -> HashMap<String, HashMap<usize, (u64, u64)>> {
    let mut map = HashMap::new();
    for location in &debug.locations {
        if location.kind != "expr" {
            continue;
        }
        let Some(expr_id) = location.mir_id else {
            continue;
        };
        map.entry(location.scope.function.clone())
            .or_insert_with(HashMap::new)
            .insert(
                expr_id,
                (
                    u64::from(location.source.start_line),
                    u64::from(location.source.start_column),
                ),
            );
    }
    map
}

pub(super) fn attach_function_debug_attachment(
    llvm_ir: &str,
    subprogram_id: usize,
) -> Option<String> {
    let (first_line, rest) = llvm_ir.split_once('\n').unwrap_or((llvm_ir, ""));
    let header = first_line.strip_suffix(" {")?;
    let attached_header = format!("{header} !dbg !{subprogram_id} {{");
    Some(if rest.is_empty() {
        attached_header
    } else {
        format!("{attached_header}\n{rest}")
    })
}

fn is_llvm_instruction_line(line: &str) -> bool {
    line.starts_with("  ")
}

pub(super) fn attach_instruction_debug_location(line: &str, location_id: usize) -> String {
    let trimmed = line.trim_start();
    if !line.starts_with("  ")
        || trimmed.is_empty()
        || trimmed.starts_with(';')
        || trimmed.ends_with(':')
        || line.contains("!dbg")
    {
        return line.to_string();
    }
    format!("{line}, !dbg !{location_id}")
}

pub(super) fn insert_function_param_debug_values(
    llvm_ir: &str,
    values: &[DebugParamValue],
) -> String {
    if values.is_empty() {
        return llvm_ir.to_string();
    }
    let mut inserted = false;
    let mut lines = Vec::new();
    for line in llvm_ir.lines() {
        lines.push(line.to_string());
        if !inserted && line.trim_end().ends_with(':') {
            for value in values {
                lines.push(format!("  call void @llvm.dbg.value(metadata {} {}, metadata !{}, metadata !8), !dbg !{}", value.llvm_ty, value.llvm_operand, value.variable_id, value.location_id));
            }
            inserted = true;
        }
    }
    lines.join("\n")
}

pub(super) fn insert_function_local_debug_declares(
    llvm_ir: &str,
    declares: &[DebugLocalDeclare],
) -> String {
    if declares.is_empty() {
        return llvm_ir.to_string();
    }
    let by_alloca = declares
        .iter()
        .map(|value| (value.alloca_operand.as_str(), value))
        .collect::<HashMap<_, _>>();
    let mut lines = Vec::new();
    for line in llvm_ir.lines() {
        lines.push(line.to_string());
        let trimmed = line.trim();
        let Some((result, rest)) = trimmed.split_once(" = alloca ") else {
            continue;
        };
        if rest.trim().is_empty() {
            continue;
        }
        let Some(value) = by_alloca.get(result) else {
            continue;
        };
        lines.push(format!(
            "  call void @llvm.dbg.declare(metadata ptr {}, metadata !{}, metadata !8), !dbg !{}",
            value.alloca_operand, value.variable_id, value.location_id
        ));
    }
    lines.join("\n")
}

pub(super) fn insert_function_local_debug_values(
    llvm_ir: &str,
    values: &[DebugLocalValue],
) -> String {
    if values.is_empty() {
        return llvm_ir.to_string();
    }
    let by_operand = values
        .iter()
        .map(|value| (value.llvm_operand.as_str(), value))
        .collect::<HashMap<_, _>>();
    let mut lines = Vec::new();
    for line in llvm_ir.lines() {
        lines.push(line.to_string());
        let Some((_, operand)) = parse_llvm_value_result(line) else {
            continue;
        };
        let Some(value) = by_operand.get(operand.as_str()) else {
            continue;
        };
        lines.push(format!(
            "  call void @llvm.dbg.value(metadata {} {}, metadata !{}, metadata !8), !dbg !{}",
            value.llvm_ty, value.llvm_operand, value.variable_id, value.location_id
        ));
    }
    lines.join("\n")
}

pub(super) fn parse_llvm_function_params(llvm_ir: &str) -> Vec<(String, String)> {
    let Some(header) = llvm_ir.lines().next() else {
        return Vec::new();
    };
    let (Some(open), Some(close)) = (header.find('('), header.rfind(')')) else {
        return Vec::new();
    };
    split_llvm_param_list(&header[open + 1..close])
        .into_iter()
        .filter_map(|param| {
            let trimmed = param.trim();
            if trimmed.is_empty() {
                return None;
            }
            let percent = trimmed.rfind('%')?;
            let (ty, name) = (trimmed[..percent].trim(), trimmed[percent..].trim());
            (!ty.is_empty() && !name.is_empty()).then(|| (ty.to_string(), name.to_string()))
        })
        .collect()
}

pub(crate) fn split_llvm_param_list(params: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut start, mut depth) = (0usize, 0usize);
    for (index, ch) in params.char_indices() {
        match ch {
            '{' | '<' | '[' | '(' => depth += 1,
            '}' | '>' | ']' | ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(&params[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    parts.push(&params[start..]);
    parts
}

pub(super) fn first_llvm_function_symbol(llvm_ir: &str) -> Option<String> {
    let line = llvm_ir.lines().next()?;
    let rest = &line[line.find('@')? + 1..];
    Some(rest[..rest.find('(')?].to_string())
}

pub(super) fn escape_llvm_metadata_string(value: &str) -> String {
    value.replace('\\', "\\5C").replace('"', "\\22")
}

pub(super) struct DebugSnapshotInput<'a> {
    pub(super) debug: Option<&'a SharedDebugInfo>,
    pub(super) functions: &'a [MirFunction],
}

pub(super) fn apply_debug_metadata_to_snapshot(
    snapshot: &mut BackendDiffSnapshot,
    input: DebugSnapshotInput<'_>,
) {
    let Some(debug) = input.debug else {
        return;
    };
    let Some(primary_file_id) = debug
        .functions
        .first()
        .map(|function| function.source.file_id)
    else {
        return;
    };
    let Some(source) = debug
        .sources
        .iter()
        .find(|source| source.id == primary_file_id)
    else {
        return;
    };
    let path = source.path.as_str();
    let source_path = Path::new(path);
    let filename = source_path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or(path);
    let directory = source_path
        .parent()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    let functions = input.functions;
    let function_lines = collect_debug_function_lines(debug);
    if function_lines.is_empty() {
        return;
    }
    let expr_locations = collect_debug_expr_locations(debug);

    let metadata = vec![
        "!llvm.dbg.cu = !{!0}".to_string(),
        "!llvm.module.flags = !{!3, !4, !5}".to_string(),
        format!(
            "!0 = distinct !DICompileUnit(language: DW_LANG_C, file: !1, producer: \"Reml\", isOptimized: false, runtimeVersion: 0, emissionKind: FullDebug)"
        ),
        format!(
            "!1 = !DIFile(filename: \"{}\", directory: \"{}\")",
            escape_llvm_metadata_string(filename),
            escape_llvm_metadata_string(directory)
        ),
        "!2 = !DIBasicType(name: \"reml.value\", size: 64, encoding: DW_ATE_unsigned)".to_string(),
        "!3 = !{i32 7, !\"Dwarf Version\", i32 4}".to_string(),
        "!4 = !{i32 2, !\"Debug Info Version\", i32 3}".to_string(),
        "!5 = !{i32 1, !\"wchar_size\", i32 4}".to_string(),
        "!6 = !DISubroutineType(types: !7)".to_string(),
        "!7 = !{!2}".to_string(),
        "!8 = !DIExpression()".to_string(),
    ];

    let mut record_debug_ids = Vec::new();
    let functions_by_name = functions
        .iter()
        .map(|function| (function.name.as_str(), function))
        .collect::<HashMap<_, _>>();
    let mut debug_context = DebugMetadataContext::new(metadata, 10);
    for (record_index, record) in snapshot.functions.iter().enumerate() {
        let Some((line, column)) = function_lines.get(&record.name).copied() else {
            continue;
        };
        let subprogram_id = debug_context.allocate_id();
        let fallback_location_id = debug_context.allocate_id();
        let linkage_name =
            first_llvm_function_symbol(&record.llvm_ir).unwrap_or_else(|| record.name.clone());
        debug_context.metadata.push(format!(
            "!{subprogram_id} = distinct !DISubprogram(name: \"{}\", linkageName: \"{}\", scope: !1, file: !1, line: {line}, type: !6, scopeLine: {line}, spFlags: DISPFlagDefinition, unit: !0)",
            escape_llvm_metadata_string(&record.name),
            escape_llvm_metadata_string(&linkage_name)
        ));
        debug_context.metadata.push(format!(
            "!{fallback_location_id} = !DILocation(line: {line}, column: {column}, scope: !{subprogram_id})"
        ));
        let mut expr_location_ids = HashMap::new();
        if let Some(exprs) = expr_locations.get(&record.name) {
            for (expr_id, (expr_line, expr_column)) in exprs {
                let location_id = debug_context.allocate_id();
                expr_location_ids.insert(*expr_id, location_id);
                debug_context.metadata.push(format!(
                    "!{location_id} = !DILocation(line: {expr_line}, column: {expr_column}, scope: !{subprogram_id})"
                ));
            }
        }
        let param_debug_values = functions_by_name
            .get(record.name.as_str())
            .map(|function| {
                let function_context = FunctionDebugContext {
                    function,
                    llvm_ir: &record.llvm_ir,
                    instruction_expr_ids: &record.llvm_instruction_debug_expr_ids,
                    subprogram_id,
                    fallback_location_id,
                    expr_location_ids: &expr_location_ids,
                    expr_source_locations: expr_locations.get(&record.name),
                    line,
                };
                build_function_param_debug_values(&function_context, &mut debug_context)
            })
            .unwrap_or_default();
        let local_debug_declares = functions_by_name
            .get(record.name.as_str())
            .map(|function| {
                let function_context = FunctionDebugContext {
                    function,
                    llvm_ir: &record.llvm_ir,
                    instruction_expr_ids: &record.llvm_instruction_debug_expr_ids,
                    subprogram_id,
                    fallback_location_id,
                    expr_location_ids: &expr_location_ids,
                    expr_source_locations: expr_locations.get(&record.name),
                    line,
                };
                build_function_local_debug_declares(&function_context, &mut debug_context)
            })
            .unwrap_or_default();
        let local_debug_values = functions_by_name
            .get(record.name.as_str())
            .map(|function| {
                let function_context = FunctionDebugContext {
                    function,
                    llvm_ir: &record.llvm_ir,
                    instruction_expr_ids: &record.llvm_instruction_debug_expr_ids,
                    subprogram_id,
                    fallback_location_id,
                    expr_location_ids: &expr_location_ids,
                    expr_source_locations: expr_locations.get(&record.name),
                    line,
                };
                build_function_local_debug_values(&function_context, &mut debug_context)
            })
            .unwrap_or_default();
        record_debug_ids.push((
            record_index,
            subprogram_id,
            fallback_location_id,
            expr_location_ids,
            param_debug_values,
            local_debug_declares,
            local_debug_values,
        ));
    }
    if record_debug_ids.is_empty() {
        return;
    }

    for (
        record_index,
        subprogram_id,
        fallback_location_id,
        expr_location_ids,
        param_debug_values,
        local_debug_declares,
        local_debug_values,
    ) in record_debug_ids
    {
        if let Some(record) = snapshot.functions.get_mut(record_index) {
            let attachment_context = FunctionDebugAttachmentContext {
                subprogram_id,
                fallback_location_id,
                expr_location_ids: &expr_location_ids,
                instruction_expr_ids: &record.llvm_instruction_debug_expr_ids,
                param_debug_values: &param_debug_values,
                local_debug_declares: &local_debug_declares,
                local_debug_values: &local_debug_values,
            };
            record.llvm_ir = attach_function_debug_metadata(&record.llvm_ir, &attachment_context);
        };
    }
    if snapshot
        .functions
        .iter()
        .any(|record| record.llvm_ir.contains("@llvm.dbg.value"))
    {
        snapshot
            .llvm_decls
            .push("declare void @llvm.dbg.value(metadata, metadata, metadata)".to_string());
    }
    if snapshot
        .functions
        .iter()
        .any(|record| record.llvm_ir.contains("@llvm.dbg.declare"))
    {
        snapshot
            .llvm_decls
            .push("declare void @llvm.dbg.declare(metadata, metadata, metadata)".to_string());
    }
    snapshot.llvm_globals.extend(debug_context.metadata);
}

fn reml_type_debug_label(ty: &RemlType) -> String {
    match ty {
        RemlType::Bool => "bool".to_string(),
        RemlType::Char => "Char".to_string(),
        RemlType::I8 => "i8".to_string(),
        RemlType::I16 => "i16".to_string(),
        RemlType::I32 => "i32".to_string(),
        RemlType::I64 => "i64".to_string(),
        RemlType::U8 => "u8".to_string(),
        RemlType::U16 => "u16".to_string(),
        RemlType::U32 => "u32".to_string(),
        RemlType::U64 => "u64".to_string(),
        RemlType::F32 => "f32".to_string(),
        RemlType::F64 => "f64".to_string(),
        RemlType::MemorySize => "MemorySize".to_string(),
        RemlType::MemoryOffset => "MemoryOffset".to_string(),
        RemlType::MemoryAddress => "MemoryAddress".to_string(),
        RemlType::CSize => reml_mir::c_scalar::C_SIZE_T.to_string(),
        RemlType::CPtrDiff => reml_mir::c_scalar::C_PTRDIFF_T.to_string(),
        RemlType::CInteger(ty) => ty.mir_token().to_string(),
        RemlType::Pointer | RemlType::CAddress { .. } => "ptr".to_string(),
        RemlType::String => "str".to_string(),
        RemlType::ParseResult => "ParseResult".to_string(),
        RemlType::Struct(name) => name.clone(),
        RemlType::Array { element, length } => {
            format!("[{}; {length}]", reml_type_debug_label(element))
        }
        RemlType::Slice(element) => format!("[{}]", reml_type_debug_label(element)),
        RemlType::ReadOnlyIntegerSlice => "&[integer]".into(),
        RemlType::MutableIntegerSlice => "&write [integer]".into(),
        RemlType::Set(element) => format!("Set<{}>", reml_type_debug_label(element)),
        RemlType::Ref { mutable, to } => {
            if *mutable {
                format!("&write {}", reml_type_debug_label(to))
            } else {
                format!("&{}", reml_type_debug_label(to))
            }
        }
        RemlType::Unit => "unit".to_string(),
        RemlType::RowTuple(elements) => format!(
            "({})",
            elements
                .iter()
                .map(reml_type_debug_label)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        RemlType::Adt { .. } => "adt".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    /// Appends `!dbg` to the function header even when the return type is a struct.
    fn attach_function_debug_attachment_keeps_struct_return_type() {
        let llvm_ir =
            "define {ptr, i64} @build_bridge_id() {\nentry:\n  ret {ptr, i64} zeroinitializer\n}";
        let attached = attach_function_debug_attachment(llvm_ir, 10).expect("debug attachment");
        assert!(
            attached.starts_with("define {ptr, i64} @build_bridge_id() !dbg !10 {"),
            "debug attachment should be placed before the function body: {attached}"
        );
        assert!(
            !attached.starts_with("define !dbg"),
            "debug attachment must not split the struct return type: {attached}"
        );
    }

    #[test]
    /// Checks that commas inside aggregate types do not split LLVM function arguments.
    fn parse_llvm_function_params_handles_nested_commas() {
        let llvm_ir = "define void @demo({ptr, i64} %name, i64 %count, [4 x i8] %tag, ptr %out) {";
        let params = parse_llvm_function_params(llvm_ir);
        assert_eq!(
            params,
            vec![
                ("{ptr, i64}".to_string(), "%name".to_string()),
                ("i64".to_string(), "%count".to_string()),
                ("[4 x i8]".to_string(), "%tag".to_string()),
                ("ptr".to_string(), "%out".to_string())
            ]
        );
    }

    #[test]
    /// Checks that argument `llvm.dbg.value` calls follow the entry block label.
    fn insert_function_param_debug_values_inserts_after_entry_label() {
        let llvm_ir = "define i64 @add(i64 %a, i64 %b) !dbg !10 {\nentry:\n  %0 = add i64 %a, %b, !dbg !11\n  ret i64 %0, !dbg !11\n}";
        let inserted = insert_function_param_debug_values(
            llvm_ir,
            &[
                DebugParamValue {
                    llvm_ty: "i64".to_string(),
                    llvm_operand: "%a".to_string(),
                    variable_id: 12,
                    location_id: 11,
                },
                DebugParamValue {
                    llvm_ty: "i64".to_string(),
                    llvm_operand: "%b".to_string(),
                    variable_id: 13,
                    location_id: 11,
                },
            ],
        );
        let expected = "define i64 @add(i64 %a, i64 %b) !dbg !10 {\nentry:\n  call void @llvm.dbg.value(metadata i64 %a, metadata !12, metadata !8), !dbg !11\n  call void @llvm.dbg.value(metadata i64 %b, metadata !13, metadata !8), !dbg !11\n  %0 = add i64 %a, %b, !dbg !11\n  ret i64 %0, !dbg !11\n}";
        assert_eq!(inserted, expected);
    }

    #[test]
    /// Checks that an LLVM alloca result operand can be extracted for a local debug declaration.
    fn parse_llvm_alloca_operands_collects_stack_slots() {
        let llvm_ir = "define i64 @main() {\nentry:\n  %result_addr2 = alloca i64\n  store i64 42, ptr %result_addr2\n  %tmp = add i64 1, 2\n  %name_addr4 = alloca {ptr, i64}\n}";
        assert_eq!(
            parse_llvm_alloca_operands(llvm_ir),
            vec!["%result_addr2".to_string(), "%name_addr4".to_string()]
        );
    }

    #[test]
    /// Checks that a local variable's `llvm.dbg.declare` immediately follows its alloca.
    fn insert_function_local_debug_declares_inserts_after_alloca() {
        let llvm_ir = "define i64 @main() !dbg !10 {\nentry:\n  %result_addr2 = alloca i64, !dbg !11\n  store i64 42, ptr %result_addr2, !dbg !11\n  ret i64 42, !dbg !11\n}";
        let inserted = insert_function_local_debug_declares(
            llvm_ir,
            &[DebugLocalDeclare {
                alloca_operand: "%result_addr2".to_string(),
                variable_id: 12,
                location_id: 11,
            }],
        );
        let expected = "define i64 @main() !dbg !10 {\nentry:\n  %result_addr2 = alloca i64, !dbg !11\n  call void @llvm.dbg.declare(metadata ptr %result_addr2, metadata !12, metadata !8), !dbg !11\n  store i64 42, ptr %result_addr2, !dbg !11\n  ret i64 42, !dbg !11\n}";
        assert_eq!(inserted, expected);
    }

    #[test]
    /// Checks that instruction result types and operands can be extracted for `dbg.value`.
    fn parse_llvm_value_result_extracts_result_type_and_operand() {
        assert_eq!(
            parse_llvm_value_result("  %call1 = call i64 @add(i64 2, i64 40)"),
            Some(("i64".to_string(), "%call1".to_string()))
        );
        assert_eq!(
            parse_llvm_value_result("  %sum = add i64 %a, %b"),
            Some(("i64".to_string(), "%sum".to_string()))
        );
        assert_eq!(
            parse_llvm_value_result("  %flag = icmp eq i64 %a, %b"),
            Some(("i1".to_string(), "%flag".to_string()))
        );
        for line in [
            "  %text = load {ptr, i64}, ptr %text_addr",
            "  %text = call {ptr, i64} @reml_unbox_string(ptr %box)",
        ] {
            assert_eq!(
                parse_llvm_value_result(line),
                Some(("{ptr, i64}".to_string(), "%text".to_string()))
            );
        }
        for line in [
            "  %count = load atomic i64, ptr %cell seq_cst, align 8",
            "  %count = load atomic volatile i64, ptr %cell seq_cst, align 8",
            "  %count = load volatile i64, ptr %cell, align 8",
        ] {
            assert_eq!(
                parse_llvm_value_result(line),
                Some(("i64".to_string(), "%count".to_string()))
            );
        }
        assert_eq!(
            parse_llvm_value_result("  %addr = alloca i64"),
            None,
            "alloca は dbg.value 対象ではなく dbg.declare 対象にする"
        );
    }

    #[test]
    /// Checks that LLVM instruction results can be associated with MIR expression IDs.
    fn parse_llvm_value_results_by_expr_id_uses_instruction_expr_ids() {
        let llvm_ir = "define i64 @demo() {\nentry:\n  ; exec expr#1\n  %call1 = call i64 @add(i64 2, i64 40)\n  %sum = add i64 %call1, 1\n  ret i64 %sum\n}";
        let results =
            parse_llvm_value_results_by_expr_id(llvm_ir, &[None, Some(3), Some(4), Some(4)]);
        assert_eq!(
            results.get(&3),
            Some(&("i64".to_string(), "%call1".to_string()))
        );
        assert_eq!(
            results.get(&4),
            Some(&("i64".to_string(), "%sum".to_string()))
        );
    }

    #[test]
    /// Checks that `llvm.dbg.value` immediately follows the SSA definition of a local without an alloca.
    fn insert_function_local_debug_values_inserts_after_ssa_result() {
        let llvm_ir = "define i64 @demo() !dbg !10 {\nentry:\n  %call1 = call i64 @add(i64 2, i64 40), !dbg !11\n  ret i64 %call1, !dbg !11\n}";
        let inserted = insert_function_local_debug_values(
            llvm_ir,
            &[DebugLocalValue {
                llvm_ty: "i64".to_string(),
                llvm_operand: "%call1".to_string(),
                variable_id: 12,
                location_id: 11,
            }],
        );
        let expected = "define i64 @demo() !dbg !10 {\nentry:\n  %call1 = call i64 @add(i64 2, i64 40), !dbg !11\n  call void @llvm.dbg.value(metadata i64 %call1, metadata !12, metadata !8), !dbg !11\n  ret i64 %call1, !dbg !11\n}";
        assert_eq!(inserted, expected);
    }

    #[test]
    /// Checks that Reml type labels map to DWARF basic type metadata.
    fn render_debug_type_metadata_uses_specific_type_names() {
        assert_eq!(
            render_debug_type_metadata(42, "i64"),
            "!42 = !DIBasicType(name: \"i64\", size: 64, encoding: DW_ATE_signed)"
        );
        assert_eq!(
            render_debug_type_metadata(43, "bool"),
            "!43 = !DIBasicType(name: \"bool\", size: 1, encoding: DW_ATE_boolean)"
        );
        assert_eq!(
            render_debug_type_metadata(44, "Option<i64>"),
            "!44 = !DIBasicType(name: \"reml.Option<i64>\", size: 64, encoding: DW_ATE_unsigned)"
        );
    }

    #[test]
    fn debug_metadata_context_owns_id_allocation_and_type_deduplication() {
        let mut context = DebugMetadataContext::new(vec!["seed".to_string()], 10);
        assert_eq!(context.allocate_id(), 10);
        let first = context.ensure_type_id("Option<i64>");
        let second = context.ensure_type_id("Option<i64>");
        assert_eq!(first, 11);
        assert_eq!(second, first);
        assert_eq!(context.next_id, 12);
        assert_eq!(context.metadata.len(), 2);
        assert!(context.metadata[1].contains("Option<i64>"));
        assert!(
            collect_function_local_binding_debug_info(&MirFunction::new("f", "ccc")).is_empty()
        );
        let binding = MirLocalBindingDebugInfo {
            name: "value".into(),
            value_expr_id: 7,
            ty: "i64".into(),
        };
        assert_eq!(
            (
                binding.name.as_str(),
                binding.value_expr_id,
                binding.ty.as_str()
            ),
            ("value", 7, "i64")
        );
        assert_eq!(
            find_alloca_for_local_binding(&["%value_addr".into()], "value"),
            Some("%value_addr".into())
        );
        assert_eq!(
            attach_instruction_debug_location("  ret i64 0", 12),
            "  ret i64 0, !dbg !12"
        );
    }
}
