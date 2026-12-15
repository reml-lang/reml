//! Checks active pattern and match shapes, references, and consistency with their lowering plans.
use super::MirPatternEnvelopeError;
use serde_json::Value;
use std::collections::BTreeSet;

pub(super) fn validate_pattern_match_envelopes(
    root: &Value,
) -> Result<(), MirPatternEnvelopeError> {
    for active in root
        .get("active_patterns")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        validate_active_entry(active)?;
    }
    for function in root
        .get("functions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let name = function
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("<unknown>");
        if let Some(exprs) = function.get("exprs").and_then(Value::as_array) {
            let ids = expr_ids(exprs);
            validate_owner_matches(name, exprs, &ids)?;
        }
    }
    Ok(())
}

fn expr_ids(exprs: &[Value]) -> BTreeSet<usize> {
    exprs
        .iter()
        .filter_map(|expr| expr.get("id").and_then(Value::as_u64).map(|id| id as usize))
        .collect()
}

fn validate_owner_matches(
    owner: &str,
    exprs: &[Value],
    ids: &BTreeSet<usize>,
) -> Result<(), MirPatternEnvelopeError> {
    for expr in exprs {
        let Some(kind) = expr.get("kind") else {
            continue;
        };
        if kind.get("kind").and_then(Value::as_str) != Some("match") {
            continue;
        }
        let arms = read_match_arms(kind, ids, owner)?;
        validate_match_arms(arms, ids, owner)?;
        validate_lowering(kind.get("lowering"), arms, owner)?;
    }
    Ok(())
}

fn validate_lowering(
    lowering: Option<&Value>,
    arms: &[Value],
    owner: &str,
) -> Result<(), MirPatternEnvelopeError> {
    let lowering_arms = read_lowering_arms(lowering, arms, owner)?;
    for (semantic, derived) in arms.iter().zip(lowering_arms) {
        let has_guard = semantic.get("guard").is_some();
        if derived
            .get("has_guard")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            != has_guard
            || derived.get("alias") != semantic.get("alias")
        {
            return Err(MirPatternEnvelopeError::new(
                "backend.mir.match.lowering.inconsistent",
                format!("owner={owner}"),
            ));
        }
    }
    Ok(())
}

fn validate_pattern(pattern: &Value, owner: &str) -> Result<(), MirPatternEnvelopeError> {
    if pattern.get("span").is_none() {
        return Err(MirPatternEnvelopeError::new(
            "backend.mir.pattern.span.missing",
            format!("owner={owner}"),
        ));
    }
    let kind = pattern
        .get("kind")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            MirPatternEnvelopeError::new(
                "backend.mir.pattern.kind.unsupported",
                format!("owner={owner}"),
            )
        })?;
    if kind.get("kind").is_some_and(Value::is_object) {
        return validate_active_call(kind, owner);
    }
    let label = kind.get("kind").and_then(Value::as_str).ok_or_else(|| {
        MirPatternEnvelopeError::new(
            "backend.mir.pattern.kind.unsupported",
            format!("owner={owner}"),
        )
    })?;
    let required = required_pattern_fields(label, owner)?;
    if required.iter().any(|field| kind.get(*field).is_none()) {
        return Err(MirPatternEnvelopeError::new(
            "backend.mir.pattern.field.missing",
            format!("owner={owner} kind={label}"),
        ));
    }
    let children = pattern_children(kind, label);
    for child in children.into_iter().flatten() {
        if let Some(array) = child.as_array() {
            for item in array {
                validate_pattern(item, owner)?;
            }
        } else if !child.is_null() {
            validate_pattern(child, owner)?;
        }
    }
    Ok(())
}

fn validate_active_call(
    kind: &serde_json::Map<String, Value>,
    owner: &str,
) -> Result<(), MirPatternEnvelopeError> {
    let active_kind = kind
        .get("kind")
        .and_then(|value| value.get("kind"))
        .and_then(Value::as_str)
        .ok_or_else(|| {
            MirPatternEnvelopeError::new(
                "backend.mir.pattern.active_kind.unsupported",
                format!("owner={owner}"),
            )
        })?;
    if !matches!(active_kind, "partial" | "total") {
        return Err(MirPatternEnvelopeError::new(
            "backend.mir.pattern.active_kind.unsupported",
            format!("owner={owner} kind={active_kind}"),
        ));
    }
    let miss = kind.get("miss_target").and_then(Value::as_str);
    if miss.is_some_and(|label| label != "next_arm") {
        return Err(MirPatternEnvelopeError::new(
            "backend.mir.pattern.jump_target.unsupported",
            format!("owner={owner}"),
        ));
    }
    if !matches!(
        (active_kind, miss),
        ("partial", Some("next_arm")) | ("total", None)
    ) {
        return Err(MirPatternEnvelopeError::new(
            "backend.mir.pattern.active_invariant.invalid",
            format!("owner={owner}"),
        ));
    }
    if let Some(argument) = kind.get("argument") {
        validate_pattern(argument, owner)?;
    }
    Ok(())
}

fn validate_active_entry(active: &Value) -> Result<(), MirPatternEnvelopeError> {
    let name = active
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("<unknown>");
    let kind = read_active_kind(active, name)?;
    let carrier = read_active_carrier(active, name)?;
    validate_active_invariant(active, name, kind, carrier)?;
    validate_active_body(active, name)?;
    Ok(())
}

fn read_active_kind<'a>(active: &'a Value, name: &str) -> Result<&'a str, MirPatternEnvelopeError> {
    let kind = active
        .get("kind")
        .and_then(|value| value.get("kind"))
        .and_then(Value::as_str)
        .ok_or_else(|| {
            MirPatternEnvelopeError::new(
                "backend.mir.active_pattern.kind.unsupported",
                format!("active_pattern={name}"),
            )
        })?;
    if !matches!(kind, "partial" | "total") {
        return Err(MirPatternEnvelopeError::new(
            "backend.mir.active_pattern.kind.unsupported",
            format!("active_pattern={name} kind={kind}"),
        ));
    }
    Ok(kind)
}

fn read_active_carrier<'a>(
    active: &'a Value,
    name: &str,
) -> Result<&'a str, MirPatternEnvelopeError> {
    let carrier = active
        .get("return_carrier")
        .and_then(|value| value.get("carrier"))
        .and_then(Value::as_str)
        .ok_or_else(|| {
            MirPatternEnvelopeError::new(
                "backend.mir.active_pattern.return_carrier.unsupported",
                format!("active_pattern={name}"),
            )
        })?;
    if !matches!(carrier, "option_like" | "value") {
        return Err(MirPatternEnvelopeError::new(
            "backend.mir.active_pattern.return_carrier.unsupported",
            format!("active_pattern={name} carrier={carrier}"),
        ));
    }
    Ok(carrier)
}

fn validate_active_invariant(
    active: &Value,
    name: &str,
    kind: &str,
    carrier: &str,
) -> Result<(), MirPatternEnvelopeError> {
    let has_miss_path = active
        .get("has_miss_path")
        .and_then(Value::as_bool)
        .ok_or_else(|| {
            MirPatternEnvelopeError::new(
                "backend.mir.active_pattern.invariant.invalid",
                format!("active_pattern={name}"),
            )
        })?;
    if !matches!(
        (kind, carrier, has_miss_path),
        ("partial", "option_like", true) | ("total", "value", false)
    ) {
        return Err(MirPatternEnvelopeError::new(
            "backend.mir.active_pattern.invariant.invalid",
            format!("active_pattern={name}"),
        ));
    }
    Ok(())
}

fn validate_active_body(active: &Value, name: &str) -> Result<(), MirPatternEnvelopeError> {
    let body = active.get("body").and_then(Value::as_u64).ok_or_else(|| {
        MirPatternEnvelopeError::new(
            "backend.mir.active_pattern.body.missing",
            format!("active_pattern={name}"),
        )
    })? as usize;
    let exprs = active
        .get("exprs")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            MirPatternEnvelopeError::new(
                "backend.mir.active_pattern.exprs.missing",
                format!("active_pattern={name}"),
            )
        })?;
    let ids = expr_ids(exprs);
    if !ids.contains(&body) {
        return Err(MirPatternEnvelopeError::new(
            "backend.mir.active_pattern.body.unresolved",
            format!("active_pattern={name} body={body}"),
        ));
    }
    validate_owner_matches(name, exprs, &ids)?;
    Ok(())
}

fn required_pattern_fields(
    label: &str,
    owner: &str,
) -> Result<&'static [&'static str], MirPatternEnvelopeError> {
    let required = match label {
        "wildcard" => &[][..],
        "var" => &["name"],
        "literal" => &["value"],
        "tuple" => &["elements"],
        "record" => &["fields", "has_rest"],
        "constructor" => &["name", "args"],
        "binding" => &["name", "pattern", "via_at"],
        "or" => &["variants"],
        "slice" => &["head", "tail"],
        "range" => &["inclusive"],
        "regex" => &["pattern"],
        _ => {
            return Err(MirPatternEnvelopeError::new(
                "backend.mir.pattern.kind.unsupported",
                format!("owner={owner} kind={label}"),
            ))
        }
    };
    Ok(required)
}

fn pattern_children<'a>(
    kind: &'a serde_json::Map<String, Value>,
    label: &str,
) -> Vec<Option<&'a Value>> {
    match label {
        "tuple" => vec![kind.get("elements")],
        "constructor" => vec![kind.get("args")],
        "or" => vec![kind.get("variants")],
        "record" => kind
            .get("fields")
            .and_then(Value::as_array)
            .map(|fields| fields.iter().map(|field| field.get("value")).collect())
            .unwrap_or_default(),
        "binding" => vec![kind.get("pattern")],
        "slice" => vec![kind.get("head"), kind.get("tail")],
        "range" => vec![kind.get("start"), kind.get("end")],
        _ => Vec::new(),
    }
}

fn read_match_arms<'a>(
    kind: &'a Value,
    ids: &BTreeSet<usize>,
    owner: &str,
) -> Result<&'a [Value], MirPatternEnvelopeError> {
    let target = kind.get("target").and_then(Value::as_u64).ok_or_else(|| {
        MirPatternEnvelopeError::new("backend.mir.match.target.missing", format!("owner={owner}"))
    })? as usize;
    if !ids.contains(&target) {
        return Err(MirPatternEnvelopeError::new(
            "backend.mir.match.reference.unresolved",
            format!("owner={owner} target={target}"),
        ));
    }
    let arms = kind.get("arms").and_then(Value::as_array).ok_or_else(|| {
        MirPatternEnvelopeError::new("backend.mir.match.arms.missing", format!("owner={owner}"))
    })?;
    if arms.is_empty() {
        return Err(MirPatternEnvelopeError::new(
            "backend.mir.match.arms.empty",
            format!("owner={owner}"),
        ));
    }
    Ok(arms)
}

fn validate_match_arms(
    arms: &[Value],
    ids: &BTreeSet<usize>,
    owner: &str,
) -> Result<(), MirPatternEnvelopeError> {
    for arm in arms {
        validate_pattern(arm.get("pattern").unwrap_or(&Value::Null), owner)?;
        for field in ["body", "guard"] {
            if let Some(reference) = arm.get(field).and_then(Value::as_u64).map(|id| id as usize) {
                if !ids.contains(&reference) {
                    return Err(MirPatternEnvelopeError::new(
                        "backend.mir.match.reference.unresolved",
                        format!("owner={owner} {field}={reference}"),
                    ));
                }
            } else if field == "body" {
                return Err(MirPatternEnvelopeError::new(
                    "backend.mir.match.reference.unresolved",
                    format!("owner={owner} body=missing"),
                ));
            }
        }
    }
    Ok(())
}

fn read_lowering_arms<'a>(
    lowering: Option<&'a Value>,
    arms: &[Value],
    owner: &str,
) -> Result<&'a [Value], MirPatternEnvelopeError> {
    let lowering = lowering.ok_or_else(|| {
        MirPatternEnvelopeError::new(
            "backend.mir.match.lowering.missing",
            format!("owner={owner}"),
        )
    })?;
    for required in ["owner", "span", "target_type"] {
        if lowering.get(required).is_none() {
            return Err(MirPatternEnvelopeError::new(
                "backend.mir.match.lowering.inconsistent",
                format!("owner={owner} missing={required}"),
            ));
        }
    }
    let count = lowering
        .get("arm_count")
        .and_then(Value::as_u64)
        .map(|v| v as usize);
    let lowering_arms = lowering.get("arms").and_then(Value::as_array);
    if count != Some(arms.len()) || lowering_arms.map(Vec::len) != Some(arms.len()) {
        return Err(MirPatternEnvelopeError::new(
            "backend.mir.match.lowering.inconsistent",
            format!("owner={owner}"),
        ));
    }
    Ok(lowering_arms.unwrap())
}
