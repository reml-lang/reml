//! Combines DSL paths and attaches the source DSL to existing diagnostics through their own fields.
use super::ParseError;

pub(super) fn parent_path(parents: &[String], stack: &[String]) -> Vec<String> {
    let mut path = parents.to_vec();
    if let Some(current_dsl_id) = stack.last().map(String::as_str) {
        if path.last().map(String::as_str) != Some(current_dsl_id) {
            path.push(current_dsl_id.to_string());
        }
    }
    path
}

pub(super) fn annotate(stack: &[String], error: &mut ParseError) {
    if error.source_dsl.is_none() {
        if let Some(dsl_id) = stack.last().map(String::as_str) {
            error.source_dsl = Some(dsl_id.to_string());
        }
    }
}

#[cfg(test)]
mod tests;
