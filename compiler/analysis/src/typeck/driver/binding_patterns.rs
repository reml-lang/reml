//! 網羅性が必要な値束縛の検査。

use super::*;

pub(super) fn validate(pattern: &Pattern, ty: &Type, state: &mut InferState<'_, '_>) {
    let previous_violations = state.violations.len();
    detect_duplicate_bindings(pattern, state.violations);
    validate_pattern_against_type(pattern, ty, state.env, state.var_gen, state.violations);
    if state.violations.len() == previous_violations
        && !covers(
            std::slice::from_ref(ty),
            vec![vec![Some(pattern)]],
            state.env,
        )
    {
        state
            .violations
            .push(TypecheckViolation::pattern_binding_refutable(pattern.span));
    }
}

pub(super) fn validate_alternative_bindings(
    variants: &[Pattern],
    ty: &Type,
    env: &TypeEnv,
    var_gen: &mut TypeVarGen,
    violations: &mut Vec<TypecheckViolation>,
) {
    let Some((first, rest)) = variants.split_first() else {
        return;
    };
    let mut collect = |pattern: &Pattern, violations: &mut Vec<TypecheckViolation>| {
        let mut scope = env.enter_scope();
        bind_pattern_to_env_with_type_inner(pattern, ty, &mut scope, var_gen, violations);
        scope
            .local_binding_types()
            .map(|(name, ty)| (name.to_owned(), ty.clone()))
            .collect::<BTreeMap<_, _>>()
    };
    let expected = collect(first, violations);
    for variant in rest {
        let actual = collect(variant, violations);
        if expected.keys().ne(actual.keys()) {
            let names = |bindings: &BTreeMap<String, Type>| {
                bindings.keys().cloned().collect::<Vec<_>>().join(", ")
            };
            violations.push(TypecheckViolation::pattern_alternative_binding(
                variant.span,
                "pattern.alternative.binding_names",
                "各選択肢は同じ名前を束縛する必要があります。",
                format!(
                    "最初の選択肢の束縛 [{}]、この選択肢の束縛 [{}]。選択肢全体に名前を付ける場合は `(p | q) as name` と書きます。",
                    names(&expected),
                    names(&actual),
                ),
            ));
            continue;
        }
        for (name, expected) in &expected {
            let actual = &actual[name];
            if expected != actual && !is_unknown_type(expected) && !is_unknown_type(actual) {
                violations.push(TypecheckViolation::pattern_alternative_binding(
                    variant.span,
                    "pattern.alternative.binding_type",
                    format!("束縛 `{name}` の型が選択肢間で異なります。"),
                    format!("最初の選択肢では `{expected}`、この選択肢では `{actual}` です。"),
                ));
            }
        }
    }
}

// 列は同時に検査する値、行は許されるパターンの組み合わせ。None はワイルドカード。
type Row<'a> = Vec<Option<&'a Pattern>>;

pub(super) fn covers_payloads(types: &[Type], patterns: &[&[Pattern]], env: &TypeEnv) -> bool {
    let rows = patterns
        .iter()
        .filter(|args| args.len() == types.len())
        .map(|args| args.iter().map(Some).collect())
        .collect();
    covers(types, rows, env)
}

fn covers(types: &[Type], rows: Vec<Row<'_>>, env: &TypeEnv) -> bool {
    if rows.iter().any(|row| row.iter().all(Option::is_none)) {
        return true;
    }
    let Some((ty, tail_types)) = types.split_first() else {
        return false;
    };
    if types.iter().any(provably_uninhabited_payload) {
        return true;
    }
    let mut normalized = Vec::new();
    for row in rows {
        expand_head(row[0], &row[1..], ty, &mut normalized);
    }
    if normalized.is_empty() {
        return false;
    }
    let defaults = normalized
        .iter()
        .filter(|row| row[0].is_none())
        .map(|row| row[1..].to_vec())
        .collect::<Vec<_>>();
    if !defaults.is_empty() && covers(tail_types, defaults, env) {
        return true;
    }

    let check = |fields: &[Type], select: &dyn Fn(&PatternKind) -> Option<Row<'_>>| {
        specialize(fields, tail_types, &normalized, select, env)
    };
    let total_patterns = normalized
        .iter()
        .filter_map(|row| match &row[0]?.kind {
            PatternKind::ActivePattern {
                name,
                is_partial: false,
                ..
            } => Some(name.name.as_str()),
            _ => None,
        })
        .collect::<BTreeSet<_>>();
    for active in total_patterns {
        if let Some((_, payload, false)) = env.lookup_active_pattern(active) {
            if check(std::slice::from_ref(payload), &|kind| match kind {
                PatternKind::ActivePattern {
                    name,
                    argument,
                    is_partial: false,
                } if name.name == active => Some(vec![argument.as_deref()]),
                _ => None,
            }) {
                return true;
            }
        }
    }
    match ty {
        Type::Builtin(BuiltinType::Bool) => [false, true].into_iter().all(|expected| {
            check(&[], &|kind| {
                matches!(kind, PatternKind::Literal(Literal { value: LiteralKind::Bool { value } }) if *value == expected)
                    .then(Vec::new)
            })
        }),
        Type::Builtin(BuiltinType::Unit) => check(&[], &|kind| {
            matches!(kind, PatternKind::Literal(Literal { value: LiteralKind::Unit })).then(Vec::new)
        }),
        Type::App { constructor, arguments } if constructor == "Tuple" => {
            check(arguments, &|kind| match kind {
                PatternKind::Tuple { elements } if elements.len() == arguments.len() => {
                    Some(elements.iter().map(Some).collect())
                }
                _ => None,
            })
        }
        Type::FixedArray { element, length } => {
            covers_slice(*length, element, tail_types, &normalized, env)
        }
        _ => {
            if let Some(constructors) = constructor_payloads(ty, env) {
                return constructors.into_iter().all(|(constructor, arguments)| {
                    check(&arguments, &|kind| match kind {
                        PatternKind::Constructor { name, args, .. }
                            if match_constructor_name(&name.name) == constructor
                                && args.len() == arguments.len() =>
                        {
                            Some(args.iter().map(Some).collect())
                        }
                        _ => None,
                    })
                });
            }
            if let Some(fields) = record_fields(ty, env) {
                let field_types = fields.iter().map(|(_, ty)| ty.clone()).collect::<Vec<_>>();
                return check(&field_types, &|kind| {
                    let PatternKind::Record {
                        fields: written,
                        has_rest,
                        ..
                    } = kind
                    else {
                        return None;
                    };
                    if written.iter().any(|field| !fields.iter().any(|(name, _)| *name == field.key.name)) {
                        return None;
                    }
                    fields
                        .iter()
                        .map(|(name, _)| {
                            written
                                .iter()
                                .find(|field| field.key.name == *name)
                                .map(|field| field.value.as_deref())
                                .or_else(|| has_rest.then_some(None))
                        })
                        .collect()
                });
            }
            if let Some(element) = array_element_type(ty) {
                // 最長パターンの前後に現れる位置が重ならなくなれば、
                // それより長いスライスも同じ列で検査できる。
                let widest = normalized.iter().filter_map(|row| match row[0].map(|pattern| &pattern.kind) {
                    Some(PatternKind::Slice { elements }) => Some(elements.len() as u64),
                    _ => None,
                }).max().unwrap_or(0);
                return (0..=2 * widest + 1).all(|len| covers_slice(len, &element, tail_types, &normalized, env));
            }
            covers_int(ty, tail_types, &normalized, env)
        }
    }
}

fn expand_head<'a>(
    head: Option<&'a Pattern>,
    tail: &[Option<&'a Pattern>],
    ty: &Type,
    rows: &mut Vec<Row<'a>>,
) {
    let mut push = |head| rows.push(std::iter::once(head).chain(tail.iter().copied()).collect());
    match head.map(|pattern| &pattern.kind) {
        None | Some(PatternKind::Wildcard | PatternKind::Var(_)) => push(None),
        Some(PatternKind::Binding { pattern, .. }) => expand_head(Some(pattern), tail, ty, rows),
        Some(PatternKind::Guard { pattern, guard })
            if matches!(
                guard.kind,
                ExprKind::Literal(Literal {
                    value: LiteralKind::Bool { value: true }
                })
            ) =>
        {
            expand_head(Some(pattern), tail, ty, rows);
        }
        Some(PatternKind::Guard { .. }) => {}
        Some(PatternKind::Or { variants }) => {
            for variant in variants {
                expand_head(Some(variant), tail, ty, rows);
            }
        }
        // 型がまだ未解決の分解については、既存の構造検査を適用する。
        Some(PatternKind::Tuple { .. } | PatternKind::Record { .. })
            if is_unknown_type(ty) && head.is_some_and(structural_pattern_is_irrefutable) =>
        {
            push(None)
        }
        _ => push(head),
    }
}

fn specialize<'a>(
    fields: &[Type],
    tail_types: &[Type],
    rows: &[Row<'a>],
    select: impl Fn(&'a PatternKind) -> Option<Row<'a>>,
    env: &TypeEnv,
) -> bool {
    let specialized = rows
        .iter()
        .filter_map(|row| {
            let prefix = match row[0] {
                None => vec![None; fields.len()],
                Some(pattern) => select(&pattern.kind)?,
            };
            Some(prefix.into_iter().chain(row[1..].iter().copied()).collect())
        })
        .collect();
    let types = fields.iter().chain(tail_types).cloned().collect::<Vec<_>>();
    covers(&types, specialized, env)
}

pub(super) fn constructor_payloads(ty: &Type, env: &TypeEnv) -> Option<Vec<(String, Vec<Type>)>> {
    if let Some(inner) = option_inner_type(ty) {
        return Some(vec![
            ("None".into(), Vec::new()),
            ("Some".into(), vec![inner]),
        ]);
    }
    if let Some((ok, err)) = result_inner_types(ty) {
        return Some(vec![("Ok".into(), vec![ok]), ("Err".into(), vec![err])]);
    }
    let Type::App {
        constructor,
        arguments,
    } = ty
    else {
        return None;
    };
    let decl = lookup_type_decl_with_qualified_fallback(env, constructor)?;
    let Some(TypeDeclBody::Sum { variants }) = decl.body.as_ref() else {
        return None;
    };
    let arguments = decl
        .generics
        .iter()
        .cloned()
        .zip(arguments.iter().cloned())
        .collect();
    Some(
        variants
            .iter()
            .map(|variant| {
                let fields = variant
                    .payload
                    .as_ref()
                    .map(|payload| {
                        resolve_payload_types(payload, Some(&arguments), env, &mut Vec::new())
                    })
                    .unwrap_or_default();
                (variant.name.name.clone(), fields)
            })
            .collect(),
    )
}

fn record_fields(ty: &Type, env: &TypeEnv) -> Option<Vec<(String, Type)>> {
    let expanded = expand_type_aliases(ty, env, &mut Vec::new());
    if let Type::Record { fields } = expanded {
        return Some(fields.into_iter().collect());
    }
    let names = record_fields_for_type(env, &expanded)?;
    names
        .into_iter()
        .map(|name| {
            declared_record_field_type(&expanded, &name, env, &mut Vec::new()).map(|ty| (name, ty))
        })
        .collect()
}

fn covers_slice<'a>(
    length: u64,
    element: &Type,
    tail_types: &[Type],
    rows: &[Row<'a>],
    env: &TypeEnv,
) -> bool {
    let positions_for = |kind: &'a PatternKind| match kind {
        PatternKind::Slice { elements } => slice_positions(elements, length),
        _ => None,
    };
    let positions = rows
        .iter()
        .filter_map(|row| row[0])
        .filter_map(|p| positions_for(&p.kind))
        .flat_map(|positions| positions.into_iter().map(|(pos, _)| pos))
        .collect::<BTreeSet<_>>();
    let fields = vec![element.clone(); positions.len()];
    specialize(
        &fields,
        tail_types,
        rows,
        |kind| {
            let written = positions_for(kind)?;
            Some(
                positions
                    .iter()
                    .map(|pos| written.get(pos).copied())
                    .collect(),
            )
        },
        env,
    )
}

fn slice_positions(elements: &[SlicePatternItem], length: u64) -> Option<BTreeMap<u64, &Pattern>> {
    let rest = elements
        .iter()
        .position(|item| matches!(item, SlicePatternItem::Rest { .. }));
    let minimum = (elements.len() - usize::from(rest.is_some())) as u64;
    if length < minimum || (rest.is_none() && length != minimum) {
        return None;
    }
    Some(
        elements
            .iter()
            .enumerate()
            .filter_map(|(index, item)| {
                let SlicePatternItem::Element(pattern) = item else {
                    return None;
                };
                let position = if rest.is_some_and(|rest| index > rest) {
                    length - (elements.len() - index) as u64
                } else {
                    index as u64
                };
                Some((position, pattern))
            })
            .collect(),
    )
}

fn covers_int(ty: &Type, tail_types: &[Type], rows: &[Row<'_>], env: &TypeEnv) -> bool {
    let Some((min, max)) = RangeCoverageTracker::new(ty).domain else {
        return false;
    };
    let mut cuts = BTreeSet::from([min]);
    let mut intervals = Vec::with_capacity(rows.len());
    for row in rows {
        let mut tracker = RangeCoverageTracker::new(ty);
        if let Some(pattern) = row[0] {
            tracker.observe_pattern(pattern, env);
        } else {
            tracker.has_wildcard = true;
        }
        let interval = if tracker.has_wildcard {
            Some((min, max))
        } else {
            tracker.intervals.first().map(|interval| {
                (
                    interval.start.unwrap_or(min).max(min),
                    interval.end.unwrap_or(max).min(max),
                )
            })
        };
        if let Some((start, end)) = interval.filter(|(start, end)| start <= end) {
            cuts.insert(start);
            if end < max {
                cuts.insert(end + 1);
            }
        }
        intervals.push(interval);
    }
    cuts.into_iter().all(|value| {
        let at_value = rows
            .iter()
            .zip(&intervals)
            .filter(|(_, interval)| {
                interval.is_some_and(|(start, end)| (start..=end).contains(&value))
            })
            .map(|(row, _)| row[1..].to_vec())
            .collect();
        covers(tail_types, at_value, env)
    })
}

/// `Point { x, y }` の `Point` がバリアントでなくレコードの型を指すなら、レコードの分解として扱う。
///
/// 構文だけではバリアントと区別できないため、型の宣言がそろってから書き換える。
pub(super) fn name_records(module: &Module, env: &TypeEnv) -> Option<Module> {
    use std::cell::Cell;

    let found = Cell::new(false);
    let mut rewritten = module.clone();
    crate::parser::rewrite_patterns(&mut rewritten, &|pattern| {
        let PatternKind::Constructor { name, args, .. } = &pattern.kind else {
            return;
        };
        let [Pattern {
            kind: PatternKind::Record {
                fields, has_rest, ..
            },
            ..
        }] = args.as_slice()
        else {
            return;
        };
        // `.Box { size }` は、照合する型のバリアントだけを指す。
        if name.name.starts_with("::")
            || env.lookup_type_constructor(&name.name).is_some()
            || lookup_type_decl_with_qualified_fallback(env, &name.name.replace("::", "."))
                .is_none()
        {
            return;
        }
        found.set(true);
        pattern.kind = PatternKind::Record {
            fields: fields.clone(),
            has_rest: *has_rest,
            nominal: Some(name.clone()),
        };
    });
    found.get().then_some(rewritten)
}

/// 型名を付けたレコードのパターンが照合する型。型引数は未定のまま置く。
pub(super) fn named_record_type(
    name: &Ident,
    env: &TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Option<Type> {
    let declaration = lookup_type_decl_with_qualified_fallback(env, &name.name.replace("::", "."))?;
    Some(Type::app(
        declaration.name.clone(),
        declaration
            .generics
            .iter()
            .map(|_| var_gen.fresh_type())
            .collect(),
    ))
}

/// パターンに書いた型名と、照合する値の型が同じかを調べる。
pub(super) fn matches_named_record(
    name: &Ident,
    target: &Type,
    env: &TypeEnv,
    var_gen: &mut TypeVarGen,
    violations: &mut Vec<TypecheckViolation>,
) -> bool {
    let Some(expected) = named_record_type(name, env, var_gen) else {
        return true;
    };
    let same = match (&expected, target) {
        (
            Type::App { constructor, .. },
            Type::App {
                constructor: actual,
                ..
            },
        ) if constructor == actual => true,
        _ => {
            let expected = expand_type_aliases(&expected, env, &mut Vec::new());
            let target = expand_type_aliases(target, env, &mut Vec::new());
            ConstraintSolver::new().unify(expected, target).is_ok()
        }
    };
    if !same {
        violations.push(TypecheckViolation::type_mismatch(
            name.span,
            target.clone(),
            expected,
            Some("パターンの型名を、照合する値の型に合わせてください。".into()),
        ));
    }
    same
}
