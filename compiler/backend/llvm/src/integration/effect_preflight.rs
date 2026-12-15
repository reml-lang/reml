//! Checks effect and handler shapes, references, and resume ownership while preserving expression order and the existing acceptance rules.
use super::{valid_span, MirEffectHandlerEnvelopeError};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};

pub(super) fn validate_effect_handler_envelopes(
    root: &Value,
) -> Result<(), MirEffectHandlerEnvelopeError> {
    for function in root
        .get("functions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        validate_function_effects(function)?;
    }
    Ok(())
}

fn require_effect_ref(
    map: &serde_json::Map<String, Value>,
    field: &str,
    ids: &BTreeSet<usize>,
    code: &'static str,
    function: &str,
    expr: usize,
) -> Result<(), MirEffectHandlerEnvelopeError> {
    let valid = map
        .get(field)
        .and_then(Value::as_u64)
        .map(|id| ids.contains(&(id as usize)))
        .unwrap_or(false);
    if valid {
        Ok(())
    } else {
        Err(MirEffectHandlerEnvelopeError::new(
            code,
            format!("function={function} expr={expr} field={field}"),
        ))
    }
}

fn collect_reachable_resumes(
    id: usize,
    by_id: &HashMap<usize, &Value>,
    visited: &mut BTreeSet<usize>,
    resumes: &BTreeSet<usize>,
    owners: &mut HashMap<usize, usize>,
) {
    if !visited.insert(id) {
        return;
    }
    if resumes.contains(&id) {
        *owners.entry(id).or_insert(0) += 1;
    }
    let Some(kind) = by_id.get(&id).and_then(|expr| expr.get("kind")) else {
        return;
    };
    for field in [
        "expr",
        "callee",
        "target",
        "index",
        "condition",
        "then_branch",
        "else_branch",
        "left",
        "right",
        "value",
        "body",
        "tail",
    ] {
        if let Some(child) = kind.get(field).and_then(Value::as_u64) {
            collect_reachable_resumes(child as usize, by_id, visited, resumes, owners);
        }
    }
    for field in ["args", "defers", "defer_lifo", "inputs"] {
        for child in kind
            .get(field)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
        {
            collect_reachable_resumes(child as usize, by_id, visited, resumes, owners);
        }
    }
    for stmt in kind
        .get("statements")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(stmt_kind) = stmt.get("kind") {
            for field in ["value", "expr", "target"] {
                if let Some(child) = stmt_kind.get(field).and_then(Value::as_u64) {
                    collect_reachable_resumes(child as usize, by_id, visited, resumes, owners);
                }
            }
        }
    }
    for arm in kind
        .get("arms")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        for field in ["guard", "body"] {
            if let Some(child) = arm.get(field).and_then(Value::as_u64) {
                collect_reachable_resumes(child as usize, by_id, visited, resumes, owners);
            }
        }
    }
}

fn validate_function_effects(function: &Value) -> Result<(), MirEffectHandlerEnvelopeError> {
    let function_name = function
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("<unknown>");
    let Some(exprs) = function.get("exprs").and_then(Value::as_array) else {
        return Ok(());
    };
    let ids = exprs
        .iter()
        .filter_map(|expr| expr.get("id").and_then(Value::as_u64).map(|id| id as usize))
        .collect::<BTreeSet<_>>();
    let by_id = exprs
        .iter()
        .filter_map(|expr| Some((expr.get("id")?.as_u64()? as usize, expr)))
        .collect::<HashMap<_, _>>();
    let mut resume_ids = BTreeSet::new();
    let mut handler_roots = Vec::new();
    for expr in exprs {
        let expr_id = expr.get("id").and_then(Value::as_u64).unwrap_or(u64::MAX) as usize;
        let kind = expr.get("kind").and_then(Value::as_object).ok_or_else(|| {
            MirEffectHandlerEnvelopeError::new(
                "backend.mir.effect_expression.kind.unsupported",
                format!("function={function_name} expr={expr_id}"),
            )
        })?;
        match kind.get("kind").and_then(Value::as_str) {
            Some("perform_call") => {
                validate_perform(kind, &ids, function_name, expr_id)?;
            }
            Some("effect_block") => require_effect_ref(
                kind,
                "body",
                &ids,
                "backend.mir.effect.reference.unresolved",
                function_name,
                expr_id,
            )?,
            Some("resume") => {
                validate_resume(kind, &ids, function_name, expr_id)?;
                resume_ids.insert(expr_id);
            }
            Some("handle") => {
                validate_handle(kind, &ids, function_name, expr_id, &mut handler_roots)?;
            }
            _ => {}
        }
    }
    validate_resume_owners(function, function_name, &by_id, resume_ids, handler_roots)
}

fn validate_perform(
    kind: &serde_json::Map<String, Value>,
    ids: &BTreeSet<usize>,
    function_name: &str,
    expr_id: usize,
) -> Result<(), MirEffectHandlerEnvelopeError> {
    let call = kind.get("call").and_then(Value::as_object).ok_or_else(|| {
        MirEffectHandlerEnvelopeError::new(
            "backend.mir.effect.identifier.invalid",
            format!("function={function_name} expr={expr_id}"),
        )
    })?;
    let effect = call
        .get("effect")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            MirEffectHandlerEnvelopeError::new(
                "backend.mir.effect.identifier.invalid",
                format!("function={function_name} expr={expr_id}"),
            )
        })?;
    if effect
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .is_none()
        || !valid_span(effect.get("span"))
    {
        return Err(MirEffectHandlerEnvelopeError::new(
            "backend.mir.effect.identifier.invalid",
            format!("function={function_name} expr={expr_id}"),
        ));
    }
    require_effect_ref(
        call,
        "argument",
        ids,
        "backend.mir.effect.reference.unresolved",
        function_name,
        expr_id,
    )?;
    Ok(())
}

fn validate_resume(
    kind: &serde_json::Map<String, Value>,
    ids: &BTreeSet<usize>,
    function_name: &str,
    expr_id: usize,
) -> Result<(), MirEffectHandlerEnvelopeError> {
    if kind.get("value").is_none() {
        return Err(MirEffectHandlerEnvelopeError::new(
            "backend.mir.resume.value.missing",
            format!("function={function_name} expr={expr_id}"),
        ));
    }
    require_effect_ref(
        kind,
        "value",
        ids,
        "backend.mir.resume.reference.unresolved",
        function_name,
        expr_id,
    )?;
    Ok(())
}

fn validate_handle(
    kind: &serde_json::Map<String, Value>,
    ids: &BTreeSet<usize>,
    function_name: &str,
    expr_id: usize,
    handler_roots: &mut Vec<usize>,
) -> Result<(), MirEffectHandlerEnvelopeError> {
    let entries = read_handler_entries(kind, ids, function_name, expr_id)?;
    let mut operations = BTreeSet::new();
    let mut saw_return = false;
    for entry in entries {
        let (entry_kind, body) = read_handler_entry(entry, ids, function_name, expr_id)?;
        match entry_kind {
            "operation" => {
                validate_operation_entry(entry, &mut operations, function_name, expr_id)?
            }
            "return" => validate_return_entry(entry, &mut saw_return, function_name, expr_id)?,
            _ => {
                return Err(MirEffectHandlerEnvelopeError::new(
                    "backend.mir.handler.entry.kind.unsupported",
                    format!("function={function_name} expr={expr_id} kind={entry_kind}"),
                ))
            }
        }
        handler_roots.push(body);
    }
    Ok(())
}

fn validate_resume_owners(
    function: &Value,
    function_name: &str,
    by_id: &HashMap<usize, &Value>,
    resume_ids: BTreeSet<usize>,
    handler_roots: Vec<usize>,
) -> Result<(), MirEffectHandlerEnvelopeError> {
    let mut owners: HashMap<usize, usize> = HashMap::new();
    for root_id in handler_roots {
        let mut visited = BTreeSet::new();
        collect_reachable_resumes(root_id, by_id, &mut visited, &resume_ids, &mut owners);
    }
    let mut live_from_function = BTreeSet::new();
    let mut ignored_owners = HashMap::new();
    if let Some(body) = function.get("body").and_then(Value::as_u64) {
        collect_reachable_resumes(
            body as usize,
            by_id,
            &mut live_from_function,
            &BTreeSet::new(),
            &mut ignored_owners,
        );
    }
    for resume_id in resume_ids {
        match owners.get(&resume_id).copied().unwrap_or(0) {
            0 if live_from_function.contains(&resume_id) => {
                return Err(MirEffectHandlerEnvelopeError::new(
                    "backend.mir.resume.owner.missing",
                    format!("function={function_name} expr={resume_id}"),
                ))
            }
            0 => {}
            1 => {}
            _ => {
                return Err(MirEffectHandlerEnvelopeError::new(
                    "backend.mir.resume.owner.ambiguous",
                    format!("function={function_name} expr={resume_id}"),
                ))
            }
        }
    }
    Ok(())
}

fn read_handler_entries<'a>(
    kind: &'a serde_json::Map<String, Value>,
    ids: &BTreeSet<usize>,
    function_name: &str,
    expr_id: usize,
) -> Result<&'a [Value], MirEffectHandlerEnvelopeError> {
    require_effect_ref(
        kind,
        "target",
        ids,
        "backend.mir.handler.reference.unresolved",
        function_name,
        expr_id,
    )?;
    let handler = kind
        .get("handler")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            MirEffectHandlerEnvelopeError::new(
                "backend.mir.handler.name.missing",
                format!("function={function_name} expr={expr_id}"),
            )
        })?;
    if handler
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .is_none()
    {
        return Err(MirEffectHandlerEnvelopeError::new(
            "backend.mir.handler.name.missing",
            format!("function={function_name} expr={expr_id}"),
        ));
    }
    if !valid_span(handler.get("span")) {
        return Err(MirEffectHandlerEnvelopeError::new(
            "backend.mir.handler.span.missing",
            format!("function={function_name} expr={expr_id}"),
        ));
    }
    let entries_value = handler.get("entries").ok_or_else(|| {
        MirEffectHandlerEnvelopeError::new(
            "backend.mir.handler.entries.missing",
            format!("function={function_name} expr={expr_id}"),
        )
    })?;
    let entries = entries_value.as_array().ok_or_else(|| {
        MirEffectHandlerEnvelopeError::new(
            "backend.mir.handler.entries.missing",
            format!("function={function_name} expr={expr_id}"),
        )
    })?;
    if entries.is_empty() {
        return Err(MirEffectHandlerEnvelopeError::new(
            "backend.mir.handler.entries.empty",
            format!("function={function_name} expr={expr_id}"),
        ));
    }
    Ok(entries)
}

fn read_handler_entry<'a>(
    entry: &'a Value,
    ids: &BTreeSet<usize>,
    function_name: &str,
    expr_id: usize,
) -> Result<(&'a str, usize), MirEffectHandlerEnvelopeError> {
    let entry_kind = entry.get("kind").and_then(Value::as_str).ok_or_else(|| {
        MirEffectHandlerEnvelopeError::new(
            "backend.mir.handler.entry.kind.unsupported",
            format!("function={function_name} expr={expr_id}"),
        )
    })?;
    let body = entry
        .get("body")
        .and_then(Value::as_u64)
        .map(|id| id as usize)
        .filter(|id| ids.contains(id))
        .ok_or_else(|| {
            MirEffectHandlerEnvelopeError::new(
                "backend.mir.handler.reference.unresolved",
                format!("function={function_name} expr={expr_id}"),
            )
        })?;
    if !valid_span(entry.get("span")) {
        return Err(MirEffectHandlerEnvelopeError::new(
            "backend.mir.handler.entry.field.missing",
            format!("function={function_name} expr={expr_id}"),
        ));
    }
    Ok((entry_kind, body))
}

fn validate_operation_entry<'a>(
    entry: &'a Value,
    operations: &mut BTreeSet<&'a str>,
    function_name: &str,
    expr_id: usize,
) -> Result<(), MirEffectHandlerEnvelopeError> {
    let name = entry
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| {
            MirEffectHandlerEnvelopeError::new(
                "backend.mir.handler.entry.field.missing",
                format!("function={function_name} expr={expr_id}"),
            )
        })?;
    if !operations.insert(name) {
        return Err(MirEffectHandlerEnvelopeError::new(
            "backend.mir.handler.entry.duplicate",
            format!("function={function_name} operation={name}"),
        ));
    }
    let params = entry
        .get("params")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            MirEffectHandlerEnvelopeError::new(
                "backend.mir.handler.entry.field.missing",
                format!("function={function_name} expr={expr_id}"),
            )
        })?;
    if params.iter().any(|param| {
        param.get("name").and_then(Value::as_str).is_none()
            || param.get("ty").and_then(Value::as_str).is_none()
            || !valid_span(param.get("span"))
    }) {
        return Err(MirEffectHandlerEnvelopeError::new(
            "backend.mir.handler.parameter.invalid",
            format!("function={function_name} expr={expr_id}"),
        ));
    }
    Ok(())
}

fn validate_return_entry(
    entry: &Value,
    saw_return: &mut bool,
    function_name: &str,
    expr_id: usize,
) -> Result<(), MirEffectHandlerEnvelopeError> {
    if *saw_return {
        return Err(MirEffectHandlerEnvelopeError::new(
            "backend.mir.handler.entry.duplicate",
            format!("function={function_name} return"),
        ));
    }
    *saw_return = true;
    if entry.get("value_ident").and_then(Value::as_str).is_none() {
        return Err(MirEffectHandlerEnvelopeError::new(
            "backend.mir.handler.entry.field.missing",
            format!("function={function_name} expr={expr_id}"),
        ));
    }
    Ok(())
}
