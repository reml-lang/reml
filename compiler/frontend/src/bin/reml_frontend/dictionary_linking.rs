//! Adds the implementations supplied by other modules to trait dispatches after all MIR is linked.
//!
//! A generic function is compiled with the implementations visible to its own module. Its dispatch
//! keeps one template arm that names the trait method. A caller that supplies another implementation
//! passes a placeholder referring to its witness. Linking numbers those witnesses and expands each
//! template into one arm per supplied implementation.
//!
//! The methods of a conditional implementation, such as `impl<T> Show for Pair<T> where T: Show`,
//! take the dictionaries of its bounds. A witness of one holds a witness for each bound, and linking
//! gives every combination its own functions with those dictionaries filled in. A generic function that
//! passes such an implementation on for its own type parameter leaves the combinations to
//! `composition`.
use reml_frontend::typeck::dictionary_link::{
    placeholder_reference, DispatchTemplate, HOLE, KNOWN_TAG,
};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io,
};

#[path = "dictionary_composition.rs"]
mod composition;

/// Tags below this value belong to the implementations known when the function was compiled.
const FIRST_LINKED_TAG: i64 = 1 << 32;

struct LinkedImplementation {
    tag: i64,
    /// Implementation symbols by method name.
    methods: BTreeMap<String, String>,
}

#[derive(Default)]
struct Numbering {
    implementations: LinkedImplementations,
    tags: HashMap<([String; 3], BTreeMap<String, String>), i64>,
    /// How many conditional implementations each tag nests.
    depths: HashMap<i64, usize>,
    /// Functions to add, with the function each one calls and the dictionaries it fills in.
    bound: BTreeMap<String, (String, Vec<i64>)>,
}

/// Implementations by trait: defining package, module path, and declaration name.
type LinkedImplementations = HashMap<[String; 3], Vec<LinkedImplementation>>;

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

/// Numbers the supplied implementations, then completes every dispatch that kept a template.
pub(super) fn link_dictionaries(root: &mut Value) -> io::Result<()> {
    let mut numbering = Numbering::default();
    let references = root["dict_refs"].take();
    let numbered = number_dictionaries(root, &references, &mut numbering);
    root["dict_refs"] = references;
    numbered?;
    let Numbering {
        implementations,
        bound,
        ..
    } = numbering;
    bind_dictionaries(root, &bound)?;

    let signatures = signatures(root);
    let mut qualified_calls = root["qualified_calls"].take();
    let mut result = Ok(());
    for_each_body(root, &mut |owner, expressions| {
        if result.is_ok() {
            result = expand_templates(
                owner,
                expressions,
                &implementations,
                &signatures,
                &mut qualified_calls,
            );
            settle_nested_dispatches(expressions);
            keep_returned_type(expressions, &signatures);
        }
    });
    root["qualified_calls"] = qualified_calls;
    result
}

fn for_each_body(root: &mut Value, visit: &mut impl FnMut(&str, &mut Vec<Value>)) {
    for field in ["functions", "active_patterns"] {
        for function in root[field].as_array_mut().into_iter().flatten() {
            let owner = function["name"].as_str().unwrap_or_default().to_owned();
            if let Some(expressions) = function["exprs"].as_array_mut() {
                visit(&owner, expressions);
            }
        }
    }
}

fn missing_witness(owner: &str) -> io::Error {
    invalid(format!(
        "language.trait.dictionary_unresolved: `{owner}` が渡す実装の証明がありません"
    ))
}

fn tag_literal(tag: i64) -> Value {
    json!({"kind": "literal", "value": {
        "kind": "int", "value": tag, "raw": tag.to_string(), "base": "base10",
    }})
}

fn is_dictionary_parameter(parameter: &Value) -> bool {
    parameter["ty"] == "i64"
        && parameter["name"]
            .as_str()
            .is_some_and(|name| name.starts_with("__dict__"))
}

/// Returns the name that a call expression calls.
fn callee_name<'a>(
    expression: &Value,
    expressions: &'a [Value],
    positions: &HashMap<u64, usize>,
) -> Option<&'a str> {
    let callee = positions.get(&expression["kind"]["callee"].as_u64()?)?;
    expressions[*callee]["kind"]["ident"]["name"].as_str()
}

fn number_dictionaries(
    root: &mut Value,
    references: &Value,
    numbering: &mut Numbering,
) -> io::Result<()> {
    let witnesses = references
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|reference| Some((reference["id"].as_u64()?, &reference["witness"])))
        .collect::<HashMap<_, _>>();
    let mut result = Ok(());
    for_each_body(root, &mut |owner, expressions| {
        for expression in expressions {
            let Some(reference) = placeholder_reference(expression) else {
                continue;
            };
            let Some(witness) = witnesses.get(&reference) else {
                result = Err(missing_witness(owner));
                continue;
            };
            if !has_hole(witness) {
                expression["kind"] = tag_literal(numbering.tag(witness, &[]));
            }
        }
    });
    result?;
    if composition::has_compositions(root) {
        composition::resolve(root, &witnesses, numbering)?;
    }
    Ok(())
}

fn slot<'a>(witness: &'a Value, mark: &str) -> Option<&'a str> {
    witness["const_slots"]
        .as_array()?
        .iter()
        .find(|slot| slot["name"] == mark)?["implementation"]
        .as_str()
}

/// Whether the witness depends on a dictionary that the caller receives.
fn has_hole(witness: &Value) -> bool {
    slot(witness, HOLE).is_some()
        || witness["nested_witnesses"]
            .as_array()
            .is_some_and(|nested| nested.iter().any(has_hole))
}

impl Numbering {
    fn depth(&self, tag: i64) -> usize {
        self.depths.get(&tag).copied().unwrap_or(0)
    }

    /// Returns the tag of the implementation that a witness proves, numbering its bounds first.
    fn tag(&mut self, witness: &Value, holes: &[i64]) -> i64 {
        let items = |name: &str| witness[name].as_array().into_iter().flatten();
        if let Some(tag) = slot(witness, KNOWN_TAG).and_then(|tag| tag.parse().ok()) {
            return tag;
        }
        if let Some(tag) = slot(witness, HOLE)
            .and_then(|hole| hole.parse::<usize>().ok())
            .and_then(|hole| holes.get(hole))
        {
            return *tag;
        }
        let bounds = items("nested_witnesses")
            .map(|nested| self.tag(nested, holes))
            .collect::<Vec<_>>();
        let field = |name: &str| witness[name].as_str().unwrap_or_default().to_owned();
        let identity = [
            field("trait_definition_package"),
            field("trait_module_path"),
            field("trait_declaration_name"),
        ];
        let mut methods = BTreeMap::new();
        for slot in items("method_slots") {
            let (Some(name), Some(symbol)) =
                (slot["name"].as_str(), slot["implementation"].as_str())
            else {
                continue;
            };
            let mut symbol = symbol.to_owned();
            if !bounds.is_empty() {
                let function = std::mem::take(&mut symbol);
                symbol = format!("{function}$with");
                for bound in &bounds {
                    symbol.push_str(&format!("_{bound}"));
                }
                self.bound
                    .insert(symbol.clone(), (function, bounds.clone()));
            }
            methods.insert(name.to_owned(), symbol);
        }
        let depth = bounds.iter().map(|tag| self.depth(*tag) + 1).max();
        // The same implementation can arrive under a local and an imported identity.
        let next = FIRST_LINKED_TAG + self.tags.len() as i64;
        let tag = *self
            .tags
            .entry((identity.clone(), methods.clone()))
            .or_insert_with(|| {
                self.implementations
                    .entry(identity)
                    .or_default()
                    .push(LinkedImplementation { tag: next, methods });
                next
            });
        self.depths.entry(tag).or_insert(depth.unwrap_or(0));
        tag
    }
}

/// Adds the functions that pass fixed dictionaries to the methods of conditional implementations.
fn bind_dictionaries(
    root: &mut Value,
    bound: &BTreeMap<String, (String, Vec<i64>)>,
) -> io::Result<()> {
    let Some(functions) = root["functions"].as_array_mut() else {
        return Ok(());
    };
    for (name, (target, tags)) in bound {
        let mut function = functions
            .iter()
            .find(|function| function["name"] == target.as_str())
            .cloned()
            .ok_or_else(|| {
                invalid(format!(
                    "language.trait.dictionary_unresolved: `{target}` の本体がありません"
                ))
            })?;
        let parameters = function["params"].as_array().cloned().unwrap_or_default();
        let Some(arity) = parameters.len().checked_sub(tags.len()) else {
            return Err(invalid(format!(
                "language.trait.dictionary_unresolved: `{target}` は辞書を受け取りません"
            )));
        };
        let span = function["span"].clone();
        let result = function["return_type"].clone();
        let types = parameters[..arity]
            .iter()
            .filter_map(|parameter| parameter["ty"].as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let expression = |id: usize, ty: &Value, kind: Value| json!({"id": id, "span": span, "ty": ty, "dict_ref_ids": [], "kind": kind});
        let identifier =
            |name: &Value| json!({"kind": "identifier", "ident": {"name": name, "span": span}});
        let mut expressions = vec![expression(
            0,
            &json!(format!("({types}) -> {}", result.as_str().unwrap_or("()"))),
            identifier(&json!(target)),
        )];
        for parameter in &parameters[..arity] {
            expressions.push(expression(
                expressions.len(),
                &parameter["ty"],
                identifier(&parameter["name"]),
            ));
        }
        for tag in tags {
            expressions.push(expression(
                expressions.len(),
                &json!("i64"),
                tag_literal(*tag),
            ));
        }
        let arguments = (1..expressions.len()).collect::<Vec<_>>();
        let body = expressions.len();
        expressions.push(expression(
            body,
            &result,
            json!({"kind": "call", "callee": 0, "args": arguments}),
        ));
        function["name"] = json!(name);
        if let Some(definition) = function["definition"]["def_id"].as_str() {
            function["definition"]["def_id"] = json!(definition.replace(target.as_str(), name));
        }
        function["params"] = json!(parameters[..arity]);
        function["dict_ref_ids"] = json!([]);
        function["exprs"] = Value::Array(expressions);
        function["body"] = json!(body);
        functions.push(function);
    }
    Ok(())
}

struct Signature {
    parameters: Vec<String>,
    result: String,
}

fn signatures(root: &Value) -> HashMap<String, Signature> {
    root["functions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|function| {
            let parameters = function["params"]
                .as_array()?
                .iter()
                .filter_map(|parameter| Some(parameter["ty"].as_str()?.to_owned()))
                .collect();
            Some((
                function["name"].as_str()?.to_owned(),
                Signature {
                    parameters,
                    result: function["return_type"].as_str()?.to_owned(),
                },
            ))
        })
        .collect()
}

fn expand_templates(
    owner: &str,
    expressions: &mut Vec<Value>,
    implementations: &LinkedImplementations,
    signatures: &HashMap<String, Signature>,
    qualified_calls: &mut Value,
) -> io::Result<()> {
    let positions = expressions
        .iter()
        .enumerate()
        .filter_map(|(position, expression)| Some((expression["id"].as_u64()?, position)))
        .collect::<HashMap<_, _>>();
    // A dispatch nested in an argument of another dispatch must be complete before it is copied.
    let mut sites = Vec::new();
    for (position, expression) in expressions.iter().enumerate() {
        let Some(arm) = expression["kind"]["arms"]
            .as_array()
            .and_then(|arms| arms.last())
        else {
            continue;
        };
        let template = arm["body"]
            .as_u64()
            .and_then(|body| positions.get(&body))
            .and_then(|body| expressions[*body]["kind"]["callee"].as_u64())
            .and_then(|callee| positions.get(&callee))
            .and_then(|callee| expressions[*callee]["kind"]["ident"]["name"].as_str())
            .and_then(DispatchTemplate::parse);
        if let Some(template) = template {
            sites.push((position, template));
        }
    }
    sites.sort_by_key(|(position, _)| *position);
    let mut next_id = positions.keys().max().map_or(0, |id| id + 1);
    for (position, template) in sites {
        let mut arms = expressions[position]["kind"]["arms"]
            .as_array_mut()
            .map(std::mem::take)
            .unwrap_or_default();
        let mut lowered = expressions[position]["kind"]["lowering"]["arms"]
            .as_array_mut()
            .map(std::mem::take)
            .unwrap_or_default();
        let last = arms
            .pop()
            .ok_or_else(|| invalid("trait dispatch without arms"))?;
        let last_lowered = lowered.pop();
        let body = last["body"]
            .as_u64()
            .ok_or_else(|| invalid("trait dispatch template without a body"))?;
        for implementation in implementations
            .get(&template.identity)
            .into_iter()
            .flatten()
        {
            let symbol = implementation.methods.get(&template.method).ok_or_else(|| {
                invalid(format!(
                    "language.trait.dictionary_unresolved: `{owner}` が呼ぶ `{}.{}` の実装がありません",
                    template.identity[2], template.method
                ))
            })?;
            let copied = copy_expression(
                owner,
                expressions,
                &positions,
                body,
                &mut next_id,
                qualified_calls,
            )?;
            specialize_call(
                expressions,
                copied,
                symbol,
                signatures.get(symbol),
                &template,
            );
            let mut arm = last.clone();
            arm["body"] = json!(copied);
            arm["pattern"]["kind"] = json!({
                "kind": "literal",
                "value": {
                    "kind": "int",
                    "value": implementation.tag,
                    "raw": implementation.tag.to_string(),
                    "base": "base10",
                },
            });
            arms.push(arm);
            if let Some(mut plan) = last_lowered.clone() {
                plan["pattern"]["label"] = json!(format!("literal({})", implementation.tag));
                plan["pattern"]["always_matches"] = json!(false);
                lowered.push(plan);
            }
        }
        if arms.is_empty() {
            // No caller can build the dictionary, so the enclosing function is never entered.
            unreachable_call(expressions, positions[&body], &mut next_id);
            arms.push(last);
            lowered.extend(last_lowered);
        }
        let kind = &mut expressions[position]["kind"];
        kind["lowering"]["arm_count"] = json!(arms.len());
        kind["lowering"]["arms"] = Value::Array(lowered);
        kind["arms"] = Value::Array(arms);
    }
    Ok(())
}

/// Gives the copied call the implementation symbol and the types of its signature.
fn specialize_call(
    expressions: &mut [Value],
    call: u64,
    symbol: &str,
    signature: Option<&Signature>,
    template: &DispatchTemplate,
) {
    // Copied expressions are appended in ID order.
    let find = |expressions: &[Value], id: u64| {
        expressions
            .iter()
            .rposition(|expression| expression["id"].as_u64() == Some(id))
    };
    let Some(position) = find(expressions, call) else {
        return;
    };
    let arguments = expressions[position]["kind"]["args"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .collect::<Vec<_>>();
    if let Some(callee) = expressions[position]["kind"]["callee"]
        .as_u64()
        .and_then(|callee| find(expressions, callee))
    {
        expressions[callee]["kind"]["ident"]["name"] = json!(symbol);
    }
    let Some(signature) = signature else {
        return;
    };
    // An operator names every operand, and its result has the type the implementation returns.
    let typed = if template.operator {
        arguments.len()
    } else {
        1
    };
    for (argument, ty) in arguments.iter().zip(&signature.parameters).take(typed) {
        if let Some(argument) = find(expressions, *argument) {
            expressions[argument]["ty"] = json!(ty);
        }
    }
    if template.operator {
        expressions[position]["ty"] = json!(signature.result);
    }
}

fn unreachable_call(expressions: &mut Vec<Value>, call: usize, next_id: &mut u64) {
    let id = *next_id;
    *next_id += 1;
    let message = json!({
        "id": id,
        "span": expressions[call]["span"],
        "ty": "Str",
        "dict_ref_ids": [],
        "kind": {
            "kind": "literal",
            "value": {
                "kind": "string",
                "value": "no implementation of the trait is available",
                "string_kind": "normal",
            },
        },
    });
    // A call would declare a function whose result type depends on the dispatch.
    expressions[call]["kind"] = json!({"kind": "panic", "argument": id});
    expressions[call]["ty"] = json!("Never");
    expressions.push(message);
}

/// The dictionary that a trait dispatch tests, and the body of each implementation.
fn dispatch_bodies<'a>(
    expression: &Value,
    expressions: &'a [Value],
    positions: &HashMap<u64, usize>,
) -> Option<(&'a str, HashMap<i64, u64>)> {
    let kind = &expression["kind"];
    if kind["kind"] != "match" {
        return None;
    }
    let target = positions.get(&kind["target"].as_u64()?)?;
    let name = expressions[*target]["kind"]["ident"]["name"]
        .as_str()
        .filter(|name| name.starts_with("__dict__"))?;
    let bodies = kind["arms"]
        .as_array()?
        .iter()
        .filter_map(|arm| {
            let tag = arm["pattern"]["kind"]["value"]["value"].as_i64()?;
            Some((tag, arm["body"].as_u64()?))
        })
        .collect();
    Some((name, bodies))
}

/// Keeps the matching implementation of a dispatch inside an arm that already tested its dictionary.
///
/// An argument such as `T.unit()` in `T.unit().area()` is copied into every arm of the outer dispatch.
/// Its other implementations return types that the arm cannot take.
fn settle_nested_dispatches(expressions: &mut [Value]) {
    let positions = expressions
        .iter()
        .enumerate()
        .filter_map(|(position, expression)| Some((expression["id"].as_u64()?, position)))
        .collect::<HashMap<_, _>>();
    let dispatches = expressions
        .iter()
        .filter_map(|expression| {
            let (name, bodies) = dispatch_bodies(expression, expressions, &positions)?;
            Some((expression["id"].as_u64()?, (name.to_owned(), bodies)))
        })
        .collect::<HashMap<_, _>>();
    if dispatches.len() < 2 {
        return;
    }
    let mut parents = HashMap::<u64, usize>::new();
    for expression in expressions.iter_mut() {
        for_each_child(&mut expression["kind"], &mut |child| {
            if let Some(id) = child.as_u64() {
                *parents.entry(id).or_default() += 1;
            }
        });
    }
    let mut pending = positions
        .keys()
        .filter(|id| parents.get(id).is_none_or(|count| *count > 1))
        .map(|id| (*id, BTreeMap::<String, i64>::new()))
        .collect::<Vec<_>>();
    while let Some((id, known)) = pending.pop() {
        let Some(position) = positions.get(&id) else {
            continue;
        };
        let choices = dispatches
            .get(&id)
            .into_iter()
            .flat_map(|(name, bodies)| bodies.iter().map(move |(tag, body)| (*body, (name, *tag))))
            .collect::<HashMap<_, _>>();
        let mut settled = Vec::new();
        for_each_child(&mut expressions[*position]["kind"], &mut |child| {
            let Some(mut id) = child.as_u64() else {
                return;
            };
            while let Some(body) = dispatches
                .get(&id)
                .and_then(|(name, bodies)| known.get(name).and_then(|tag| bodies.get(tag)))
            {
                settled.push((id, *body));
                id = *body;
            }
            *child = json!(id);
            // A shared expression belongs to more than one arm, so it starts without any choice.
            if parents.get(&id) == Some(&1) {
                let mut known = known.clone();
                if let Some((name, tag)) = choices.get(&id) {
                    known.insert((*name).to_owned(), *tag);
                }
                pending.push((id, known));
            }
        });
        for (dispatch, body) in settled {
            let ty = expressions[positions[&dispatch]]["ty"].clone();
            if ty.as_str().is_some_and(|ty| !ty.starts_with('\'')) {
                expressions[positions[&body]]["ty"] = ty;
            }
        }
    }
}

/// Drops the implementations that cannot return the type an enclosing arm has already fixed.
///
/// In `T.make().name()`, the arm for `A.name` needs an `A`, but `T.make` is chosen by the dictionary
/// of another trait, so the arms that return other types are still there.
fn keep_returned_type(expressions: &mut [Value], signatures: &HashMap<String, Signature>) {
    let positions = expressions
        .iter()
        .enumerate()
        .filter_map(|(position, expression)| Some((expression["id"].as_u64()?, position)))
        .collect::<HashMap<_, _>>();
    let plans = expressions
        .iter()
        .enumerate()
        .filter_map(|(position, expression)| {
            let expected = expression["ty"].as_str().filter(|ty| !ty.contains('\''))?;
            dispatch_bodies(expression, expressions, &positions)?;
            let keep = expression["kind"]["arms"]
                .as_array()?
                .iter()
                .map(|arm| {
                    let body = &expressions[*positions.get(&arm["body"].as_u64()?)?];
                    let generic = body["ty"].as_str().is_some_and(|ty| ty.starts_with('\''));
                    let callee = callee_name(body, expressions, &positions)?;
                    Some(generic && signatures.get(callee)?.result == expected)
                })
                .collect::<Option<Vec<_>>>()?;
            (keep.contains(&true) && keep.contains(&false)).then_some((position, keep))
        })
        .collect::<Vec<_>>();
    for (position, keep) in plans {
        let kind = &mut expressions[position]["kind"];
        for arms in [&["arms"][..], &["lowering", "arms"]] {
            let arms = arms
                .iter()
                .fold(&mut *kind, |value, field| &mut value[*field]);
            if let Some(arms) = arms.as_array_mut().filter(|arms| arms.len() == keep.len()) {
                let mut kept = keep.iter();
                arms.retain(|_| kept.next() == Some(&true));
            }
        }
        if kind["lowering"]["arm_count"].is_number() {
            kind["lowering"]["arm_count"] = json!(keep.iter().filter(|keep| **keep).count());
        }
    }
}

fn copy_expression(
    owner: &str,
    expressions: &mut Vec<Value>,
    positions: &HashMap<u64, usize>,
    root: u64,
    next_id: &mut u64,
    qualified_calls: &mut Value,
) -> io::Result<u64> {
    let mut pending = vec![root];
    let mut seen = HashSet::new();
    let mut order = Vec::new();
    while let Some(id) = pending.pop() {
        if !seen.insert(id) {
            continue;
        }
        order.push(id);
        let position = expression_position(expressions, positions, id)?;
        for_each_child(&mut expressions[position]["kind"], &mut |child| {
            pending.extend(child.as_u64());
        });
    }
    // Children precede their parents in MIR.
    order.sort_unstable();
    let ids = order
        .iter()
        .enumerate()
        .map(|(offset, id)| (*id, *next_id + offset as u64))
        .collect::<HashMap<_, _>>();
    *next_id += order.len() as u64;
    for id in &order {
        let mut copy = expressions[expression_position(expressions, positions, *id)?].clone();
        copy["id"] = json!(ids[id]);
        for_each_child(&mut copy["kind"], &mut |child| {
            if let Some(id) = child.as_u64().and_then(|id| ids.get(&id)) {
                *child = json!(id);
            }
        });
        expressions.push(copy);
        if let Some(calls) = qualified_calls.as_object_mut() {
            if let Some(call) = calls.get(&format!("{owner}#{id}")).cloned() {
                calls.insert(format!("{owner}#{}", ids[id]), call);
            }
        }
    }
    Ok(ids[&root])
}

fn expression_position(
    expressions: &[Value],
    positions: &HashMap<u64, usize>,
    id: u64,
) -> io::Result<usize> {
    positions
        .get(&id)
        .copied()
        .or_else(|| {
            expressions
                .iter()
                .rposition(|expression| expression["id"].as_u64() == Some(id))
        })
        .ok_or_else(|| invalid(format!("MIR expression is missing: {id}")))
}

/// Visits the expression IDs held by one MIR expression kind.
fn for_each_child(kind: &mut Value, visit: &mut impl FnMut(&mut Value)) {
    let Some(fields) = kind.as_object_mut() else {
        return;
    };
    let tag = fields
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    if tag == "literal" {
        return;
    }
    for (name, value) in fields {
        match name.as_str() {
            "pattern" | "lowering" | "span" | "ident" | "witness" | "ty" | "length" => {}
            "index" if tag == "tuple_access" => {}
            "args" | "elements" | "defers" | "defer_lifo" | "callee" | "expr" | "target"
            | "value" | "body" | "left" | "right" | "index" | "condition" | "then_branch"
            | "else_branch" | "tail" | "matched" | "source" | "cursor" | "lowered" | "iterator"
            | "argument" | "guard" | "statements" | "fields" | "arms" | "call" | "handler"
            | "entries" | "inputs" | "outputs" => visit_ids(value, visit),
            _ => {}
        }
    }
}

fn visit_ids(value: &mut Value, visit: &mut impl FnMut(&mut Value)) {
    match value {
        Value::Number(_) => visit(value),
        Value::Array(items) => {
            for item in items {
                visit_ids(item, visit);
            }
        }
        Value::Object(_) => for_each_child(value, visit),
        _ => {}
    }
}
