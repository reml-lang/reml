//! Aggregates diagnostics and suppresses errors caused by other diagnostics independently of inference state.
use super::{TypecheckViolation, TypecheckViolationKind, ViolationNote};
use crate::diagnostic::ExpectedTokenCollector;
use crate::span::Span;
use std::collections::HashSet;

/// Aggregates and reduces type inference violations.
pub(in crate::typeck::driver) fn compress_typecheck_violations(
    violations: Vec<TypecheckViolation>,
) -> Vec<TypecheckViolation> {
    if violations.is_empty() {
        return violations;
    }
    let mut residual = ResidualLeakAccumulator::default();
    let mut others = Vec::new();
    let mut repeated = HashSet::new();
    for violation in violations.into_iter() {
        if matches!(violation.kind, TypecheckViolationKind::ResidualLeak) {
            residual.ingest(&violation);
        } else if (matches!(
            violation.kind,
            TypecheckViolationKind::TraitObligationMissing
                | TypecheckViolationKind::CfgExcludedName
        ) || violation.code.starts_with("comptime."))
            && !repeated.insert((violation.code, violation.span, violation.message.clone()))
        {
            continue;
        } else {
            others.push(violation);
        }
    }
    if let Some(merged) = residual.finish() {
        others.push(merged);
    }
    others
}

/// Suppresses generic type mismatches when a more specific diagnostic already identifies the cause.
///
/// A constructor arity mismatch, incompatible if branches, or an invalid `?` contract can produce
/// an `Unknown` or provisional function type so inference can continue. This can produce
/// an additional `type.mismatch` outside the original expression.
/// Limit suppression to overlapping source ranges so independent type mismatches are still reported.
pub(in crate::typeck::driver) fn suppress_causally_derived_type_mismatches(
    violations: Vec<TypecheckViolation>,
) -> Vec<TypecheckViolation> {
    let primary_spans = violations
        .iter()
        .filter(|violation| {
            matches!(
                violation.kind,
                TypecheckViolationKind::ConstructorArityMismatch
                    | TypecheckViolationKind::CfgExcludedName
                    | TypecheckViolationKind::DefaultArgumentCycle
                    | TypecheckViolationKind::ReturnConflict
                    | TypecheckViolationKind::PropagateOperandInvalid
                    | TypecheckViolationKind::PropagateOutsideBoundary
                    | TypecheckViolationKind::PropagateReturnContainerIncompatible
                    | TypecheckViolationKind::PropagateErrorTypeIncompatible
            )
        })
        .filter_map(|violation| violation.span)
        .collect::<Vec<_>>();

    violations
        .into_iter()
        .filter(|violation| {
            if !matches!(violation.kind, TypecheckViolationKind::TypeMismatch) {
                return true;
            }
            let Some(span) = violation.span else {
                return true;
            };
            !primary_spans
                .iter()
                .any(|primary| spans_overlap(*primary, span))
        })
        .collect()
}

fn spans_overlap(left: Span, right: Span) -> bool {
    left.start < right.end && right.start < left.end
}

#[derive(Default)]
struct ResidualLeakAccumulator {
    span: Option<Span>,
    tokens: ExpectedTokenCollector,
    notes: Vec<ViolationNote>,
    seen_capabilities: HashSet<String>,
    has_generic: bool,
}

impl ResidualLeakAccumulator {
    /// Aggregates residual effect violations.
    fn ingest(&mut self, violation: &TypecheckViolation) {
        if self.span.is_none() {
            self.span = violation.span;
        }
        if let Some(capability) = violation.capability.clone() {
            if self.seen_capabilities.insert(capability.clone()) {
                self.tokens.push_custom(capability);
                self.notes.extend(violation.notes.clone());
            }
        } else if !self.has_generic {
            self.has_generic = true;
            self.tokens.push_custom("residual.effect");
            self.notes.extend(violation.notes.clone());
        }
    }

    /// Builds the aggregated violation.
    fn finish(self) -> Option<TypecheckViolation> {
        if self.span.is_none() && !self.has_generic && self.seen_capabilities.is_empty() {
            return None;
        }
        let mut violation = TypecheckViolation::residual_leak(self.span, None);
        if !self.notes.is_empty() {
            violation.notes = self.notes;
        }
        let summary = if self.tokens.is_empty() {
            let mut collector = ExpectedTokenCollector::new();
            collector.push_custom("residual.effect");
            collector.summarize_with_context(Some(
                "不足している Capability を Runtime Registry へ登録してください".to_string(),
            ))
        } else {
            self.tokens.summarize_with_context(Some(
                "不足している Capability を Runtime Registry へ登録してください".to_string(),
            ))
        };
        Some(violation.with_expected_summary(summary))
    }
}
