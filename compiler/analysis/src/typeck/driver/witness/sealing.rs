//! Walks proof carriers and seals them in canonical form. Traversal and digest construction are separate.
use crate::semantics::typed;
use reml_analysis_model::canonical_json::canonical_json_sha256;
use serde::Serialize;
use serde_json::Value;

pub(in crate::typeck::driver) fn seal_match_coverage_witnesses(
    module: &mut typed::TypedModule,
) -> Result<(), String> {
    for function in &mut module.functions {
        seal_match_coverage_in_expr(
            &mut function.body,
            &function.definition.def_id,
            &mut ProofSealOrdinals::default(),
        )?;
    }
    for test in &mut module.tests {
        seal_match_coverage_in_expr(
            &mut test.body,
            &test.identifier,
            &mut ProofSealOrdinals::default(),
        )?;
    }
    for active in &mut module.active_patterns {
        seal_match_coverage_in_expr(
            &mut active.body,
            &format!("active::{}", active.name),
            &mut ProofSealOrdinals::default(),
        )?;
    }
    for binding in &mut module.module_bindings {
        seal_match_coverage_in_expr(
            &mut binding.value,
            &format!("module_binding::{}", binding.name),
            &mut ProofSealOrdinals::default(),
        )?;
    }
    Ok(())
}

#[derive(Default)]
struct ProofSealOrdinals {
    matches: usize,
    loops: usize,
}

fn seal_match_coverage_in_expr(
    expression: &mut typed::TypedExpr,
    owner: &str,
    ordinal: &mut ProofSealOrdinals,
) -> Result<(), String> {
    match &mut expression.kind {
        typed::TypedExprKind::Record { fields, .. } => {
            for (_, value) in fields {
                seal_match_coverage_in_expr(value, owner, ordinal)?;
            }
        }
        typed::TypedExprKind::Tuple { elements } | typed::TypedExprKind::Array { elements } => {
            for element in elements {
                seal_match_coverage_in_expr(element, owner, ordinal)?;
            }
        }
        typed::TypedExprKind::ArrayRepeat { value, .. } => {
            seal_match_coverage_in_expr(value, owner, ordinal)?;
        }
        typed::TypedExprKind::Match {
            target,
            arms,
            coverage,
        } => {
            seal_match_coverage(coverage, owner, ordinal)?;
            seal_match_coverage_in_expr(target, owner, ordinal)?;
            for arm in arms {
                if let Some(guard) = &mut arm.guard {
                    seal_match_coverage_in_expr(guard, owner, ordinal)?;
                }
                seal_match_coverage_in_expr(&mut arm.body, owner, ordinal)?;
            }
        }
        typed::TypedExprKind::Call { callee, args, .. } => {
            seal_match_coverage_in_expr(callee, owner, ordinal)?;
            for argument in args {
                seal_match_coverage_in_expr(argument, owner, ordinal)?;
            }
        }
        typed::TypedExprKind::InterpolatedString { segments } => {
            for segment in segments {
                let typed::TypedInterpolatedStringSegment::Expr { expr } = segment else {
                    continue;
                };
                seal_match_coverage_in_expr(expr, owner, ordinal)?;
            }
        }
        typed::TypedExprKind::AsCast { expr, .. }
        | typed::TypedExprKind::FunctionAddress { function: expr }
        | typed::TypedExprKind::Propagate { expr }
        | typed::TypedExprKind::Yield { expr }
        | typed::TypedExprKind::Spawn { expr }
        | typed::TypedExprKind::Join { expr }
        | typed::TypedExprKind::TaskOp { argument: Some(expr), .. } => {
            seal_match_coverage_in_expr(expr, owner, ordinal)?;
        }
        typed::TypedExprKind::FormatCall { args, .. }
        | typed::TypedExprKind::LlvmIr { inputs: args, .. } => {
            for argument in args {
                seal_match_coverage_in_expr(argument, owner, ordinal)?;
            }
        }
        typed::TypedExprKind::Lambda { body, .. }
        | typed::TypedExprKind::EffectBlock { body, .. }
        | typed::TypedExprKind::TaskBody { body, .. }
        | typed::TypedExprKind::Unsafe { body } => {
            seal_match_coverage_in_expr(body, owner, ordinal)?;
        }
        typed::TypedExprKind::Rec { target, .. }
        | typed::TypedExprKind::FieldAccess { target, .. }
        | typed::TypedExprKind::TupleAccess { target, .. } => {
            seal_match_coverage_in_expr(target, owner, ordinal)?;
        }
        typed::TypedExprKind::Block {
            statements,
            tail,
            defers,
            ..
        } => {
            for statement in statements {
                seal_match_coverage_in_stmt(statement, owner, ordinal)?;
            }
            if let Some(tail) = tail {
                seal_match_coverage_in_expr(tail, owner, ordinal)?;
            }
            for defer in defers {
                seal_match_coverage_in_expr(defer, owner, ordinal)?;
            }
        }
        typed::TypedExprKind::Return { value }
        | typed::TypedExprKind::LoopControl { value, .. } => {
            if let Some(value) = value {
                seal_match_coverage_in_expr(value, owner, ordinal)?;
            }
        }
        typed::TypedExprKind::Binary { left, right, .. } => {
            seal_match_coverage_in_expr(left, owner, ordinal)?;
            seal_match_coverage_in_expr(right, owner, ordinal)?;
        }
        typed::TypedExprKind::Index { target, index } => {
            seal_match_coverage_in_expr(target, owner, ordinal)?;
            seal_match_coverage_in_expr(index, owner, ordinal)?;
        }
        typed::TypedExprKind::IfElse {
            condition,
            then_branch,
            else_branch,
        } => {
            seal_match_coverage_in_expr(condition, owner, ordinal)?;
            seal_match_coverage_in_expr(then_branch, owner, ordinal)?;
            seal_match_coverage_in_expr(else_branch, owner, ordinal)?;
        }
        typed::TypedExprKind::While {
            condition, body, ..
        } => {
            ordinal.loops += 1;
            seal_match_coverage_in_expr(condition, owner, ordinal)?;
            seal_match_coverage_in_expr(body, owner, ordinal)?;
        }
        typed::TypedExprKind::Loop { body } => {
            ordinal.loops += 1;
            seal_match_coverage_in_expr(body, owner, ordinal)?;
        }
        typed::TypedExprKind::For {
            pattern,
            iterator,
            body,
            witness,
            ..
        } => {
            if let Some(witness) = witness {
                begin_for_witness(iterator, witness, owner, ordinal)?;
            } else {
                ordinal.loops += 1;
            }
            seal_match_coverage_in_expr(iterator, owner, ordinal)?;
            seal_match_coverage_in_expr(body, owner, ordinal)?;
            if let Some(witness) = witness {
                finish_for_witness(pattern, witness)?;
            }
        }
        typed::TypedExprKind::PerformCall { call } => {
            seal_match_coverage_in_expr(&mut call.argument, owner, ordinal)?;
        }
        typed::TypedExprKind::Resume { value } => {
            seal_match_coverage_in_expr(value, owner, ordinal)?;
        }
        typed::TypedExprKind::Handle { target, handler } => {
            seal_match_coverage_in_expr(target, owner, ordinal)?;
            for entry in &mut handler.entries {
                match entry {
                    typed::TypedHandlerEntry::Operation { body, .. }
                    | typed::TypedHandlerEntry::Return { body, .. } => {
                        seal_match_coverage_in_expr(body, owner, ordinal)?;
                    }
                }
            }
        }
        typed::TypedExprKind::Asm {
            outputs, inputs, ..
        } => {
            for output in outputs {
                seal_match_coverage_in_expr(&mut output.target, owner, ordinal)?;
            }
            for input in inputs {
                seal_match_coverage_in_expr(&mut input.expr, owner, ordinal)?;
            }
        }
        typed::TypedExprKind::Literal(_)
        | typed::TypedExprKind::Identifier { .. }
        | typed::TypedExprKind::ExternAddress { .. }
        | typed::TypedExprKind::TaskOp { argument: None, .. }
        | typed::TypedExprKind::Unknown => {}
    }
    Ok(())
}

fn seal_match_coverage_in_stmt(
    statement: &mut typed::TypedStmt,
    owner: &str,
    ordinal: &mut ProofSealOrdinals,
) -> Result<(), String> {
    match &mut statement.kind {
        typed::TypedStmtKind::Let { value, .. } | typed::TypedStmtKind::Var { value, .. } => {
            seal_match_coverage_in_expr(value, owner, ordinal)
        }
        typed::TypedStmtKind::Expr { expr } | typed::TypedStmtKind::Defer { expr } => {
            seal_match_coverage_in_expr(expr, owner, ordinal)
        }
        typed::TypedStmtKind::Assign { target, value, .. } => {
            seal_match_coverage_in_expr(target, owner, ordinal)?;
            seal_match_coverage_in_expr(value, owner, ordinal)
        }
        typed::TypedStmtKind::Expect { condition }
        | typed::TypedStmtKind::Require { condition } => {
            seal_match_coverage_in_expr(condition, owner, ordinal)
        }
    }
}

fn proof_semantic_json<T: Serialize>(value: &T) -> Result<Value, String> {
    fn remove_source_locations(value: &mut Value) {
        match value {
            Value::Object(object) => {
                object.remove("span");
                for value in object.values_mut() {
                    remove_source_locations(value);
                }
            }
            Value::Array(values) => {
                for value in values {
                    remove_source_locations(value);
                }
            }
            _ => {}
        }
    }

    let mut value = serde_json::to_value(value).map_err(|error| error.to_string())?;
    remove_source_locations(&mut value);
    Ok(value)
}

fn seal_match_coverage(
    coverage: &mut typed::TypedMatchCoverage,
    owner: &str,
    ordinal: &mut ProofSealOrdinals,
) -> Result<(), String> {
    let current = ordinal.matches;
    ordinal.matches += 1;
    coverage.schema = "reml.match-coverage/1".into();
    coverage.match_id = format!("{owner}#match:{current}");
    coverage.coverage_sha256 = canonical_json_sha256(&(
        &coverage.schema,
        &coverage.match_id,
        &coverage.domain,
        &coverage.nominal_identity,
        &coverage.constructors,
        &coverage.arms,
        coverage.exhaustive,
        &coverage.missing_constructors,
        &coverage.unreachable_arm_indices,
    ))
    .map_err(|error| error.to_string())?;

    Ok(())
}

fn begin_for_witness(
    iterator: &typed::TypedExpr,
    witness: &mut typed::TypedFiniteForWitness,
    owner: &str,
    ordinal: &mut ProofSealOrdinals,
) -> Result<(), String> {
    let current = ordinal.loops;
    ordinal.loops += 1;
    witness.schema = "reml.finite-for-witness/2".into();
    let header_sha256 = canonical_json_sha256(&proof_semantic_json(iterator)?)
        .map_err(|error| error.to_string())?;
    witness.loop_id = format!("{owner}#for:{current}:{header_sha256}");

    Ok(())
}

fn finish_for_witness(
    pattern: &typed::TypedPattern,
    witness: &mut typed::TypedFiniteForWitness,
) -> Result<(), String> {
    witness.witness_sha256 = canonical_json_sha256(&(
        &witness.schema,
        &witness.loop_id,
        &witness.source_kind,
        &witness.progress_model,
        &witness.element_type,
        proof_semantic_json(pattern)?,
    ))
    .map_err(|error| error.to_string())?;
    Ok(())
}
