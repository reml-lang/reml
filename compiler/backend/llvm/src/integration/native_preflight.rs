//! Validates extern and native input types, references, ownership, and embedding policy before acceptance.
use super::{valid_span, MirExternNativeEnvelopeError};
use crate::native_fragment::{llvm_instruction_result_type, llvm_placeholder_types};
use serde_json::Value;
use std::collections::BTreeSet;

pub(super) fn validate_extern_native_envelopes(
    root: &Value,
) -> Result<(), MirExternNativeEnvelopeError> {
    let mut extern_names = BTreeSet::new();
    for extern_item in root
        .get("externs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let name = validate_extern_header(extern_item)?;
        validate_extern_signature(extern_item, name)?;
        validate_extern_target(extern_item, name)?;
        validate_extern_ownership(extern_item, name)?;
        if !extern_names.insert(name) {
            return Err(MirExternNativeEnvelopeError::new(
                "backend.mir.extern.duplicate",
                format!("extern={name}"),
            ));
        }
    }

    for function in root
        .get("functions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        validate_native_function(function, root.get("debug"))?;
    }
    Ok(())
}

pub(super) fn is_pointer_contract_type(ty: &str) -> bool {
    let normalized = ty.trim();
    normalized.starts_with("Ptr<")
        || normalized.starts_with("MutPtr<")
        || normalized.starts_with("ConstPtr<")
        || normalized.starts_with("NonNullPtr<")
        || normalized.starts_with("Ref<")
        || normalized.starts_with('*')
        || reml_mir::c_scalar::foreign_pointer_argument(normalized).is_some()
}

fn require_native_ref(
    map: &serde_json::Map<String, Value>,
    field: &str,
    ids: &BTreeSet<usize>,
    function: &str,
    expr: usize,
) -> Result<(), MirExternNativeEnvelopeError> {
    if map
        .get(field)
        .and_then(Value::as_u64)
        .map(|id| ids.contains(&(id as usize)))
        .unwrap_or(false)
    {
        Ok(())
    } else {
        Err(MirExternNativeEnvelopeError::new(
            "backend.mir.native.reference.unresolved",
            format!("function={function} expr={expr} field={field}"),
        ))
    }
}

fn required_native_array<'a>(
    map: &'a serde_json::Map<String, Value>,
    field: &str,
    function: &str,
    expr: usize,
) -> Result<&'a Vec<Value>, MirExternNativeEnvelopeError> {
    map.get(field).and_then(Value::as_array).ok_or_else(|| {
        MirExternNativeEnvelopeError::new(
            "backend.mir.native.field.missing",
            format!("function={function} expr={expr} field={field}"),
        )
    })
}

fn validate_inline_asm(
    map: &serde_json::Map<String, Value>,
    exprs: &[Value],
    ids: &BTreeSet<usize>,
    function: &str,
    expr: usize,
) -> Result<(), MirExternNativeEnvelopeError> {
    if map
        .get("template")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .is_none()
    {
        return Err(MirExternNativeEnvelopeError::new(
            "backend.mir.native.template.missing",
            format!("function={function} expr={expr}"),
        ));
    }
    let outputs = required_native_array(map, "outputs", function, expr)?;
    let inputs = required_native_array(map, "inputs", function, expr)?;
    let clobbers = required_native_array(map, "clobbers", function, expr)?;
    let options = required_native_array(map, "options", function, expr)?;
    validate_asm_outputs(outputs, exprs, ids, function, expr)?;
    validate_asm_inputs(inputs, ids, function, expr)?;
    validate_asm_clobbers(clobbers, function, expr)?;
    validate_asm_options(options, function, expr)?;
    Ok(())
}

fn validate_llvm_ir(
    map: &serde_json::Map<String, Value>,
    ids: &BTreeSet<usize>,
    function: &str,
    expr: usize,
) -> Result<(), MirExternNativeEnvelopeError> {
    let source = read_llvm_contract(map, function, expr)?;
    validate_llvm_input_refs(source.inputs, source.template, ids, function, expr)?;
    validate_llvm_fragment_policy(source.template, function, expr)?;
    validate_llvm_operand_types(source.input_types, source.template, function, expr)?;
    validate_llvm_result(
        source.result_type,
        source.result_abi,
        source.template,
        function,
        expr,
    )?;
    Ok(())
}

fn validate_llvm_fragment_policy(
    template: &str,
    function: &str,
    expr: usize,
) -> Result<(), MirExternNativeEnvelopeError> {
    const ALLOWED_OPCODES: &[&str] = &[
        "add",
        "sub",
        "mul",
        "udiv",
        "sdiv",
        "urem",
        "srem",
        "and",
        "or",
        "xor",
        "shl",
        "lshr",
        "ashr",
        "fadd",
        "fsub",
        "fmul",
        "fdiv",
        "frem",
        "icmp",
        "fcmp",
        "select",
        "trunc",
        "zext",
        "sext",
        "fptrunc",
        "fpext",
        "fptoui",
        "fptosi",
        "uitofp",
        "sitofp",
        "ptrtoint",
        "inttoptr",
        "bitcast",
        "addrspacecast",
    ];
    let mut definitions = BTreeSet::new();
    for source_line in template.lines() {
        let line = strip_llvm_comment(source_line);
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        validate_fragment_directives(trimmed, function, expr)?;
        validate_fragment_ssa(trimmed, &mut definitions, ALLOWED_OPCODES, function, expr)?;
    }
    Ok(())
}

fn strip_llvm_comment(line: &str) -> String {
    let mut output = String::new();
    let mut in_string = false;
    let mut escaped = false;
    for ch in line.chars() {
        if in_string {
            output.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
        } else if ch == '"' {
            in_string = true;
            output.push(ch);
        } else if ch == ';' {
            break;
        } else {
            output.push(ch);
        }
    }
    output
}

fn llvm_contains_unquoted(text: &str, needle: char) -> bool {
    let mut in_string = false;
    let mut escaped = false;
    for ch in text.chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
        } else if ch == '"' {
            in_string = true;
        } else if ch == needle {
            return true;
        }
    }
    false
}

fn llvm_ssa_tokens(text: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    let mut escaped = false;
    while let Some(ch) = chars.next() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        if ch == '"' {
            in_string = true;
            continue;
        }
        if ch != '%' {
            continue;
        }
        let mut ident = String::new();
        while let Some(next) = chars.peek().copied() {
            if next.is_ascii_alphanumeric() || matches!(next, '_' | '.') {
                ident.push(next);
                chars.next();
            } else {
                break;
            }
        }
        if !ident.is_empty() {
            result.push(format!("%{ident}"));
        }
    }
    result
}

fn native_abi_llvm_type(value: &Value) -> Option<String> {
    match value.get("kind")?.as_str()? {
        "integer" => Some(format!("i{}", value.get("bits")?.as_u64()?)),
        "float" => Some(match value.get("bits")?.as_u64()? {
            16 => "half".to_string(),
            32 => "float".to_string(),
            64 => "double".to_string(),
            bits => format!("f{bits}"),
        }),
        "pointer" => Some(match value.get("address_space")?.as_u64()? {
            0 => "ptr".to_string(),
            space => format!("ptr addrspace({space})"),
        }),
        "unit" => Some("void".to_string()),
        "aggregate" if value.get("pass_mode")?.as_str()? == "indirect" => Some("ptr".to_string()),
        _ => None,
    }
}

fn native_abi_writeback_mode(value: &Value) -> Option<&'static str> {
    match value.get("kind")?.as_str()? {
        "integer" | "float" => Some("scalar"),
        "pointer" => match value.get("mutability")?.as_str()? {
            "mut" => Some("pointer"),
            "const" => Some("reference"),
            _ => None,
        },
        "aggregate" if value.get("pass_mode")?.as_str()? == "indirect" => {
            Some("aggregate_indirect")
        }
        _ => None,
    }
}

fn llvm_placeholder_indices(template: &str) -> Vec<usize> {
    let bytes = template.as_bytes();
    let mut result = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'$' {
            let start = index + 1;
            let mut end = start;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            if end > start {
                if let Ok(value) = template[start..end].parse() {
                    result.push(value);
                }
            }
            index = end;
        } else {
            index += 1;
        }
    }
    result
}

fn validate_extern_header(extern_item: &Value) -> Result<&str, MirExternNativeEnvelopeError> {
    let name = extern_item
        .get("name")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| {
            MirExternNativeEnvelopeError::new("backend.mir.extern.name.missing", "extern name")
        })?;
    if !valid_span(extern_item.get("span")) {
        return Err(MirExternNativeEnvelopeError::new(
            "backend.mir.extern.span.missing",
            format!("extern={name}"),
        ));
    }
    if !matches!(
        extern_item.get("abi").and_then(Value::as_str),
        Some("C" | "system")
    ) {
        return Err(MirExternNativeEnvelopeError::new(
            "backend.mir.extern.abi.unsupported",
            format!("extern={name}"),
        ));
    }
    if extern_item
        .get("symbol")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .is_none()
    {
        return Err(MirExternNativeEnvelopeError::new(
            "backend.mir.extern.symbol.missing",
            format!("extern={name}"),
        ));
    }
    Ok(name)
}

fn validate_extern_signature(
    extern_item: &Value,
    name: &str,
) -> Result<(), MirExternNativeEnvelopeError> {
    if let Some(return_type) = extern_item.get("return_type") {
        if return_type
            .as_str()
            .filter(|value| !value.trim().is_empty())
            .is_none()
        {
            return Err(MirExternNativeEnvelopeError::new(
                "backend.mir.extern.return_type.invalid",
                format!("extern={name}"),
            ));
        }
        for (index, param) in extern_item
            .get("params")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let valid_name = param
                .get("name")
                .and_then(Value::as_str)
                .is_some_and(|value| !value.trim().is_empty());
            let valid_type = param
                .get("ty")
                .and_then(Value::as_str)
                .is_some_and(|value| !value.trim().is_empty() && value != "_");
            if !valid_name || !valid_type {
                return Err(MirExternNativeEnvelopeError::new(
                    "backend.mir.extern.parameter.invalid",
                    format!("extern={name} parameter={index}"),
                ));
            }
        }
    }
    Ok(())
}

fn validate_extern_target(
    extern_item: &Value,
    name: &str,
) -> Result<(), MirExternNativeEnvelopeError> {
    if let Some(callconv) = extern_item
        .get("calling_convention")
        .and_then(Value::as_str)
    {
        if !matches!(callconv, "c" | "system" | "aapcs64" | "win64") {
            return Err(MirExternNativeEnvelopeError::new(
                "backend.mir.extern.callconv.unsupported",
                format!("extern={name} callconv={callconv}"),
            ));
        }
    }
    if let Some(target) = extern_item.get("target").and_then(Value::as_str) {
        if target.trim().is_empty() {
            return Err(MirExternNativeEnvelopeError::new(
                "backend.mir.extern.target.invalid",
                format!("extern={name}"),
            ));
        }
    }
    if let Some(ownership) = extern_item.get("ownership").and_then(Value::as_str) {
        return Err(MirExternNativeEnvelopeError::new(
            "backend.mir.extern.ownership.legacy",
            format!("extern={name} ownership={ownership}"),
        ));
    }
    Ok(())
}

fn validate_extern_ownership(
    extern_item: &Value,
    name: &str,
) -> Result<(), MirExternNativeEnvelopeError> {
    let params = extern_item
        .get("params")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let return_type = extern_item
        .get("return_type")
        .and_then(Value::as_str)
        .unwrap_or("unit");
    let mut ownership_subjects = BTreeSet::new();
    for contract in extern_item
        .get("ownership_contracts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        validate_ownership_identity(contract, name)?;
        let mode = contract
            .get("mode")
            .and_then(Value::as_str)
            .unwrap_or("<missing>");
        let subject = contract.get("subject").ok_or_else(|| {
            MirExternNativeEnvelopeError::new(
                "backend.mir.extern.ownership.subject_invalid",
                format!("extern={name}"),
            )
        })?;
        let subject_key = validate_ownership_subject(subject, mode, params, return_type, name)?;
        if !ownership_subjects.insert(subject_key) {
            return Err(MirExternNativeEnvelopeError::new(
                "backend.mir.extern.ownership.subject_duplicate",
                format!("extern={name}"),
            ));
        }
        validate_ownership_release(contract, mode, name)?;
        if let Some(buffer) = contract.get("buffer") {
            validate_extern_buffer(buffer, contract, mode, subject, params, name)?;
        }
    }
    Ok(())
}

fn validate_extern_buffer(
    buffer: &Value,
    contract: &Value,
    mode: &str,
    subject: &Value,
    params: &[Value],
    name: &str,
) -> Result<(), MirExternNativeEnvelopeError> {
    use reml_mir::c_scalar::{borrowed_pointee, borrowed_pointer_row, borrowed_slice_pointee, C_SIZE_T};
    use reml_mir::{MirFfiBufferContract, MirFfiEmptyBuffer};

    let valid = serde_json::from_value::<MirFfiBufferContract>(buffer.clone())
        .ok()
        .is_some_and(|buffer| {
            let subject_index = subject
                .get("index")
                .and_then(Value::as_u64)
                .and_then(|index| usize::try_from(index).ok());
            let subject_type = subject_index
                .and_then(|index| params.get(index))
                .and_then(|parameter| parameter.get("ty"))
                .and_then(Value::as_str);
            let access = subject_type.and_then(|ty| {
                borrowed_slice_pointee(ty)
                    .map(|(_, _, mutable)| if mutable { "mut" } else { "const" })
                    .or_else(|| borrowed_pointee(ty).map(|_| "const"))
                    .or_else(|| borrowed_pointer_row(ty).map(|_| "const"))
                    .or_else(|| (ty == reml_contracts::stdlib::v3::C_OUTPUT_BUFFER_TYPE).then_some("mut"))
            });
            let length = params.get(buffer.length_index);
            let length_type = length.and_then(|parameter| parameter.get("ty")).and_then(Value::as_str);
            let length_name = length.and_then(|parameter| parameter.get("name")).and_then(Value::as_str);
            mode == "borrowed"
                && subject_index.is_some_and(|index| index != buffer.length_index)
                && access.is_some()
                && length_type == Some(C_SIZE_T)
                && length_name == Some(buffer.length_name.as_str())
                && contract.get("lifetime").and_then(Value::as_str) == Some("call")
                && contract.get("mutability").and_then(Value::as_str).unwrap_or("const") == access.unwrap_or("")
                && contract.get("nullable").and_then(Value::as_bool).unwrap_or(false)
                    == (buffer.empty == MirFfiEmptyBuffer::Null)
        });
    if valid {
        Ok(())
    } else {
        Err(MirExternNativeEnvelopeError::new(
            "backend.mir.extern.buffer.invalid",
            format!("extern={name}"),
        ))
    }
}

fn validate_native_function(
    function: &Value,
    source_map: Option<&Value>,
) -> Result<(), MirExternNativeEnvelopeError> {
    let name = function
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("<unknown>");
    if function.get("ffi_calls").is_some() {
        return Err(MirExternNativeEnvelopeError::new(
            "backend.mir.ffi_calls.legacy_unsupported",
            format!("function={name}"),
        ));
    }
    let Some(exprs) = function.get("exprs").and_then(Value::as_array) else {
        return Ok(());
    };
    let ids = exprs
        .iter()
        .filter_map(|expr| expr.get("id").and_then(Value::as_u64).map(|id| id as usize))
        .collect::<BTreeSet<_>>();
    for expr in exprs {
        let expr_id = expr.get("id").and_then(Value::as_u64).unwrap_or(u64::MAX) as usize;
        let Some(kind) = expr.get("kind").and_then(Value::as_object) else {
            continue;
        };
        let result = match kind.get("kind").and_then(Value::as_str) {
            Some("unsafe") => require_native_ref(kind, "body", &ids, name, expr_id),
            Some("inline_asm") => validate_inline_asm(kind, exprs, &ids, name, expr_id),
            Some("llvm_ir") => validate_llvm_ir(kind, &ids, name, expr_id),
            Some(value) if value.starts_with("inline_asm_") || value.starts_with("llvm_ir_") => {
                Err(MirExternNativeEnvelopeError::new(
                    "backend.mir.native.kind.unsupported",
                    format!("function={name} expr={expr_id} kind={value}"),
                ))
            }
            _ => continue,
        };
        result.map_err(|mut error| {
            let debug = source_map.and_then(|map| serde_json::from_value(map.clone()).ok());
            if let Some((path, line, column)) = debug
                .as_ref()
                .and_then(|map| crate::debug_metadata::mir_expr_source_location(map, name, expr_id))
            {
                error.context = format!("{path}:{line}:{column}: {}", error.context);
            }
            error
        })?;
    }
    Ok(())
}

fn validate_ownership_identity(
    contract: &Value,
    name: &str,
) -> Result<(), MirExternNativeEnvelopeError> {
    let schema = contract
        .get("schema_version")
        .and_then(Value::as_str)
        .unwrap_or("<missing>");
    if schema != "reml.ffi-ownership/1" {
        return Err(MirExternNativeEnvelopeError::new(
            "backend.mir.extern.ownership.schema_unsupported",
            format!("extern={name} schema={schema}"),
        ));
    }
    if contract.get("extern_name").and_then(Value::as_str) != Some(name) {
        return Err(MirExternNativeEnvelopeError::new(
            "backend.mir.extern.ownership.extern_mismatch",
            format!("extern={name}"),
        ));
    }
    Ok(())
}

fn validate_ownership_subject(
    subject: &Value,
    mode: &str,
    params: &[Value],
    return_type: &str,
    name: &str,
) -> Result<String, MirExternNativeEnvelopeError> {
    let kind = subject.get("kind").and_then(Value::as_str).unwrap_or("");
    let subject_key = match kind {
        "parameter" => {
            let index = subject
                .get("index")
                .and_then(Value::as_u64)
                .and_then(|index| usize::try_from(index).ok())
                .ok_or_else(|| {
                    MirExternNativeEnvelopeError::new(
                        "backend.mir.extern.ownership.subject_invalid",
                        format!("extern={name}"),
                    )
                })?;
            let Some(param) = params.get(index) else {
                return Err(MirExternNativeEnvelopeError::new(
                    "backend.mir.extern.ownership.subject_invalid",
                    format!("extern={name} parameter={index}"),
                ));
            };
            let param_name = param.get("name").and_then(Value::as_str).unwrap_or("");
            let contract_name = subject.get("name").and_then(Value::as_str).unwrap_or("");
            let ty = param.get("ty").and_then(Value::as_str).unwrap_or("");
            if contract_name != param_name
                || !(is_pointer_contract_type(ty)
                    || ty.starts_with('&')
                    || (mode == "borrowed" && matches!(
                        ty, reml_contracts::stdlib::v3::C_STR_VIEW_TYPE | reml_contracts::stdlib::v3::C_OUTPUT_BUFFER_TYPE
                    ))
                    || (mode == "borrowed" && reml_mir::c_scalar::CFunctionPointer::from_callback_type_token(ty).is_some()))
            {
                return Err(MirExternNativeEnvelopeError::new(
                    "backend.mir.extern.ownership.subject_invalid",
                    format!("extern={name} parameter={index}"),
                ));
            }
            if !matches!(mode, "borrowed" | "transferred") {
                return Err(MirExternNativeEnvelopeError::new(
                    "backend.mir.extern.ownership.mode_invalid",
                    format!("extern={name} mode={mode}"),
                ));
            }
            format!("parameter:{index}")
        }
        "return" => {
            if mode != "owned" || !is_pointer_contract_type(return_type) {
                return Err(MirExternNativeEnvelopeError::new(
                    "backend.mir.extern.ownership.mode_invalid",
                    format!("extern={name} mode={mode}"),
                ));
            }
            "return".to_string()
        }
        _ => {
            return Err(MirExternNativeEnvelopeError::new(
                "backend.mir.extern.ownership.subject_invalid",
                format!("extern={name}"),
            ))
        }
    };
    Ok(subject_key)
}

fn validate_ownership_release(
    contract: &Value,
    mode: &str,
    name: &str,
) -> Result<(), MirExternNativeEnvelopeError> {
    let allocator = contract.get("allocator_domain").and_then(Value::as_str);
    let destructor = contract.get("destructor_symbol").and_then(Value::as_str);
    if matches!(mode, "transferred" | "owned")
        && (allocator.is_none_or(|value| value.trim().is_empty())
            || destructor.is_none_or(|value| value.trim().is_empty()))
    {
        return Err(MirExternNativeEnvelopeError::new(
            "backend.mir.extern.ownership.release_contract_missing",
            format!("extern={name} mode={mode}"),
        ));
    }
    let lifetime = contract.get("lifetime").and_then(Value::as_str);
    if (mode == "borrowed" && !matches!(lifetime, None | Some("call" | reml_mir::c_scalar::RETAINED_CALLBACK_LIFETIME)))
        || (matches!(mode, "transferred" | "owned") && lifetime.is_some())
    {
        return Err(MirExternNativeEnvelopeError::new(
            "backend.mir.extern.ownership.lifetime_invalid",
            format!("extern={name} mode={mode}"),
        ));
    }
    if mode == "borrowed" && (allocator.is_some() || destructor.is_some()) {
        return Err(MirExternNativeEnvelopeError::new(
            "backend.mir.extern.ownership.release_contract_forbidden",
            format!("extern={name} mode={mode}"),
        ));
    }
    if let Some(mutability) = contract.get("mutability").and_then(Value::as_str) {
        if !matches!(mutability, "const" | "mut") {
            return Err(MirExternNativeEnvelopeError::new(
                "backend.mir.extern.ownership.mutability_invalid",
                format!("extern={name} mutability={mutability}"),
            ));
        }
    }
    if contract
        .get("nullable")
        .is_some_and(|value| !value.is_boolean())
    {
        return Err(MirExternNativeEnvelopeError::new(
            "backend.mir.extern.ownership.nullability_invalid",
            format!("extern={name}"),
        ));
    }
    Ok(())
}

fn validate_asm_outputs(
    outputs: &[Value],
    exprs: &[Value],
    ids: &BTreeSet<usize>,
    function: &str,
    expr: usize,
) -> Result<(), MirExternNativeEnvelopeError> {
    let mut targets = BTreeSet::new();
    for output in outputs {
        let target = validate_asm_output_reference(output, ids, function, expr)?;
        if !targets.insert(target) {
            return Err(MirExternNativeEnvelopeError::new(
                "backend.mir.inline_asm.output.duplicate",
                format!("function={function} expr={expr} target={target}"),
            ));
        }
        validate_asm_output_target(exprs, target, function, expr)?;
        validate_asm_output_writeback(output, target, function, expr)?;
    }
    Ok(())
}

fn validate_asm_inputs(
    inputs: &[Value],
    ids: &BTreeSet<usize>,
    function: &str,
    expr: usize,
) -> Result<(), MirExternNativeEnvelopeError> {
    for input in inputs {
        if input
            .get("constraint")
            .and_then(Value::as_str)
            .filter(|value| !value.trim().is_empty())
            .is_none()
        {
            return Err(MirExternNativeEnvelopeError::new(
                "backend.mir.inline_asm.constraint.invalid",
                format!("function={function} expr={expr}"),
            ));
        }
        let Some(input_expr) = input
            .get("expr")
            .and_then(Value::as_u64)
            .map(|id| id as usize)
        else {
            return Err(MirExternNativeEnvelopeError::new(
                "backend.mir.native.field.missing",
                format!("function={function} expr={expr} input"),
            ));
        };
        if !ids.contains(&input_expr) {
            return Err(MirExternNativeEnvelopeError::new(
                "backend.mir.native.reference.unresolved",
                format!("function={function} expr={expr} input={input_expr}"),
            ));
        }
        if input
            .get("operand_type")
            .and_then(native_abi_llvm_type)
            .is_none()
        {
            return Err(MirExternNativeEnvelopeError::new(
                "native.inline_asm.typed_contract_missing",
                format!("function={function} expr={expr} input={input_expr}"),
            ));
        }
    }
    Ok(())
}

fn validate_asm_clobbers(
    clobbers: &[Value],
    function: &str,
    expr: usize,
) -> Result<(), MirExternNativeEnvelopeError> {
    let mut seen_clobbers = BTreeSet::new();
    for clobber in clobbers {
        let value = clobber
            .as_str()
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| {
                MirExternNativeEnvelopeError::new(
                    "backend.mir.inline_asm.clobber.invalid",
                    format!("function={function} expr={expr}"),
                )
            })?;
        if !seen_clobbers.insert(value) {
            return Err(MirExternNativeEnvelopeError::new(
                "backend.mir.inline_asm.clobber.invalid",
                format!("function={function} expr={expr} clobber={value}"),
            ));
        }
    }
    Ok(())
}

fn validate_asm_options(
    options: &[Value],
    function: &str,
    expr: usize,
) -> Result<(), MirExternNativeEnvelopeError> {
    let mut seen_options = BTreeSet::new();
    for option in options {
        let value = option.as_str().ok_or_else(|| {
            MirExternNativeEnvelopeError::new(
                "backend.mir.inline_asm.option.unsupported",
                format!("function={function} expr={expr}"),
            )
        })?;
        if !matches!(
            value,
            "volatile" | "sideeffect" | "alignstack" | "align_stack"
        ) {
            return Err(MirExternNativeEnvelopeError::new(
                "backend.mir.inline_asm.option.unsupported",
                format!("function={function} expr={expr} option={value}"),
            ));
        }
        if !seen_options.insert(value) {
            return Err(MirExternNativeEnvelopeError::new(
                "backend.mir.inline_asm.option.duplicate",
                format!("function={function} expr={expr} option={value}"),
            ));
        }
    }
    Ok(())
}

fn validate_asm_output_reference(
    output: &Value,
    ids: &BTreeSet<usize>,
    function: &str,
    expr: usize,
) -> Result<usize, MirExternNativeEnvelopeError> {
    if output
        .get("constraint")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .is_none()
    {
        return Err(MirExternNativeEnvelopeError::new(
            "backend.mir.inline_asm.constraint.invalid",
            format!("function={function} expr={expr}"),
        ));
    }
    let target = output
        .get("target")
        .and_then(Value::as_u64)
        .map(|id| id as usize)
        .filter(|id| ids.contains(id))
        .ok_or_else(|| {
            MirExternNativeEnvelopeError::new(
                "backend.mir.native.reference.unresolved",
                format!("function={function} expr={expr} output"),
            )
        })?;
    Ok(target)
}

fn validate_asm_output_target(
    exprs: &[Value],
    target: usize,
    function: &str,
    expr: usize,
) -> Result<(), MirExternNativeEnvelopeError> {
    let target_kind = exprs
        .iter()
        .find(|candidate| candidate.get("id").and_then(Value::as_u64) == Some(target as u64))
        .and_then(|candidate| candidate.get("kind"))
        .and_then(|kind| kind.get("kind"))
        .and_then(Value::as_str);
    if !matches!(
        target_kind,
        Some("identifier" | "field_access" | "tuple_access" | "index")
    ) {
        return Err(MirExternNativeEnvelopeError::new(
            "native.inline_asm.output_invalid",
            format!("function={function} expr={expr} output={target}"),
        ));
    }
    Ok(())
}

fn validate_asm_output_writeback(
    output: &Value,
    target: usize,
    function: &str,
    expr: usize,
) -> Result<(), MirExternNativeEnvelopeError> {
    let operand_type = output.get("operand_type");
    if operand_type.and_then(native_abi_llvm_type).is_none() {
        return Err(MirExternNativeEnvelopeError::new(
            "native.inline_asm.typed_contract_missing",
            format!("function={function} expr={expr} output={target}"),
        ));
    }
    let expected_writeback = operand_type
        .and_then(native_abi_writeback_mode)
        .ok_or_else(|| {
            MirExternNativeEnvelopeError::new(
                "native.inline_asm.typed_contract_missing",
                format!("function={function} expr={expr} output={target} writeback unsupported"),
            )
        })?;
    let actual_writeback = output
        .get("writeback")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            MirExternNativeEnvelopeError::new(
                "native.inline_asm.typed_contract_missing",
                format!("function={function} expr={expr} output={target} writeback missing"),
            )
        })?;
    if actual_writeback != expected_writeback {
        return Err(MirExternNativeEnvelopeError::new(
            "native.inline_asm.writeback_mismatch",
            format!(
                "function={function} expr={expr} output={target} expected={expected_writeback} actual={actual_writeback}"
            ),
        ));
    }
    Ok(())
}

/// Borrows only the contract values needed for one LLVM fragment.
struct NativeLlvmFragment<'a> {
    result_type: &'a str,
    template: &'a str,
    inputs: &'a [Value],
    input_types: &'a [Value],
    result_abi: &'a Value,
}

fn read_llvm_contract<'a>(
    map: &'a serde_json::Map<String, Value>,
    function: &str,
    expr: usize,
) -> Result<NativeLlvmFragment<'a>, MirExternNativeEnvelopeError> {
    let result_type = map
        .get("result_type")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| {
            MirExternNativeEnvelopeError::new(
                "backend.mir.native.result_type.missing",
                format!("function={function} expr={expr}"),
            )
        })?;
    let template = map
        .get("template")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| {
            MirExternNativeEnvelopeError::new(
                "backend.mir.native.template.missing",
                format!("function={function} expr={expr}"),
            )
        })?;
    let inputs = required_native_array(map, "inputs", function, expr)?;
    let input_types = required_native_array(map, "input_types", function, expr).map_err(|_| {
        MirExternNativeEnvelopeError::new(
            "native.llvm_ir.typed_contract_missing",
            format!("function={function} expr={expr} input_types"),
        )
    })?;
    let result_abi = map.get("result_abi").ok_or_else(|| {
        MirExternNativeEnvelopeError::new(
            "native.llvm_ir.typed_contract_missing",
            format!("function={function} expr={expr} result_abi"),
        )
    })?;
    if input_types.len() != inputs.len() || native_abi_llvm_type(result_abi).is_none() {
        return Err(MirExternNativeEnvelopeError::new(
            "native.llvm_ir.typed_contract_missing",
            format!("function={function} expr={expr} typed operand arity"),
        ));
    }
    Ok(NativeLlvmFragment {
        result_type,
        template,
        inputs,
        input_types,
        result_abi,
    })
}

fn validate_llvm_input_refs(
    inputs: &[Value],
    template: &str,
    ids: &BTreeSet<usize>,
    function: &str,
    expr: usize,
) -> Result<(), MirExternNativeEnvelopeError> {
    for input in inputs {
        let Some(input_id) = input.as_u64().map(|id| id as usize) else {
            return Err(MirExternNativeEnvelopeError::new(
                "backend.mir.native.field.missing",
                format!("function={function} expr={expr} inputs"),
            ));
        };
        if !ids.contains(&input_id) {
            return Err(MirExternNativeEnvelopeError::new(
                "backend.mir.native.reference.unresolved",
                format!("function={function} expr={expr} input={input_id}"),
            ));
        }
    }
    for placeholder in llvm_placeholder_indices(template) {
        if placeholder >= inputs.len() {
            return Err(MirExternNativeEnvelopeError::new(
                "backend.mir.llvm_ir.placeholder.invalid",
                format!("function={function} expr={expr} placeholder={placeholder}"),
            ));
        }
    }
    Ok(())
}

fn validate_llvm_operand_types(
    input_types: &[Value],
    template: &str,
    function: &str,
    expr: usize,
) -> Result<(), MirExternNativeEnvelopeError> {
    let placeholder_types = llvm_placeholder_types(template);
    for (index, actual) in input_types.iter().enumerate() {
        if let Some(expected) = placeholder_types.get(&index) {
            let Some(actual) = native_abi_llvm_type(actual) else {
                return Err(MirExternNativeEnvelopeError::new(
                    "native.llvm_ir.typed_contract_missing",
                    format!("function={function} expr={expr} input={index}"),
                ));
            };
            if actual != *expected {
                return Err(MirExternNativeEnvelopeError::new(
                    "native.llvm_ir.operand_type_mismatch",
                    format!(
                        "function={function} expr={expr} input={index} expected={expected} actual={actual}"
                    ),
                ));
            }
        }
    }
    Ok(())
}

fn validate_llvm_result(
    result_type: &str,
    result_abi: &Value,
    template: &str,
    function: &str,
    expr: usize,
) -> Result<(), MirExternNativeEnvelopeError> {
    if let Some(expected) = llvm_instruction_result_type(template) {
        let actual = native_abi_llvm_type(result_abi).expect("validated above");
        if actual != expected {
            return Err(MirExternNativeEnvelopeError::new(
                "native.llvm_ir.result_type_mismatch",
                format!("function={function} expr={expr} expected={expected} actual={actual}"),
            ));
        }
    }
    if !matches!(
        result_type.trim().to_ascii_lowercase().as_str(),
        "void" | "unit"
    ) && !template
        .lines()
        .any(|line| line.trim_start().starts_with('%') && line.contains('='))
    {
        return Err(MirExternNativeEnvelopeError::new(
            "backend.mir.llvm_ir.result.missing",
            format!("function={function} expr={expr}"),
        ));
    }
    Ok(())
}

fn validate_fragment_directives(
    trimmed: &str,
    function: &str,
    expr: usize,
) -> Result<(), MirExternNativeEnvelopeError> {
    if trimmed.starts_with('@')
        || trimmed.starts_with('!')
        || [
            "target ",
            "source_filename",
            "declare ",
            "define ",
            "attributes ",
            "module asm",
        ]
        .iter()
        .any(|prefix| trimmed.starts_with(prefix))
    {
        return Err(MirExternNativeEnvelopeError::new(
            "native.llvm_ir.module_directive_forbidden",
            format!("function={function} expr={expr}"),
        ));
    }
    if llvm_contains_unquoted(trimmed, '@') || llvm_contains_unquoted(trimmed, '!') {
        return Err(MirExternNativeEnvelopeError::new(
            "native.llvm_ir.symbol_escape_forbidden",
            format!("function={function} expr={expr}"),
        ));
    }
    Ok(())
}

fn validate_fragment_ssa(
    trimmed: &str,
    definitions: &mut BTreeSet<String>,
    allowed_opcodes: &[&str],
    function: &str,
    expr: usize,
) -> Result<(), MirExternNativeEnvelopeError> {
    let Some((lhs, rhs)) = trimmed.split_once('=') else {
        return Err(MirExternNativeEnvelopeError::new(
            "native.llvm_ir.control_flow_forbidden",
            format!("function={function} expr={expr}"),
        ));
    };
    let Some(definition) = llvm_ssa_tokens(lhs).into_iter().next() else {
        return Err(MirExternNativeEnvelopeError::new(
            "native.llvm_ir.ssa_definition_invalid",
            format!("function={function} expr={expr}"),
        ));
    };
    if definitions.contains(&definition) {
        return Err(MirExternNativeEnvelopeError::new(
            "native.llvm_ir.ssa_definition_duplicate",
            format!("function={function} expr={expr} ssa={definition}"),
        ));
    }
    let opcode = rhs.split_whitespace().next().unwrap_or_default();
    if !allowed_opcodes.contains(&opcode) {
        return Err(MirExternNativeEnvelopeError::new(
            "native.llvm_ir.opcode_unsupported",
            format!("function={function} expr={expr} opcode={opcode}"),
        ));
    }
    for used in llvm_ssa_tokens(rhs) {
        if !definitions.contains(&used) {
            return Err(MirExternNativeEnvelopeError::new(
                "native.llvm_ir.ssa_undefined",
                format!("function={function} expr={expr} ssa={used}"),
            ));
        }
    }
    definitions.insert(definition);
    Ok(())
}
