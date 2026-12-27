//! Builds the dictionaries that a generic function composes from the ones it receives.
//!
//! `fn twice<T>(value: T) where T: Show = show(Pair(value, value))` passes the implementation for
//! `Pair<T>`, which depends on the dictionary of `T`. This step follows dictionaries from the calls
//! that pass them to the functions that receive them, numbers the implementation for every
//! combination that can reach a composition, and turns the composition into a choice among them.
use super::{
    callee_name, copy_expression, invalid, is_dictionary_parameter, tag_literal, Numbering,
};
use reml_frontend::typeck::dictionary_link::{
    placeholder_reference, DispatchTemplate, COMPOSITION,
};
use serde_json::{json, Value};
use std::{
    collections::{BTreeSet, HashMap},
    io,
};

/// A type that keeps growing through recursive calls would need infinitely many implementations.
const MAX_DEPTH: usize = 64;
const MAX_COMPOSED: usize = 10_000;

/// The dictionaries that an expression can evaluate to.
enum Dictionary {
    Tag(i64),
    Parameter(String),
    Select {
        target: Box<Dictionary>,
        arms: Vec<(i64, Dictionary)>,
        rest: Option<Box<Dictionary>>,
    },
    Compose {
        reference: u64,
        holes: Vec<Dictionary>,
    },
}

enum Callee {
    Function(String),
    Method(DispatchTemplate),
}

struct Body {
    owner: String,
    calls: Vec<(Callee, Vec<Option<Dictionary>>)>,
}

/// Dictionary parameters by function and parameter name, with the tags that reach them.
type Reaching = HashMap<(String, String), BTreeSet<i64>>;

pub(super) fn has_compositions(root: &Value) -> bool {
    bodies(root).any(|(_, expressions)| {
        expressions
            .iter()
            .any(|expression| expression["kind"]["ident"]["name"] == COMPOSITION)
    })
}

fn bodies(root: &Value) -> impl Iterator<Item = (&str, &Vec<Value>)> {
    ["functions", "active_patterns"]
        .into_iter()
        .flat_map(|field| root[field].as_array().into_iter().flatten())
        .filter_map(|function| Some((function["name"].as_str()?, function["exprs"].as_array()?)))
}

/// Replaces every composition with a match on the dictionaries that can reach it.
pub(super) fn resolve(
    root: &mut Value,
    witnesses: &HashMap<u64, &Value>,
    numbering: &mut Numbering,
) -> io::Result<()> {
    let parameters = dictionary_parameters(root);
    let bodies = bodies(root)
        .map(|(owner, expressions)| read_body(owner, expressions))
        .collect::<Vec<_>>();
    let mut flow = Flow {
        parameters,
        reaching: Reaching::new(),
        witnesses,
        numbering,
    };
    while flow.advance(&bodies)? {}

    let mut qualified_calls = root["qualified_calls"].take();
    let mut result = Ok(());
    super::for_each_body(root, &mut |owner, expressions| {
        if result.is_ok() {
            result = flow.replace(owner, expressions, &mut qualified_calls);
        }
    });
    root["qualified_calls"] = qualified_calls;
    result
}

/// The names of the dictionary parameters of every function, by position.
fn dictionary_parameters(root: &Value) -> HashMap<String, Vec<Option<String>>> {
    ["functions", "active_patterns"]
        .into_iter()
        .flat_map(|field| root[field].as_array().into_iter().flatten())
        .filter_map(|function| {
            let names = function["params"]
                .as_array()?
                .iter()
                .map(|parameter| {
                    is_dictionary_parameter(parameter)
                        .then(|| parameter["name"].as_str().unwrap_or_default().to_owned())
                })
                .collect::<Vec<_>>();
            names
                .iter()
                .any(Option::is_some)
                .then(|| Some((function["name"].as_str()?.to_owned(), names)))?
        })
        .collect()
}

fn read_body(owner: &str, expressions: &[Value]) -> Body {
    let index = index(expressions);
    let calls = expressions
        .iter()
        .filter_map(|expression| {
            let name = callee_name(expression, expressions, &index)?;
            if name == COMPOSITION {
                return None;
            }
            let arguments = expression["kind"]["args"]
                .as_array()?
                .iter()
                .map(|argument| read(argument.as_u64()?, expressions, &index))
                .collect::<Vec<_>>();
            let callee = match DispatchTemplate::parse(name) {
                Some(template) => Callee::Method(template),
                None => Callee::Function(name.to_owned()),
            };
            arguments
                .iter()
                .any(Option::is_some)
                .then_some((callee, arguments))
        })
        .collect();
    Body {
        owner: owner.to_owned(),
        calls,
    }
}

fn index(expressions: &[Value]) -> HashMap<u64, usize> {
    expressions
        .iter()
        .enumerate()
        .filter_map(|(position, expression)| Some((expression["id"].as_u64()?, position)))
        .collect()
}

/// Reads an expression that evaluates to a dictionary. Any other expression gives `None`.
fn read(id: u64, expressions: &[Value], index: &HashMap<u64, usize>) -> Option<Dictionary> {
    let expression = &expressions[*index.get(&id)?];
    if expression["ty"] != "i64" {
        return None;
    }
    let kind = &expression["kind"];
    match kind["kind"].as_str()? {
        "literal" => Some(Dictionary::Tag(kind["value"]["value"].as_i64()?)),
        "identifier" => {
            let name = kind["ident"]["name"].as_str()?;
            name.starts_with("__dict__")
                .then(|| Dictionary::Parameter(name.to_owned()))
        }
        "match" => {
            let target = Box::new(read(kind["target"].as_u64()?, expressions, index)?);
            let mut arms = Vec::new();
            let mut rest = None;
            for arm in kind["arms"].as_array()? {
                let body = read(arm["body"].as_u64()?, expressions, index)?;
                let pattern = &arm["pattern"]["kind"];
                if pattern["kind"] == "wildcard" {
                    rest = Some(Box::new(body));
                } else {
                    arms.push((pattern["value"]["value"].as_i64()?, body));
                }
            }
            Some(Dictionary::Select { target, arms, rest })
        }
        "call" if callee_name(expression, expressions, index) == Some(COMPOSITION) => {
            let mut arguments = kind["args"].as_array()?.iter().filter_map(Value::as_u64);
            let witness = &expressions[*index.get(&arguments.next()?)?];
            Some(Dictionary::Compose {
                reference: placeholder_reference(witness)?,
                holes: arguments
                    .map(|argument| read(argument, expressions, index))
                    .collect::<Option<_>>()?,
            })
        }
        _ => None,
    }
}

struct Flow<'a> {
    parameters: HashMap<String, Vec<Option<String>>>,
    reaching: Reaching,
    witnesses: &'a HashMap<u64, &'a Value>,
    numbering: &'a mut Numbering,
}

impl Flow<'_> {
    /// Passes every known dictionary one call further. Returns whether anything new arrived.
    fn advance(&mut self, bodies: &[Body]) -> io::Result<bool> {
        let mut changed = false;
        for body in bodies {
            for (callee, arguments) in &body.calls {
                let targets = match callee {
                    Callee::Function(name) => vec![name.clone()],
                    Callee::Method(template) => self
                        .numbering
                        .implementations
                        .get(&template.identity)
                        .into_iter()
                        .flatten()
                        .filter_map(|implementation| implementation.methods.get(&template.method))
                        .cloned()
                        .collect(),
                };
                for target in targets {
                    // The functions that fill in fixed dictionaries pass the others through.
                    let target = match self.numbering.bound.get(&target) {
                        Some((function, _)) => function.clone(),
                        None => target,
                    };
                    let Some(parameters) = self.parameters.get(&target).cloned() else {
                        continue;
                    };
                    for (parameter, argument) in parameters.into_iter().zip(arguments) {
                        if let (Some(parameter), Some(argument)) = (parameter, argument) {
                            let tags = self.evaluate(&body.owner, argument)?;
                            changed |= self.reach(&target, parameter, tags);
                        }
                    }
                }
            }
        }
        for (target, tags) in self.numbering.bound.values().cloned().collect::<Vec<_>>() {
            let parameters = self.parameters.get(&target).cloned().unwrap_or_default();
            let first = parameters.len().saturating_sub(tags.len());
            for (parameter, tag) in parameters.into_iter().skip(first).zip(tags) {
                if let Some(parameter) = parameter {
                    changed |= self.reach(&target, parameter, BTreeSet::from([tag]));
                }
            }
        }
        Ok(changed)
    }

    fn reach(&mut self, function: &str, parameter: String, tags: BTreeSet<i64>) -> bool {
        let known = self
            .reaching
            .entry((function.to_owned(), parameter))
            .or_default();
        let count = known.len();
        known.extend(tags);
        known.len() != count
    }

    fn evaluate(&mut self, owner: &str, value: &Dictionary) -> io::Result<BTreeSet<i64>> {
        Ok(match value {
            Dictionary::Tag(tag) => BTreeSet::from([*tag]),
            Dictionary::Parameter(name) => self
                .reaching
                .get(&(owner.to_owned(), name.clone()))
                .cloned()
                .unwrap_or_default(),
            Dictionary::Select { target, arms, rest } => {
                let mut remaining = self.evaluate(owner, target)?;
                let mut selected = BTreeSet::new();
                for (tag, body) in arms {
                    if remaining.remove(tag) {
                        selected.extend(self.evaluate(owner, body)?);
                    }
                }
                match rest.as_deref() {
                    // The remaining tags mean the same implementation in every function.
                    Some(Dictionary::Parameter(_)) => selected.extend(remaining),
                    Some(rest) if !remaining.is_empty() => {
                        selected.extend(self.evaluate(owner, rest)?);
                    }
                    _ => {}
                }
                selected
            }
            Dictionary::Compose { reference, holes } => {
                let mut combinations = vec![Vec::new()];
                for hole in holes {
                    let tags = self.evaluate(owner, hole)?;
                    if combinations.len().saturating_mul(tags.len()) > MAX_COMPOSED {
                        return Err(growing(owner));
                    }
                    combinations = combinations
                        .into_iter()
                        .flat_map(|combination| {
                            tags.iter().map(move |tag| {
                                let mut combination = combination.clone();
                                combination.push(*tag);
                                combination
                            })
                        })
                        .collect();
                }
                combinations
                    .into_iter()
                    .map(|holes| self.compose(owner, *reference, &holes))
                    .collect::<io::Result<_>>()?
            }
        })
    }

    fn compose(&mut self, owner: &str, reference: u64, holes: &[i64]) -> io::Result<i64> {
        let witness = self
            .witnesses
            .get(&reference)
            .ok_or_else(|| super::missing_witness(owner))?;
        let tag = self.numbering.tag(witness, holes);
        if self.numbering.depth(tag) > MAX_DEPTH || self.numbering.tags.len() > MAX_COMPOSED {
            return Err(growing(owner));
        }
        Ok(tag)
    }

    fn replace(
        &mut self,
        owner: &str,
        expressions: &mut Vec<Value>,
        qualified_calls: &mut Value,
    ) -> io::Result<()> {
        let positions = index(expressions);
        let mut next_id = positions.keys().max().map_or(0, |id| id + 1);
        let sites = (0..expressions.len())
            .filter(|position| {
                callee_name(&expressions[*position], expressions, &positions) == Some(COMPOSITION)
            })
            .collect::<Vec<_>>();
        // A hole can hold another composition, so read every hole before replacing any of them.
        let mut plans = Vec::new();
        for position in sites {
            let id = expressions[position]["id"].as_u64().unwrap_or_default();
            let Some(Dictionary::Compose { reference, holes }) = read(id, expressions, &positions)
            else {
                return Err(super::missing_witness(owner));
            };
            let choices = holes
                .iter()
                .map(|hole| self.evaluate(owner, hole))
                .collect::<io::Result<Vec<_>>>()?;
            let targets = expressions[position]["kind"]["args"]
                .as_array()
                .into_iter()
                .flatten()
                .skip(1)
                .filter_map(Value::as_u64)
                .collect::<Vec<_>>();
            plans.push((position, reference, targets, choices));
        }
        for (position, reference, targets, choices) in plans {
            let mut site = Site {
                owner,
                expressions,
                positions: &positions,
                qualified_calls,
                next_id: &mut next_id,
                span: Value::Null,
            };
            site.span = site.expressions[position]["span"].clone();
            let kind = self.choose(&mut site, reference, &targets, &choices, &mut Vec::new())?;
            expressions[position]["kind"] = kind;
        }
        Ok(())
    }

    /// Returns a match on the hole that follows `chosen`.
    fn choose(
        &mut self,
        site: &mut Site<'_>,
        reference: u64,
        targets: &[u64],
        choices: &[BTreeSet<i64>],
        chosen: &mut Vec<i64>,
    ) -> io::Result<Value> {
        let depth = chosen.len();
        // Each match reads its own copy, because an MIR expression has one parent.
        let target = if depth == 0 {
            targets[0]
        } else {
            site.copy(targets[depth])?
        };
        let mut arms = Vec::new();
        for tag in &choices[depth] {
            chosen.push(*tag);
            let body = if chosen.len() == targets.len() {
                tag_literal(self.compose(site.owner, reference, chosen)?)
            } else {
                self.choose(site, reference, targets, choices, chosen)?
            };
            chosen.pop();
            arms.push((
                json!({"kind": "literal", "value": tag_literal(*tag)["value"]}),
                format!("literal({tag})"),
                site.push("i64", body),
            ));
        }
        let message = site.push(
            "Str",
            json!({"kind": "literal", "value": {
                "kind": "string",
                "value": "no implementation of the trait is available",
                "string_kind": "normal",
            }}),
        );
        let missing = site.push("Never", json!({"kind": "panic", "argument": message}));
        arms.push((json!({"kind": "wildcard"}), "_".to_owned(), missing));
        let lowered = arms
            .iter()
            .map(|(pattern, label, _)| {
                json!({"has_guard": false, "pattern": {
                    "label": label,
                    "always_matches": pattern["kind"] == "wildcard",
                    "miss_on_none": false,
                }})
            })
            .collect::<Vec<_>>();
        let arms = arms
            .into_iter()
            .map(|(pattern, _, body)| {
                json!({"body": body, "pattern": {"kind": pattern, "span": site.span}})
            })
            .collect::<Vec<_>>();
        Ok(json!({
            "kind": "match",
            "target": target,
            "lowering": {
                "owner": "<inline match>",
                "span": site.span,
                "target_type": "Int",
                "arm_count": arms.len(),
                "arms": lowered,
            },
            "arms": arms,
        }))
    }
}

struct Site<'a> {
    owner: &'a str,
    expressions: &'a mut Vec<Value>,
    positions: &'a HashMap<u64, usize>,
    qualified_calls: &'a mut Value,
    next_id: &'a mut u64,
    span: Value,
}

impl Site<'_> {
    fn push(&mut self, ty: &str, kind: Value) -> u64 {
        let id = *self.next_id;
        *self.next_id += 1;
        self.expressions.push(json!({
            "id": id, "span": self.span, "ty": ty, "dict_ref_ids": [], "kind": kind,
        }));
        id
    }

    fn copy(&mut self, id: u64) -> io::Result<u64> {
        copy_expression(
            self.owner,
            self.expressions,
            self.positions,
            id,
            self.next_id,
            self.qualified_calls,
        )
    }
}

fn growing(owner: &str) -> io::Error {
    invalid(format!(
        "language.trait.dictionary_recursion: `{owner}` は、呼び出すたびに大きくなる型の実装を渡します。再帰する呼び出しでは同じ型を使ってください"
    ))
}
