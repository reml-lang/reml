//! Normalizes and initially infers receiver, named, and default arguments, keeping expansion and inference state separate.
use super::super::super::{
    expr_ident_name, infer_expr_boxed, infer_expr_with_expected, is_value_member,
    placeholder_lambda_expr, untuple_arrow_parameters, render_qualified_access, typed, BTreeMap, Expr, ExprKind, InferState,
    Span, Type, TypecheckViolation, TypedExprDraft, ViolationNote,
};

pub(super) struct ExpandedArguments {
    pub(super) values: Vec<Expr>,
    /// Parameter slots in evaluation order. Empty when they already occur in that order.
    pub(super) evaluation_order: Vec<usize>,
    pub(super) default_inputs: BTreeMap<usize, Vec<usize>>,
    pub(super) piped_slot: Option<usize>,
    pub(super) has_declaration_slots: bool,
}

pub(super) struct ArgumentSources<'a> {
    pub(super) operands: &'a [Expr],
    pub(super) receiver: Option<&'a Expr>,
    pub(super) from_pipe: bool,
    pub(super) backward: Option<(&'a Expr, Span)>,
}

#[derive(Clone, Copy)]
struct ArgumentPositions {
    implicit: usize,
    piped: Option<usize>,
    backward: Option<(usize, Span)>,
}

pub(super) fn expand(
    callee: &Expr,
    desugared_callee: Option<&Expr>,
    qualified_call: Option<&typed::QualifiedCall>,
    sources: ArgumentSources<'_>,
    state: &mut InferState<'_, '_>,
) -> ExpandedArguments {
    let ArgumentSources {
        operands: args,
        receiver,
        from_pipe,
        backward,
    } = sources;
    let env = &*state.env;
    let violations = &mut *state.violations;
    let default_args = state.context.default_args;
    let mut values = args.to_vec();
    if let Some(receiver) = receiver {
        values.insert(0, receiver.clone());
    }
    let implicit = usize::from(receiver.is_some());
    let piped_slot = from_pipe.then_some(implicit);
    let backward_position = backward.map(|(value, operator)| {
        let position = values.len();
        values.push(value.clone());
        (position, operator)
    });
    let positions = ArgumentPositions {
        implicit,
        piped: piped_slot,
        backward: backward_position,
    };

    let trait_key = qualified_call
        .filter(|call| matches!(call.kind, typed::QualifiedCallKind::TraitMethod))
        .and_then(|call| {
            let identity = env.trait_identity(call.owner.as_deref()?)?;
            Some(super::super::super::package_defaults::trait_method_key(
                identity,
                call.name.as_deref()?,
            ))
        });
    let mut has_call_names = false;
    let callee_expr = desugared_callee.unwrap_or(callee);
    let callee_name = if is_value_member(callee_expr, env) {
        None
    } else {
        render_qualified_access(callee_expr)
    };
    let trait_key = trait_key.filter(|key| default_args.is_some_and(|info| info.contains_key(key)));
    if let Some(callee_name) = trait_key.or(callee_name) {
        let normalized = callee_name.strip_prefix("::").unwrap_or(&callee_name);
        let canonical = env
            .lookup_surface_metadata(normalized)
            .and_then(|metadata| metadata.canonical_name.as_deref());
        let read_text_names = reml_contracts::stdlib::v3::IO_READ_TEXT_PARAMETER_NAMES.map(Some);
        let relative_path_names =
            reml_contracts::stdlib::v3::PATH_RELATIVE_TO_PARAMETER_NAMES.map(Some);
        let canonical_name = canonical.unwrap_or(normalized);
        let builtin_names: Option<&[Option<&str>]> = match canonical_name {
            "std.io.read_text" => Some(read_text_names.as_slice()),
            "std.path.relative_to" => Some(relative_path_names.as_slice()),
            reml_contracts::stdlib::v3::PARALLEL_GENERATE => Some(&[Some("count"), Some("init")]),
            reml_contracts::stdlib::v3::PARALLEL_REDUCE_CHUNKS => Some(&[
                Some("pixels"), Some("chunk_size"), Some("identity"), Some("map"), Some("merge"),
            ]),
            reml_contracts::stdlib::v3::PARALLEL_REDUCE_RANGE => Some(&[
                Some("range"), Some("chunk_size"), Some("identity"), Some("map"), Some("merge"),
            ]),
            "base.builtin.iter.range" => Some(&[Some("start"), Some("end"), Some("step")]),
            "std.image.decode" => Some(&[Some("input"), Some("max_pixels")]),
            "std.gpu.affine_into" => Some(&[
                Some("device"), Some("dst"), Some("src"), Some("scale"), Some("offset"),
            ]),
            reml_contracts::stdlib::v3::HTTP_SERVER_SERVE_AT => Some(&[
                Some("address"),
                Some("router"),
                Some("max_requests"),
                Some("drain_timeout_ms"),
            ]),
            name => reml_contracts::float_math::complex::Operation::from_path(name)
                .map(|operation| operation.labels())
                .or_else(|| {
                    reml_contracts::float_math::scalar::Operation::from_path(name)
                        .map(|operation| operation.labels())
                })
                .or_else(|| builtin_parameter_names(normalized)),
        };
        let shadows_function = env.lookup_source(normalized).is_some_and(|binding| {
            binding.local_value_span.is_some() || binding.mutable || binding.module_value
        });
        if let Some(names) = builtin_names.filter(|_| !shadows_function) {
            has_call_names = true;
            env.record_editor_call_labels(callee, &names[implicit.min(names.len())..]);
            let defaults = if canonical_name == "base.builtin.iter.range" {
                let step = Expr {
                    kind: ExprKind::Literal(super::super::super::int_literal(1)),
                    span: callee.span,
                };
                if backward_position.is_none()
                    && values.len() == 2
                    && !values.iter().any(|arg| named_argument(arg).is_some())
                {
                    values.push(step.clone());
                }
                vec![None, None, Some(step)]
            } else {
                Vec::new()
            };
            if let Some(expanded) = reorder_named_arguments(
                &values,
                names,
                &defaults,
                &BTreeMap::new(),
                positions,
                violations,
            ) {
                return expanded;
            }
        }

        let info = default_args
            .filter(|_| !shadows_function)
            .and_then(|entries| {
                entries
                    .get(normalized)
                    .or_else(|| canonical.and_then(|canonical| entries.get(canonical)))
            });
        if let Some(info) = info {
            has_call_names = true;
            let names = info.names.iter().map(Option::as_deref).collect::<Vec<_>>();
            if env.has_editor_local_references() {
                env.record_editor_call_labels(callee, &names[implicit.min(names.len())..]);
                for (name, span, _) in args.iter().filter_map(named_argument) {
                    if let Some(binding) = names
                        .iter()
                        .position(|candidate| *candidate == Some(name))
                        .filter(|&slot| slot >= implicit)
                        .and_then(|slot| info.label_definitions.get(&slot))
                    {
                        env.record_editor_argument_label(
                            name,
                            span,
                            *binding,
                            info.label_module.as_deref(),
                        );
                    }
                }
            }
            if let Some(expanded) = reorder_named_arguments(
                &values,
                &names,
                &info.defaults,
                &info.default_inputs,
                positions,
                violations,
            ) {
                return expanded;
            }
            if backward.is_none()
                && values.len() < info.defaults.len()
                && !values.iter().any(|arg| named_argument(arg).is_some())
            {
                if let Some(defaults) = info.defaults[values.len()..]
                    .iter()
                    .cloned()
                    .collect::<Option<Vec<_>>>()
                {
                    let default_inputs = info
                        .default_inputs
                        .range(values.len()..)
                        .map(|(&slot, inputs)| (slot, inputs.clone()))
                        .collect();
                    values.extend(defaults);
                    return ExpandedArguments {
                        values,
                        evaluation_order: Vec::new(),
                        default_inputs,
                        piped_slot,
                        has_declaration_slots: true,
                    };
                }
            }
        }
    }
    if !has_call_names {
        if let Some((name, span, _)) = args.iter().find_map(named_argument) {
            violations.push(TypecheckViolation::named_arg_indirect(span, name));
        }
    }
    ExpandedArguments {
        values,
        evaluation_order: Vec::new(),
        default_inputs: BTreeMap::new(),
        piped_slot,
        has_declaration_slots: has_call_names,
    }
}

fn builtin_parameter_names(callee: &str) -> Option<&'static [Option<&'static str>]> {
    match callee {
        "embedded_dsl" => Some(&[
            Some("dsl_id"),
            Some("start"),
            Some("end"),
            Some("parser"),
            Some("mode"),
        ]),
        _ => None,
    }
}

fn named_argument(arg: &Expr) -> Option<(&str, Span, &Expr)> {
    let ExprKind::Assign { target, value } = &arg.kind else {
        return None;
    };
    Some((expr_ident_name(target)?, target.span, value))
}

/// Assigns explicit expressions to parameters without discarding their source positions.
fn reorder_named_arguments(
    values: &[Expr],
    names: &[Option<&str>],
    defaults: &[Option<Expr>],
    default_inputs: &BTreeMap<usize, Vec<usize>>,
    positions: ArgumentPositions,
    violations: &mut Vec<TypecheckViolation>,
) -> Option<ExpandedArguments> {
    let ArgumentPositions {
        implicit,
        piped: piped_position,
        backward: backward_position,
    } = positions;
    if backward_position.is_none() && !values.iter().any(|arg| named_argument(arg).is_some()) {
        return None;
    }

    let mut slots: Vec<Option<(&Expr, usize)>> = vec![None; names.len()];
    let mut next_position = 0;
    let mut invalid = false;
    for (position, arg) in values.iter().enumerate() {
        let (slot, value, span) = if let Some((_, operator)) =
            backward_position.filter(|(index, _)| *index == position)
        {
            let Some(last) = names.len().checked_sub(1).filter(|&last| last >= implicit) else {
                violations.push(TypecheckViolation::backward_pipe_no_parameter(operator));
                return None;
            };
            (last, arg, arg.span)
        } else if let Some((name, span, value)) = named_argument(arg) {
            let Some(slot) = names
                .iter()
                .enumerate()
                .skip(implicit)
                .find_map(|(slot, candidate)| (*candidate == Some(name)).then_some(slot))
            else {
                let available = names
                    .iter()
                    .skip(implicit)
                    .flatten()
                    .map(|name| (*name).to_owned())
                    .collect::<Vec<_>>();
                violations.push(TypecheckViolation::named_arg_unknown(
                    span, name, &available,
                ));
                invalid = true;
                continue;
            };
            (slot, value, span)
        } else {
            let slot = next_position;
            next_position += 1;
            (slot, arg, arg.span)
        };
        let Some(destination) = slots.get_mut(slot) else {
            invalid = true;
            continue;
        };
        if let Some((_, previous)) = destination {
            let name = names[slot]
                .map(str::to_owned)
                .unwrap_or_else(|| (slot + 1).to_string());
            let mut violation = TypecheckViolation::named_arg_duplicate(span, name);
            let mut note = ViolationNote::plain("先に指定した実引数です。");
            note.span = Some(values[*previous].span);
            violation.notes.push(note);
            violations.push(violation);
            invalid = true;
        } else {
            *destination = Some((value, position));
        }
    }
    if invalid {
        return None;
    }
    let (values, positions): (Vec<_>, Vec<_>) = slots
        .into_iter()
        .enumerate()
        .map(|(slot, argument)| match argument {
            Some((value, position)) => Some((value.clone(), Some(position))),
            None => Some((defaults.get(slot)?.as_ref()?.clone(), None)),
        })
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .unzip();

    // Keep the existing placement of default arguments. Only explicit expressions exchange
    // evaluation positions; their argument slots stay fixed for binding and dispatch.
    let explicit_slots = positions
        .iter()
        .enumerate()
        .filter_map(|(slot, position)| position.map(|position| (slot, position)))
        .collect::<Vec<_>>();
    let mut ordered = explicit_slots.clone();
    ordered.sort_by_key(|&(_, position)| position);
    let mut evaluation_order = (0..values.len()).collect::<Vec<_>>();
    for ((position, _), (slot, _)) in explicit_slots.into_iter().zip(ordered) {
        evaluation_order[position] = slot;
    }
    if evaluation_order.iter().copied().eq(0..values.len()) {
        evaluation_order.clear();
    }
    Some(ExpandedArguments {
        values,
        evaluation_order,
        has_declaration_slots: true,
        piped_slot: piped_position.and_then(|position| {
            positions
                .iter()
                .position(|candidate| *candidate == Some(position))
        }),
        default_inputs: positions
            .iter()
            .enumerate()
            .filter_map(|(slot, position)| {
                if position.is_some() {
                    return None;
                }
                Some((slot, default_inputs.get(&slot)?.clone()))
            })
            .collect(),
    })
}

// Unwrap named values into expressions and keep lambdas as placeholders until the expected type is known. Recurse in argument order.
// Keep boxing TypedExprDraft to limit the size of recursive stack frames.
#[allow(clippy::vec_box)]
pub(super) fn infer_initial(
    expanded_args: &[Expr],
    mut receiver: Option<Box<TypedExprDraft>>,
    param_types: &[Type],
    state: &mut InferState<'_, '_>,
) -> Vec<Box<TypedExprDraft>> {
    expanded_args
        .iter()
        .enumerate()
        .map(|(index, arg)| {
            receiver
                .take()
                .unwrap_or_else(|| infer_initial_argument(arg, param_types.get(index), state))
        })
        .collect()
}

pub(super) fn infer_initial_argument(
    arg: &Expr,
    expected: Option<&Type>,
    state: &mut InferState<'_, '_>,
) -> Box<TypedExprDraft> {
    let arg = match &arg.kind {
        ExprKind::Assign { target, value } if expr_ident_name(target).is_some() => value,
        _ => arg,
    };
    if let ExprKind::Lambda {
        params,
        ret_type,
        body,
        arrow,
    } = &arg.kind
    {
        let expected_count = expected.and_then(|ty| match state.solver.substitution().apply(ty) {
            Type::Arrow { parameters, .. } => Some(parameters.len()),
            _ => None,
        });
        let params = &*untuple_arrow_parameters(params, *arrow, expected_count);
        return Box::new(placeholder_lambda_expr(
            arg,
            params,
            ret_type.as_ref(),
            body,
            state.context.type_generics,
            state.env,
            state.var_gen,
            state.violations,
        ));
    }
    match expected {
        Some(ty) => Box::new(infer_expr_with_expected(arg, Some(ty), state)),
        None => infer_expr_boxed(arg, state),
    }
}
