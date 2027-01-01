//! Monomorphizes generic functions that use owned types, numbers, or type memory based on their resolved calls.

use super::*;
use reml_mir::rewrite_type_identifiers;
use std::collections::VecDeque;

/// ラムダを生成する本体と、生成されるラムダの両方が型レイアウトに触れない場合だけ、
/// LLVMの隠しレイアウト引数を除く。呼び出しと定義に同じ判定を反映する。
pub(crate) fn omit_unused_factory_layouts(functions: &mut [MirFunction]) {
    let generic_symbols: HashSet<String> = functions
        .iter()
        .filter(|function| !function.generic_layout_params.is_empty())
        .map(|function| function.name.clone())
        .collect();
    let concrete_symbols: HashSet<String> = functions
        .iter()
        .filter(|function| {
            function.generic_layout_params.is_empty() && function.ffi_calls.is_empty()
        })
        .map(|function| function.name.clone())
        .collect();
    for function in functions {
        if layout_independent_factory(function, &generic_symbols, &concrete_symbols) {
            function.generic_layout_params.clear();
            function.specializable_result = None;
        }
    }
}

fn layout_independent_factory(
    function: &MirFunction,
    generic_symbols: &HashSet<String>,
    concrete_symbols: &HashSet<String>,
) -> bool {
    if function.generic_layout_params.is_empty()
        || function
            .specializable_result
            .as_deref()
            .and_then(instantiated_function_type)
            .is_none()
        || function
            .param_type_tokens
            .iter()
            .any(|ty| ty.contains('\''))
        || function.specialize_for_memory_only
        || !function.ffi_calls.is_empty()
        || function.generic_layout_params.iter().any(|layout| {
            layout.copy_witness_param.is_some() || layout.copy_witness_trait.is_some()
        })
    {
        return false;
    }
    let mut locals: HashSet<&str> = function
        .param_names
        .iter()
        .flatten()
        .map(String::as_str)
        .collect();
    let mut returns_closure = false;
    for expr in &function.exprs {
        match &expr.kind {
            MirExprKind::Lambda {
                params, captures, ..
            } => {
                if captures
                    .iter()
                    .any(|capture| capture.mutable || capture.ty.contains('\''))
                {
                    return false;
                }
                returns_closure = true;
                locals.extend(params.iter().map(|param| param.name.as_str()));
            }
            MirExprKind::Block { statements, .. } => {
                for statement in statements {
                    if let MirStmtKind::Let { pattern, .. } = &statement.kind {
                        match &pattern.kind {
                            MirPatternKind::Var { name } => {
                                locals.insert(name);
                            }
                            MirPatternKind::Wildcard => {}
                            _ => return false,
                        }
                    }
                }
            }
            _ => {}
        }
    }
    let by_id: HashMap<_, _> = function.exprs.iter().map(|expr| (expr.id, expr)).collect();
    let (closed_calls, closed_callees): (HashSet<_>, HashSet<_>) = function
        .exprs
        .iter()
        .filter_map(|expr| {
            closed_call_callee(expr, &by_id, concrete_symbols).map(|callee| (expr.id, callee))
        })
        .unzip();
    returns_closure
        && function.exprs.iter().all(|expr| {
            if expr.runtime_call_id.is_some()
                || (expr.std_api_id.is_some()
                    && !closed_calls.contains(&expr.id)
                    && !closed_callees.contains(&expr.id))
            {
                return false;
            }
            match &expr.kind {
                MirExprKind::Identifier { summary } => extract_local_name_from_summary(summary)
                    .is_some_and(|name| {
                        (locals.contains(name.as_str()) || closed_callees.contains(&expr.id))
                            && !generic_symbols.contains(&name)
                            && reml_contracts::target_layout::MemoryLayoutQuery::parse(&name)
                                .is_none()
                    }),
                MirExprKind::Call { .. } => closed_calls.contains(&expr.id),
                MirExprKind::Literal { .. }
                | MirExprKind::Lambda { .. }
                | MirExprKind::Block { .. }
                | MirExprKind::IfElse { .. }
                | MirExprKind::Return { .. }
                | MirExprKind::Tuple { .. }
                | MirExprKind::Record { .. } => true,
                MirExprKind::Binary { left, right, .. } => [left, right].iter().all(|operand| {
                    by_id
                        .get(operand)
                        .is_some_and(|expr| matches!(expr.ty.as_str(), "bool" | "i1" | "i64"))
                }),
                _ => false,
            }
        })
}

/// 具体型だけの静的な呼び出しには、生成関数の型引数のレイアウトを渡さない。
fn closed_call_callee(
    call: &MirExpr,
    expressions: &HashMap<MirExprId, &MirExpr>,
    concrete_symbols: &HashSet<String>,
) -> Option<MirExprId> {
    let MirExprKind::Call { callee, args } = &call.kind else {
        return None;
    };
    let target = expressions.get(callee)?;
    let MirExprKind::Identifier { summary } = &target.kind else {
        return None;
    };
    let closed = |expr: &MirExpr| !expr.ty.contains('\'') && !expr.ty.contains("Unknown");
    if !closed(call)
        || !closed(target)
        || !args
            .iter()
            .all(|arg| expressions.get(arg).is_some_and(|expr| closed(expr)))
    {
        return None;
    }
    let name = extract_local_name_from_summary(summary)?;
    let standard = target.std_api_id.is_some() && target.std_api_id == call.std_api_id;
    (standard || concrete_symbols.contains(&name)).then_some(*callee)
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn erased_factory_retains_layouts_if_a_value_can_observe_them() {
        let variable = "'t7";
        let mut factory = MirFunction::new("make_id", "ccc");
        factory.specializable_result = Some(format!("({variable}) -> {variable}"));
        factory
            .generic_layout_params
            .push(reml_mir::MirGenericLayoutParam {
                schema_version: "reml.generic-layout-param/1".into(),
                type_variable: variable.into(),
                copy_witness_param: None,
                copy_witness_trait: None,
                dictionary_params: Vec::new(),
            });
        let result = factory.specializable_result.clone().unwrap();
        factory = factory.with_exprs(
            Some(1),
            vec![
                MirExpr {
                    id: 0,
                    span: None,
                    ty: variable.into(),
                    std_api_id: None,
                    runtime_call_id: None,
                    kind: MirExprKind::Identifier {
                        summary: "value".into(),
                    },
                },
                MirExpr {
                    id: 1,
                    span: None,
                    ty: result,
                    std_api_id: None,
                    runtime_call_id: None,
                    kind: MirExprKind::Lambda {
                        params: vec![MirLambdaParam {
                            name: "value".into(),
                            ty: variable.into(),
                        }],
                        body: 0,
                        captures: vec![],
                    },
                },
            ],
        );
        let mut free = factory.clone();
        omit_unused_factory_layouts(std::slice::from_mut(&mut free));
        assert!(free.generic_layout_params.is_empty());

        let print = StdApiId::from_canonical_path("std.io.print.println");
        let mut with_output = factory.clone();
        with_output.exprs.extend([
            MirExpr {
                id: 2,
                span: None,
                ty: "(Str) -> ()".into(),
                std_api_id: Some(print),
                runtime_call_id: None,
                kind: MirExprKind::Identifier {
                    summary: "println".into(),
                },
            },
            MirExpr {
                id: 3,
                span: None,
                ty: "Str".into(),
                std_api_id: None,
                runtime_call_id: None,
                kind: MirExprKind::Literal {
                    summary: "\"called\"".into(),
                },
            },
            MirExpr {
                id: 4,
                span: None,
                ty: "()".into(),
                std_api_id: Some(print),
                runtime_call_id: None,
                kind: MirExprKind::Call {
                    callee: 2,
                    args: vec![3],
                },
            },
        ]);
        let mut concrete_output = with_output.clone();
        omit_unused_factory_layouts(std::slice::from_mut(&mut concrete_output));
        assert!(concrete_output.generic_layout_params.is_empty());

        with_output.exprs[2].ty = format!("({variable}) -> ()");
        with_output.exprs[4].kind = MirExprKind::Call {
            callee: 2,
            args: vec![0],
        };
        omit_unused_factory_layouts(std::slice::from_mut(&mut with_output));
        assert_eq!(with_output.generic_layout_params.len(), 1);

        factory.exprs[0].kind = MirExprKind::Identifier {
            summary: format!("type(MemoryLayout<{variable}>)::size"),
        };
        omit_unused_factory_layouts(std::slice::from_mut(&mut factory));
        assert_eq!(factory.generic_layout_params.len(), 1);
    }
}

#[derive(Clone, Debug)]
pub(super) struct InstanceAbi {
    pub(super) name: String,
    pub(super) params: Vec<String>,
    pub(super) param_type_tokens: Vec<String>,
    pub(super) result: String,
}

#[derive(Debug, Default)]
pub(super) struct GenericInstances {
    return_type_tokens: HashMap<String, String>,
    layout_queries: super::layout_queries::LayoutQueries,
    /// トレイトの実装の関数が返す型。
    implementation_results: HashMap<String, String>,
    templates: HashMap<String, MirFunction>,
    ordering_templates: HashSet<String>,
    /// 型引数が `int` か `float` のときだけ複製する関数。
    numeric_templates: HashSet<String>,
    /// C ポインタの先を型引数の型で読み書きするか、その幅で移動する関数と、それを呼ぶ総称関数。
    pointer_accesses: HashSet<String>,
    instances: HashMap<(String, Vec<String>), InstanceAbi>,
    names: HashSet<String>,
    internal_symbols: HashSet<String>,
    pending: VecDeque<(MirFunction, Vec<(String, usize)>)>,
    /// 生成中の関数を呼び出した側の、関数名と型引数の長さ。
    ancestry: Vec<(String, usize)>,
    next_name: usize,
}

impl GenericInstances {
    pub(super) fn register(&mut self, functions: &[MirFunction], native: bool) {
        self.layout_queries
            .extend(super::layout_queries::collect(functions));
        self.collect_pointer_accesses(functions);
        self.return_type_tokens
            .extend(functions.iter().filter_map(|function| {
                let token = function.return_type_token.as_ref()?;
                (!function.generic_layout_params.is_empty())
                    .then(|| (function.name.clone(), token.clone()))
            }));
        self.implementation_results
            .extend(functions.iter().filter_map(|function| {
                let token = function.return_type_token.as_ref()?;
                function
                    .name
                    .contains("impl__")
                    .then(|| (function.name.clone(), token.clone()))
            }));
        for function in functions {
            if function.specializable_result.is_none() {
                continue;
            }
            let ordinary = !function.specialize_for_memory_only
                && function.ffi_calls.is_empty()
                && (native || needs_logging_witness(function));
            if !ordinary && !(native && self.uses_type_memory(&function.name)) {
                if !native {
                    continue;
                }
                self.numeric_templates.insert(function.name.clone());
            }
            self.templates
                .insert(function.name.clone(), function.clone());
        }
        let numeric_only = &self.numeric_templates;
        let templates = || {
            self.templates
                .iter()
                .filter(|(name, _)| !numeric_only.contains(*name))
        };
        self.ordering_templates
            .extend(templates().filter_map(|(name, function)| {
                let uses_compare = function.exprs.iter().any(|expr| {
                    matches!(&expr.kind, MirExprKind::Binary { operator, .. }
                    if operator == "__reml_compare_order")
                });
                uses_compare.then(|| name.clone())
            }));
        if !self.ordering_templates.is_empty() {
            // ジェネリック関数を経由する呼び出しにもキーの具体型を引き継ぐ。
            loop {
                let names = templates()
                    .filter_map(|(name, function)| {
                        let calls_compare = function.exprs.iter().any(|expr| {
                            let MirExprKind::Identifier { summary } = &expr.kind else {
                                return false;
                            };
                            extract_local_name_from_summary(summary)
                                .is_some_and(|callee| self.ordering_templates.contains(&callee))
                        });
                        (calls_compare && !self.ordering_templates.contains(name))
                            .then(|| name.clone())
                    })
                    .collect::<Vec<_>>();
                if names.is_empty() {
                    break;
                }
                self.ordering_templates.extend(names);
            }
        }
    }

    fn collect_pointer_accesses(&mut self, functions: &[MirFunction]) {
        loop {
            let found = functions
                .iter()
                .filter(|function| {
                    !function.generic_layout_params.is_empty()
                        && !self.pointer_accesses.contains(&function.name)
                        && function.exprs.iter().any(|expr| {
                            let MirExprKind::Identifier { summary } = &expr.kind else {
                                return false;
                            };
                            super::c_structs::accesses_type_parameter(expr)
                                || extract_local_name_from_summary(summary)
                                    .is_some_and(|callee| self.pointer_accesses.contains(&callee))
                        })
                })
                .map(|function| function.name.clone())
                .collect::<Vec<_>>();
            if found.is_empty() {
                return;
            }
            self.pointer_accesses.extend(found);
        }
    }

    /// 型引数の型でメモリを読み書きするか、その大きさを調べる関数か。
    fn uses_type_memory(&self, name: &str) -> bool {
        self.pointer_accesses.contains(name) || self.layout_queries.contains_key(name)
    }

    pub(super) fn contains(&self, name: &str) -> bool {
        self.names.contains(name)
    }

    pub(super) fn mark_internal(&mut self, functions: &[LlvmFunction]) {
        self.internal_symbols
            .extend(functions.iter().map(|function| function.name.clone()));
    }

    pub(super) fn is_internal_symbol(&self, symbol: &str) -> bool {
        self.internal_symbols.contains(symbol)
    }

    pub(super) fn next(&mut self) -> Option<MirFunction> {
        let (function, ancestry) = self.pending.pop_front()?;
        self.ancestry = ancestry;
        Some(function)
    }

    fn select(
        &mut self,
        name: &str,
        signature: &str,
        direct_arg_count: Option<usize>,
        ssa: &LlvmBuilder,
    ) -> Option<InstanceAbi> {
        let template = self.templates.get(name)?;
        let declared_result = template.specializable_result.as_deref()?;
        let (mut params, result) = instantiated_function_type(signature)?;
        if params.len() < template.param_type_tokens.len() {
            // The callee type is the public function type. Only direct calls that pass a dictionary use the trailing MIR arguments.
            let count =
                direct_arg_count.filter(|count| *count == template.param_type_tokens.len())?;
            let start = params.len();
            for (param, ty) in template.param_names[start..]
                .iter()
                .zip(&template.param_type_tokens[start..count])
            {
                if !param
                    .as_deref()
                    .is_some_and(|name| name.starts_with("__dict__"))
                    || ty != "i64"
                {
                    return None;
                }
                params.push(ty.clone());
            }
        }
        if params.len() != template.param_type_tokens.len() || signature.contains('\'') {
            return None;
        }
        let types = template
            .param_type_tokens
            .iter()
            .map(String::as_str)
            .zip(params.iter().map(String::as_str))
            .chain(std::iter::once((declared_result, result)))
            .collect::<Vec<_>>();
        let bindings = template
            .generic_layout_params
            .iter()
            .map(|param| {
                let variable = param.type_variable.as_str();
                types.iter().find_map(|(formal, actual)| {
                    infer_type_variable_binding(formal, actual, variable)
                        .map(|actual| (variable, actual))
                })
            })
            .collect::<Option<BTreeMap<_, _>>>()?;
        let ordinary = !template.specialize_for_memory_only
            && !self.numeric_templates.contains(name)
            && (bindings.values().any(|ty| is_owned_instance_type(ty, ssa))
                || self.ordering_templates.contains(name)
                || needs_logging_witness(template)
                || has_operator_dictionary(template)
                || template.param_names.iter().any(|name| {
                    name.as_deref()
                        .is_some_and(crate::integration::is_collector_dictionary_parameter)
                }));
        if !ordinary
            && !self.uses_type_memory(name)
            && !benefits_from_unboxed_numbers(bindings.values(), ssa)
        {
            return None;
        }
        let replace = |ty: &str| rewrite_type_identifiers(ty, |name| bindings.get(name).cloned());
        if !types
            .iter()
            .all(|(formal, actual)| replace(formal) == *actual)
        {
            return None;
        }
        let key = (name.to_owned(), bindings.values().cloned().collect());
        if let Some(instance) = self.instances.get(&key) {
            return Some(instance.clone());
        }
        // 型引数が短くなる再帰は必ず終わる。条件付きの実装は、入れ子の型をたどるたびに短くなる。
        let size = bindings.values().map(String::len).sum::<usize>();
        if self
            .ancestry
            .iter()
            .any(|(ancestor, ancestor_size)| ancestor == name && *ancestor_size <= size)
        {
            // 読み書きをしない関数は、複製しなくても受け取ったレイアウトと箱で動く。
            if !ordinary && !self.pointer_accesses.contains(name) {
                return None;
            }
            ssa.record_recovery_error(
                "backend.generic_layout.polymorphic_recursion",
                "同じ具体型への再帰呼び出し",
                signature,
                "単相化中に異なる具体型で再帰する呼び出しは未対応です",
            );
            return None;
        }

        let mut function = template.clone();
        loop {
            function.name = format!("__reml_specialized_{}", self.next_name);
            self.next_name += 1;
            if !ssa.function_names.contains(&function.name) {
                break;
            }
        }
        function.is_public = false;
        function.specializable_result = None;
        function.return_type_token = Some(result.to_owned());
        function.generic_layout_params.clear();
        function.param_type_tokens = params;
        function.params = function
            .param_type_tokens
            .iter()
            .map(|ty| ssa.type_mapping.value_type(ty))
            .collect();
        let return_type = ssa.type_mapping.value_type(result);
        let llvm_return_type = ssa.type_mapping.layout_of(&return_type).description;
        function.ret = Some(return_type);
        for expr in &mut function.exprs {
            specialize_expr(expr, &replace);
        }
        let targets = template
            .generic_layout_params
            .iter()
            .flat_map(|layout| {
                let target = bindings.get(layout.type_variable.as_str());
                layout
                    .dictionary_params
                    .iter()
                    .filter_map(move |dictionary| Some((dictionary.as_str(), target?)))
            })
            .collect::<HashMap<_, _>>();
        select_dictionary_arms(
            &mut function.exprs,
            bindings.values(),
            &targets,
            &self.implementation_results,
            &ssa.type_mapping,
        );
        for types in function.callable_layout_types.values_mut() {
            for ty in types {
                *ty = replace(ty);
            }
        }
        for layout in function.factory_layouts.values_mut() {
            if let MirFactoryLayout::Instantiation { types } = layout {
                for ty in types.iter_mut().flatten() {
                    *ty = replace(ty);
                }
            }
        }

        let abi = InstanceAbi {
            name: function.name.clone(),
            params: function
                .params
                .iter()
                .map(|ty| ssa.type_mapping.layout_of(ty).description)
                .collect(),
            param_type_tokens: function.param_type_tokens.clone(),
            result: llvm_return_type,
        };
        self.names.insert(abi.name.clone());
        self.instances.insert(key, abi.clone());
        let mut ancestry = self.ancestry.clone();
        ancestry.push((name.to_owned(), size));
        self.pending.push_back((function, ancestry));
        Some(abi)
    }
}

/// 型引数に `int` か `float` があり、箱に入れない利点がほかの型で打ち消されないか。
///
/// `Buffer` やクロージャに専用の受け渡しがあるのは `int` と `float` だけである。小さい `struct` や
/// 幅の違う整数を値で扱うと、読むたびに箱から出し、渡すたびに箱を作り直すので、かえって遅くなる。
fn benefits_from_unboxed_numbers<'a>(
    bindings: impl Iterator<Item = &'a String>,
    ssa: &LlvmBuilder,
) -> bool {
    let mut numeric = false;
    for ty in bindings {
        if ssa.is_unboxed_value(ty) {
            return false;
        }
        match ssa.type_mapping.value_type(ty) {
            RemlType::I64 | RemlType::F64 => numeric = true,
            RemlType::Char
            | RemlType::I8
            | RemlType::I16
            | RemlType::I32
            | RemlType::U8
            | RemlType::U16
            | RemlType::U32
            | RemlType::U64
            | RemlType::F32
            | RemlType::MemorySize
            | RemlType::MemoryOffset
            | RemlType::MemoryAddress
            | RemlType::CSize
            | RemlType::CPtrDiff
            | RemlType::CInteger(_) => return false,
            _ => {}
        }
    }
    numeric
}

/// 演算子の制約を持つ関数か。同じ命令で複数の型を計算できないため、型ごとに生成する。
fn has_operator_dictionary(function: &MirFunction) -> bool {
    function
        .param_names
        .iter()
        .flatten()
        .any(|parameter| is_operator_dictionary(parameter))
}

fn is_operator_dictionary(parameter: &str) -> bool {
    parameter.strip_prefix("__dict__").is_some_and(|name| {
        let name = name.split_once("__").map_or(name, |(name, _)| name);
        matches!(name, "Add" | "Sub" | "Mul" | "Div" | "Rem" | "Neg")
    })
}

/// 辞書で実装を選ぶ分岐から、決まった型では選ばれない実装を除く。
///
/// 残すと、文字列を数値の関数へ渡すような成り立たないコードを生成することになる。
/// `targets` は、辞書の名前から、その辞書が実装を選ぶ型。
fn select_dictionary_arms<'a>(
    exprs: &mut [MirExpr],
    bindings: impl Iterator<Item = &'a String>,
    targets: &HashMap<&str, &'a String>,
    results: &HashMap<String, String>,
    mapping: &TypeMappingContext,
) {
    let every_label = bindings.collect::<Vec<_>>();
    let positions: HashMap<MirExprId, usize> = exprs
        .iter()
        .enumerate()
        .map(|(position, expr)| (expr.id, position))
        .collect();
    let expression = |id: &MirExprId| positions.get(id).map(|position| &exprs[*position]);
    let selected = exprs
        .iter()
        .enumerate()
        .filter_map(|(position, expr)| {
            let MirExprKind::Match { target, arms, .. } = &expr.kind else {
                return None;
            };
            let total = arms.len();
            let MirExprKind::Identifier { summary } = &expression(target)?.kind else {
                return None;
            };
            let dictionary = extract_local_name_from_summary(summary)?;
            if !dictionary.starts_with("__dict__") {
                return None;
            }
            // 同じトレイトを求める型引数が2つあっても、この辞書が指すのは一方だけ。
            let target = targets
                .get(dictionary.as_str())
                .copied()
                .filter(|_| !is_operator_dictionary(&dictionary));
            let labels = target.map_or_else(|| every_label.clone(), |target| vec![target]);
            let bindings = labels
                .iter()
                .map(|ty| mapping.value_type(ty))
                .collect::<Vec<_>>();
            // 演算子の制約では、結果の型から対象の型が分かる。
            let result = is_operator_dictionary(&dictionary)
                .then(|| mapping.value_type(&expr.ty))
                .filter(|ty| bindings.contains(ty));
            let callee = |body: &MirExprId| match &expression(body)?.kind {
                MirExprKind::Call { callee, .. } => match &expression(callee)?.kind {
                    MirExprKind::Identifier { summary } => extract_local_name_from_summary(summary),
                    _ => None,
                },
                _ => None,
            };
            let named = arms
                .iter()
                .filter(|arm| {
                    target
                        .zip(callee(&arm.body))
                        .is_some_and(|(target, method)| implements_for(&method, target))
                })
                .collect::<Vec<_>>();
            let arms = if named.is_empty() {
                arms.iter().collect::<Vec<_>>()
            } else {
                named
            };
            // `T.unit()` のように引数から型が分からない呼び出しは、実装が返す型で見分ける。
            let returning = arms
                .iter()
                .filter(|arm| {
                    callee(&arm.body).is_some_and(|name| match results.get(&name) {
                        Some(declared) => {
                            is_instance(declared, &expr.ty)
                                || mapping.value_type(declared) == mapping.value_type(&expr.ty)
                        }
                        // 標準の `Reader` と `Writer` の実装はランタイムにあり、一覧にない。
                        None => name.starts_with("reml_std_io_"),
                    })
                })
                .map(|arm| arm.body)
                .collect::<Vec<_>>();
            let matches_receiver = |arm: &MirMatchArm| {
                let receiver = expression(&arm.body).and_then(|body| match &body.kind {
                    MirExprKind::Call { callee, args } => {
                        Some((expression(args.first()?)?, expression(callee)))
                    }
                    MirExprKind::Binary { right, .. } => Some((expression(right)?, None)),
                    _ => None,
                });
                if let Some(result) = &result {
                    // 演算の枝の型は、演算の結果の型。
                    return expression(&arm.body)
                        .is_some_and(|body| mapping.value_type(&body.ty) == *result);
                }
                receiver.is_some_and(|(receiver, method)| {
                    let ty = method
                        .and_then(|method| implementing_struct(method, mapping))
                        .unwrap_or_else(|| mapping.value_type(&receiver.ty));
                    if receiver.ty.contains('\'') {
                        // 条件付きの実装は、型引数の違う型にも同じ関数を使う。
                        labels.iter().any(|label| is_instance(&receiver.ty, label))
                    } else {
                        bindings.contains(&ty)
                    }
                })
            };
            let mut bodies = arms
                .iter()
                .filter(|arm| returning.is_empty() || returning.contains(&arm.body))
                .filter(|arm| matches_receiver(arm))
                .map(|arm| arm.body)
                .collect::<Vec<_>>();
            if bodies.is_empty() && returning.len() < arms.len() {
                bodies = returning;
            }
            if bodies.is_empty() && arms.len() < total {
                bodies = arms.iter().map(|arm| arm.body).collect();
            }
            let first = callee(bodies.first()?);
            // 同じ実装が、このモジュールの番号と連結時の番号の両方で並ぶことがある。
            let same = bodies.len() == 1
                || first.is_some() && bodies.iter().all(|body| callee(body) == first);
            Some((position, bodies, same))
        })
        .collect::<Vec<_>>();
    for (position, bodies, same) in selected {
        if same {
            exprs[position].kind = MirExprKind::Block {
                statements: Vec::new(),
                tail: bodies.first().copied(),
                defers: Vec::new(),
                defer_lifo: Vec::new(),
            };
        } else if let MirExprKind::Match { arms, lowering, .. } = &mut exprs[position].kind {
            let mut keep = arms
                .iter()
                .map(|arm| bodies.contains(&arm.body))
                .collect::<Vec<_>>();
            if let Some(plan) = lowering
                .as_mut()
                .filter(|plan| plan.arms.len() == keep.len())
            {
                let mut kept = keep.iter();
                plan.arms.retain(|_| kept.next() == Some(&true));
                plan.arm_count = Some(plan.arms.len());
            }
            keep.reverse();
            arms.retain(|_| keep.pop() == Some(true));
        }
    }
}

/// `ty` が、型変数を含む `pattern` に型を当てはめた形か。
fn is_instance(pattern: &str, ty: &str) -> bool {
    let bindings = pattern
        .split(|character: char| !character.is_alphanumeric() && character != '\'')
        .filter(|name| name.starts_with('\''))
        .map(|variable| {
            Some((
                variable,
                infer_type_variable_binding(pattern, ty, variable)?,
            ))
        })
        .collect::<Option<BTreeMap<_, _>>>();
    bindings.is_some_and(|bindings| {
        rewrite_type_identifiers(pattern, |name| bindings.get(name).cloned()) == ty
    })
}

/// 実装の関数名 `モジュール.impl__…__対象__メソッド` が、`ty` の実装のものか。
fn implements_for(function: &str, ty: &str) -> bool {
    let (module, implementation) = match function.split_once(".impl__") {
        Some((module, implementation)) => (
            module.strip_prefix("root.").unwrap_or(module),
            implementation,
        ),
        None => match function.strip_prefix("impl__") {
            Some(implementation) => ("", implementation),
            None => return false,
        },
    };
    implementation.rsplit("__").nth(1).is_some_and(|target| {
        target == ty
            || ty
                .strip_prefix(module)
                .and_then(|name| name.strip_prefix('.'))
                == Some(target)
    })
}

/// 実装の関数名 `モジュール.impl__…__対象__メソッド` から、対象の小さい `struct` の型を求める。
///
/// 枝の式の型は、同じ名前の `struct` が汎用関数の側にもあると、そのモジュールの型になる。
fn implementing_struct(method: &MirExpr, mapping: &TypeMappingContext) -> Option<RemlType> {
    let MirExprKind::Identifier { summary } = &method.kind else {
        return None;
    };
    let function = extract_local_name_from_summary(summary)?;
    let (module, implementation) = function.split_once(".impl__")?;
    let module = module.strip_prefix("root.").unwrap_or(module);
    let target = implementation.rsplit("__").nth(1)?;
    let name = if target.contains('.') {
        target.to_owned()
    } else {
        format!("{module}.{target}")
    };
    mapping.small_struct(&name)?;
    Some(mapping.value_type(&name))
}

fn needs_logging_witness(function: &MirFunction) -> bool {
    function.param_names.iter().flatten().any(|parameter| {
        matches!(
            parameter.as_str(),
            "__dict__LogValue" | "__dict__IntoDiagnostic"
        )
    })
}

impl LlvmBuilder {
    /// `function` が、型引数 `variable` のレイアウトを調べるか。
    pub(super) fn queries_layout(&self, function: &str, variable: &str) -> bool {
        self.generic_instances
            .borrow()
            .layout_queries
            .get(function)
            .is_some_and(|variables| variables.contains(variable))
    }

    /// 型の決まった呼び出しなのに、読み書きする関数を複製できない場合はビルドを止める。
    pub(super) fn check_pointer_access_instance(&self, call_name: &str, concrete: &str) {
        let instances = self.generic_instances.borrow();
        // 複製元の本体は呼ばれない。その関数を呼ぶ側で調べる。
        let in_template = [&self.current_function_name, &self.source_function_name]
            .iter()
            .any(|name| instances.pointer_accesses.contains(name.as_str()));
        if in_template || concrete.contains('\'') || !instances.pointer_accesses.contains(call_name)
        {
            return;
        }
        self.record_recovery_error(
            "backend.c_pointer.generic_access_unsupported",
            "型ごとに複製できる総称関数",
            concrete,
            &format!(
                "`{call_name}` は C ポインタの先を型引数の型で扱いますが、型 `{concrete}` 用に複製できません。型を決めた関数に書き直してください"
            ),
        );
    }

    pub(super) fn generic_result_type(&self, name: &str) -> Option<String> {
        self.generic_instances
            .borrow()
            .return_type_tokens
            .get(name)
            .cloned()
    }

    pub(super) fn select_generic_instance(
        &self,
        name: &str,
        signature: &str,
    ) -> Option<InstanceAbi> {
        self.generic_instances
            .borrow_mut()
            .select(name, signature, None, self)
    }

    pub(super) fn select_direct_generic_instance(
        &self,
        name: &str,
        signature: &str,
        arg_count: usize,
    ) -> Option<InstanceAbi> {
        self.generic_instances
            .borrow_mut()
            .select(name, signature, Some(arg_count), self)
    }
}

fn is_owned_instance_type(ty: &str, ssa: &LlvmBuilder) -> bool {
    matches!(ty, "Str" | "String")
        || ssa.is_unboxed_value(ty)
        || ssa.ctor_registry.owns_sync(ty)
        || ssa.is_inline_owned_aggregate(ty)
        || ssa.record_layout_for(ty).is_some()
        || labeled_record_fields(ty).is_some()
}

fn specialize_expr(expr: &mut MirExpr, replace: &impl Fn(&str) -> String) {
    expr.ty = replace(&expr.ty);
    match &mut expr.kind {
        MirExprKind::Block { statements, .. } => {
            for statement in statements {
                if let MirStmtKind::Let { pattern, .. } = &mut statement.kind {
                    specialize_pattern(pattern, replace);
                }
            }
        }
        MirExprKind::Match { arms, lowering, .. } => {
            for arm in arms {
                specialize_pattern(&mut arm.pattern, replace);
            }
            if let Some(plan) = lowering {
                if let Some(ty) = &mut plan.target_type {
                    *ty = replace(ty);
                }
            }
        }
        MirExprKind::Lambda {
            params, captures, ..
        } => {
            for param in params {
                param.ty = replace(&param.ty);
            }
            for capture in captures {
                capture.ty = replace(&capture.ty);
            }
        }
        MirExprKind::Record {
            type_name: Some(name),
            ..
        } => *name = replace(name),
        MirExprKind::Identifier { summary } => super::layout_queries::specialize(summary, replace),
        _ => {}
    }
}

fn specialize_pattern(pattern: &mut MirPattern, replace: &impl Fn(&str) -> String) {
    if let Some(ty) = &mut pattern.ty {
        *ty = replace(ty);
    }
    match &mut pattern.kind {
        MirPatternKind::Tuple { elements }
        | MirPatternKind::Or { variants: elements }
        | MirPatternKind::Constructor { args: elements, .. } => {
            for element in elements {
                specialize_pattern(element, replace);
            }
        }
        MirPatternKind::Record { fields, .. } => {
            for field in fields {
                if let Some(value) = &mut field.value {
                    specialize_pattern(value, replace);
                }
            }
        }
        MirPatternKind::Binding { pattern, .. } => specialize_pattern(pattern, replace),
        MirPatternKind::Slice(slice) => {
            for element in slice.head.iter_mut().chain(&mut slice.tail) {
                specialize_pattern(element, replace);
            }
        }
        MirPatternKind::Range { start, end, .. } => {
            for bound in start.iter_mut().chain(end) {
                specialize_pattern(bound, replace);
            }
        }
        MirPatternKind::Active(active) => {
            if let Some(argument) = &mut active.argument {
                specialize_pattern(argument, replace);
            }
        }
        _ => {}
    }
}
