//! Detects Reply progress and projects diagnostics from read-only values without borrowing execution state.
use super::{GuardDiagnostic, ParseError, Reply};

pub(super) fn progress<T>(reply: &Reply<T>, start_offset: usize) -> usize {
    match reply {
        Reply::Ok { rest, .. } => rest.byte_offset(),
        Reply::Err { .. } => start_offset,
    }
}

pub(super) fn guard_errors(errors: &[ParseError]) -> Vec<GuardDiagnostic> {
    errors.iter().map(ParseError::to_guard_diagnostic).collect()
}

#[cfg(test)]
mod tests;
