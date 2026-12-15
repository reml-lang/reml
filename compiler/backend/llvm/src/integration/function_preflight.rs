//! Checks function envelope shapes, evidence, and references in raw JSON before acceptance.
use super::MirFunctionEnvelopeError;
use reml_mir::mir_function_allocation_body_sha256;
use serde_json::Value;
use std::collections::BTreeSet;

pub(super) fn validate_function_envelopes(root: &Value) -> Result<(), MirFunctionEnvelopeError> {
    let functions = root
        .get("functions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    for function in functions {
        let name = validate_header(function)?;
        let name = validate_allocation(function, name)?;
        let name = validate_body(function, name)?;
        validate_parameters(function, name)?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct AllocationShape {
    no_alloc: bool,
    carries_summary: bool,
}

fn validate_allocation(function: &Value, name: String) -> Result<String, MirFunctionEnvelopeError> {
    let (name, shape) = validate_allocation_schema(function, name)?;
    let name = validate_no_alloc_contract(function, name, shape.no_alloc)?;
    let name = validate_allocation_digest(function, name, shape)?;
    validate_allocation_evidence(function, name)
}

fn validate_header(function: &Value) -> Result<String, MirFunctionEnvelopeError> {
    let name = function
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("<unknown>")
        .to_string();
    if function.get("calling_conv").is_some() {
        return Err(MirFunctionEnvelopeError::CallingConvUnsupported { function: name });
    }
    if function.get("return").is_some() {
        return Err(MirFunctionEnvelopeError::ReturnAliasUnsupported { function: name });
    }
    if function.get("return_type").is_none() {
        return Err(MirFunctionEnvelopeError::ReturnTypeMissing { function: name });
    }
    Ok(name)
}

fn validate_allocation_schema(
    function: &Value,
    name: String,
) -> Result<(String, AllocationShape), MirFunctionEnvelopeError> {
    let attributes = function
        .get("attributes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>();
    let no_alloc = attributes.contains(&"no_alloc");
    let allocation_schema = function
        .get("allocation_summary_schema")
        .and_then(Value::as_str);
    if let Some(schema) = allocation_schema {
        if schema != "reml.allocation-summary/1" {
            return Err(MirFunctionEnvelopeError::AllocationSchemaUnsupported {
                function: name,
                schema: schema.to_string(),
            });
        }
    }
    let carries_allocation_summary = allocation_schema.is_some()
        || function.get("allocation_summary").is_some()
        || function.get("allocation_body_sha256").is_some()
        || function.get("allocation_evidence").is_some();
    if (carries_allocation_summary || no_alloc) && allocation_schema.is_none() {
        return Err(MirFunctionEnvelopeError::AllocationSchemaMissing { function: name });
    }
    Ok((
        name,
        AllocationShape {
            no_alloc,
            carries_summary: carries_allocation_summary,
        },
    ))
}

fn validate_no_alloc_contract(
    function: &Value,
    name: String,
    no_alloc: bool,
) -> Result<String, MirFunctionEnvelopeError> {
    if no_alloc {
        let summary = function
            .get("allocation_summary")
            .and_then(Value::as_str)
            .unwrap_or("unknown");
        if summary != "no_alloc" {
            return Err(MirFunctionEnvelopeError::AllocationContractUnproven {
                function: name,
                summary: summary.to_string(),
            });
        }
    }
    Ok(name)
}

fn validate_allocation_digest(
    function: &Value,
    name: String,
    shape: AllocationShape,
) -> Result<String, MirFunctionEnvelopeError> {
    if shape.carries_summary || shape.no_alloc {
        let expected = function
            .get("allocation_body_sha256")
            .and_then(Value::as_str)
            .ok_or_else(|| MirFunctionEnvelopeError::AllocationBodyDigestMissing {
                function: name.clone(),
            })?;
        let actual = mir_function_allocation_body_sha256(function).map_err(|_| {
            MirFunctionEnvelopeError::AllocationBodyDigestMismatch {
                function: name.clone(),
            }
        })?;
        if expected != actual {
            return Err(MirFunctionEnvelopeError::AllocationBodyDigestMismatch { function: name });
        }
    }
    Ok(name)
}

fn validate_allocation_evidence(
    function: &Value,
    name: String,
) -> Result<String, MirFunctionEnvelopeError> {
    let claims_no_alloc =
        function.get("allocation_summary").and_then(Value::as_str) == Some("no_alloc");
    for evidence in function
        .get("allocation_evidence")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let schema = evidence
            .get("schema_version")
            .and_then(Value::as_str)
            .unwrap_or("<missing>");
        if schema != "reml.allocation-source/1" {
            return Err(
                MirFunctionEnvelopeError::AllocationEvidenceSchemaUnsupported {
                    function: name.clone(),
                    schema: schema.to_string(),
                },
            );
        }
        if claims_no_alloc
            && evidence.get("disposition").and_then(Value::as_str) != Some("no_alloc")
        {
            return Err(MirFunctionEnvelopeError::AllocationEvidenceMismatch { function: name });
        }
    }
    Ok(name)
}

fn validate_body(function: &Value, name: String) -> Result<String, MirFunctionEnvelopeError> {
    let body = function
        .get("body")
        .and_then(Value::as_u64)
        .ok_or_else(|| MirFunctionEnvelopeError::BodyMissing {
            function: name.clone(),
        })? as usize;
    let exprs = function
        .get("exprs")
        .and_then(Value::as_array)
        .ok_or_else(|| MirFunctionEnvelopeError::ExprsMissing {
            function: name.clone(),
        })?;
    let mut ids = BTreeSet::new();
    for expr in exprs {
        if let Some(expr_id) = expr.get("id").and_then(Value::as_u64).map(|id| id as usize) {
            if !ids.insert(expr_id) {
                return Err(MirFunctionEnvelopeError::ExprIdDuplicate {
                    function: name.clone(),
                    expr_id,
                });
            }
        }
    }
    if !ids.contains(&body) {
        return Err(MirFunctionEnvelopeError::BodyUnresolved {
            function: name.clone(),
            body,
        });
    }
    Ok(name)
}

fn validate_parameters(function: &Value, name: String) -> Result<String, MirFunctionEnvelopeError> {
    for (index, param) in function
        .get("params")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
    {
        if param.is_string() {
            return Err(MirFunctionEnvelopeError::ParameterBareUnsupported {
                function: name.clone(),
                index,
            });
        }
        if param.get("name").and_then(Value::as_str).is_none() {
            return Err(MirFunctionEnvelopeError::ParameterNameMissing {
                function: name.clone(),
                index,
            });
        }
        if param.get("span").is_none() {
            return Err(MirFunctionEnvelopeError::ParameterSpanMissing {
                function: name.clone(),
                index,
            });
        }
        if param.get("ty").and_then(Value::as_str).is_none() {
            return Err(MirFunctionEnvelopeError::ParameterTypeMissing {
                function: name.clone(),
                index,
            });
        }
    }
    Ok(name)
}
