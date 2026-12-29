//! Removes the functions of embedded standard modules that no other linked function can reach.
//!
//! Importing such a module links its whole source, although a program usually needs a few functions.
//! This runs after dictionaries are linked, because every call, operator, trait dispatch, and module
//! binding then names its target in full. Functions of the program and of its dependencies are always
//! kept, so problems in an unused function are still reported.
use super::mir_linking;
use reml_frontend::typeck::{embedded_module_declares_trait, is_embedded_module_item};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Standard traits whose methods are called through an explicit call after lowering.
const OPERATOR_TRAITS: [&str; 6] = ["Add", "Sub", "Mul", "Div", "Rem", "Neg"];

/// The generated function that evaluates every module binding before `main`.
const INITIALIZER: &str = "__reml_module_init";

/// Parts of the module that describe functions instead of referring to them.
const DESCRIPTIONS: [&str; 6] = [
    "functions",
    "module_bindings",
    "debug",
    "impls",
    "qualified_calls",
    "dict_refs",
];

pub(super) fn remove_unused_functions(root: &mut Value) -> Result<(), Box<dyn std::error::Error>> {
    let unused = unused_functions(root);
    if unused.is_empty() {
        return Ok(());
    }
    let kept_bindings = items(root, "module_bindings")
        .map(|binding| !binding["function"].as_str().is_some_and(|name| unused.contains(name)))
        .collect::<Vec<_>>();
    let is_kept = |name: &Value| !name.as_str().is_some_and(|name| unused.contains(name));
    retain(&mut root["functions"], |function| is_kept(&function["name"]));
    if let Some(bindings) = root.get_mut("module_bindings") {
        retain(bindings, |binding| is_kept(&binding["function"]));
    }
    if let Some(debug) = root.get_mut("debug").filter(|debug| debug.is_object()) {
        retain(&mut debug["functions"], |function| is_kept(&function["name"]));
        retain(&mut debug["locations"], |location| {
            is_kept(&location["scope"]["function"])
        });
    }
    if let Some(calls) = root["qualified_calls"].as_object_mut() {
        calls.retain(|call, _| {
            call.rsplit_once('#')
                .is_none_or(|(function, _)| !unused.contains(function))
        });
    }
    if kept_bindings.contains(&false) {
        // The initializer still evaluates every binding, including the removed ones.
        mir_linking::rebuild_linked_module_init(root)?;
        renumber_initializer_locations(root, &kept_bindings);
    }
    Ok(())
}

/// Matches the debug locations of the module initializer to its rebuilt body.
///
/// The body has two expressions for each binding, a reference and a call, and then the block itself.
fn renumber_initializer_locations(root: &mut Value, kept_bindings: &[bool]) {
    let has_initializer = kept_bindings.contains(&true);
    let Some(debug) = root.get_mut("debug").filter(|debug| debug.is_object()) else {
        return;
    };
    retain(&mut debug["functions"], |function| {
        has_initializer || function["name"] != INITIALIZER
    });
    let Some(locations) = debug["locations"].as_array_mut() else {
        return;
    };
    locations.retain_mut(|location| {
        if location["scope"]["function"] != INITIALIZER {
            return true;
        }
        let Some(expression) = location["mirId"].as_u64() else {
            return has_initializer;
        };
        let binding = expression as usize / 2;
        let removed = kept_bindings.iter().take(binding).filter(|kept| !**kept).count();
        location["mirId"] = Value::from(expression - 2 * removed as u64);
        has_initializer && kept_bindings.get(binding).copied().unwrap_or(true)
    });
}

fn retain(values: &mut Value, keep: impl Fn(&Value) -> bool) {
    if let Some(values) = values.as_array_mut() {
        values.retain(keep);
    }
}

fn items<'a>(root: &'a Value, field: &str) -> impl Iterator<Item = &'a Value> {
    root[field].as_array().into_iter().flatten()
}

fn is_embedded(symbol: &str) -> bool {
    symbol
        .strip_prefix("root.")
        .is_some_and(is_embedded_module_item)
}

fn unused_functions(root: &Value) -> BTreeSet<String> {
    // A function that evaluates a module binding is reached through the name of the binding.
    let bindings = items(root, "module_bindings")
        .filter_map(|binding| Some((binding["function"].as_str()?, binding["name"].as_str()?)))
        .collect::<HashMap<_, _>>();
    let mut candidates = BTreeMap::new();
    let mut pending = Vec::new();
    for function in items(root, "functions") {
        let Some(name) = function["name"].as_str() else {
            continue;
        };
        if name == INITIALIZER && function["definition"].is_null() {
            // The generated initializer lists every binding, whether or not the program uses it.
            continue;
        }
        let symbol = bindings.get(name).copied().unwrap_or(name);
        if is_embedded(symbol) && !may_be_called_implicitly(root, symbol) {
            candidates.insert(symbol, (name, function));
        } else {
            pending.push(function);
        }
    }
    if candidates.is_empty() {
        return BTreeSet::new();
    }
    let dictionaries = items(root, "dict_refs")
        .filter_map(|reference| Some((reference["id"].as_u64()?, reference)))
        .collect::<HashMap<_, _>>();
    pending.extend(
        root.as_object()
            .into_iter()
            .flatten()
            .filter(|(field, _)| !DESCRIPTIONS.contains(&field.as_str()))
            .map(|(_, value)| value),
    );
    let mut used_dictionaries = HashSet::new();
    while let Some(value) = pending.pop() {
        // Any string counts as a reference, so an unknown kind of expression keeps what it names.
        match value {
            Value::String(name) => {
                if let Some((_, function)) = candidates.remove(name.as_str()) {
                    pending.push(function);
                }
            }
            Value::Array(values) => pending.extend(values),
            Value::Object(fields) => {
                for (field, value) in fields {
                    match field.as_str() {
                        // Evidence repeats the calls of the body and those of its callees.
                        "allocation_evidence" => {}
                        "dict_ref_ids" => pending.extend(
                            value
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(Value::as_u64)
                                .filter(|id| used_dictionaries.insert(*id))
                                .filter_map(|id| dictionaries.get(&id).copied()),
                        ),
                        _ => pending.push(value),
                    }
                }
            }
            _ => {}
        }
    }
    candidates
        .into_values()
        .map(|(name, _)| name.to_owned())
        .collect()
}

/// Whether the method belongs to a trait that generated code can use without naming the method,
/// such as one for formatting, comparison, or iteration.
fn may_be_called_implicitly(root: &Value, symbol: &str) -> bool {
    let Some((owner, method)) = symbol.split_once(".impl__") else {
        return false;
    };
    root["impls"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(identity, _)| {
            identity
                .split_once("::")
                .is_some_and(|(module, _)| module == owner)
        })
        .filter_map(|(_, implementation)| implementation["trait"].as_str())
        .any(|name| {
            method
                .strip_prefix(name)
                .is_some_and(|rest| rest.starts_with("__"))
                && !OPERATOR_TRAITS.contains(&name)
                && !embedded_module_declares_trait(name)
        })
}

#[cfg(test)]
#[path = "embedded_pruning_tests.rs"]
mod tests;
