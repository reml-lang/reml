//! パッケージから公開する、定義元で評価される引数の既定式。

use super::{
    collect_pattern_binding_names, expression::captures::referenced_parameters,
    semantic_definition_identity, typed, BTreeMap, BTreeSet, DeclKind, DefaultArgInfo, Expr,
    ExprKind, Function, HandlerEntry, HashMap, HashSet, Ident, ImplItem, Module, Param,
    TraitIdentity, TraitObligation, Type, TypeEnv,
};
use crate::typeck::trait_artifact::portable_dependency_default;
use reml_contracts::trait_environment::package_default_code_name;

pub(super) fn trait_method_key(identity: &TraitIdentity, method: &str) -> String {
    format!("{}::method::{method}", identity.canonical_id())
}

pub(super) fn declared_arguments(parameters: &[Param], local: bool) -> DefaultArgInfo {
    DefaultArgInfo {
        names: parameters
            .iter()
            .map(|param| param.call_name().map(|ident| ident.name.clone()))
            .collect(),
        defaults: parameters
            .iter()
            // 参照を含む式は、定義元のコードを登録した経路でだけ補完する。
            .map(|param| {
                param
                    .default
                    .as_ref()
                    .filter(|value| portable_dependency_default(value))
                    .cloned()
            })
            .collect(),
        label_definitions: if local {
            external_label_definitions(parameters)
        } else {
            BTreeMap::new()
        },
        label_module: None,
        default_inputs: BTreeMap::new(),
    }
}

fn external_label_definitions(parameters: &[Param]) -> BTreeMap<usize, super::Span> {
    parameters
        .iter()
        .enumerate()
        .filter_map(|(slot, param)| Some((slot, param.external_label.as_ref()?.span)))
        .collect()
}

pub(super) fn record_editor_labels(
    module: &Module,
    declarations: &HashMap<String, DefaultArgInfo>,
    env: &TypeEnv,
) {
    for info in declarations
        .values()
        .filter(|info| info.label_module.is_none())
    {
        for (&slot, &span) in &info.label_definitions {
            if let Some(name) = &info.names[slot] {
                env.record_editor_argument_label(name, span, span, None);
            }
        }
    }
    for decl in &module.decls {
        let DeclKind::Impl(implementation) = &decl.kind else {
            continue;
        };
        let Some(identity) = implementation
            .trait_ref
            .as_ref()
            .and_then(|reference| env.trait_identity(&reference.name.name))
        else {
            continue;
        };
        for item in &implementation.items {
            let (name, parameters) = match item {
                ImplItem::Function(function) => (&function.name.name, &function.params),
                ImplItem::Decl(decl) => match &decl.kind {
                    DeclKind::Fn { signature } => (&signature.name.name, &signature.params),
                    _ => continue,
                },
            };
            let Some(info) = declarations.get(&trait_method_key(identity, name)) else {
                continue;
            };
            for (&slot, &binding) in &info.label_definitions {
                if let Some(label) = parameters
                    .get(slot)
                    .and_then(|param| param.external_label.as_ref())
                {
                    if info.names[slot].as_deref() == Some(label.name.as_str()) {
                        env.record_editor_argument_label(
                            &label.name,
                            label.span,
                            binding,
                            info.label_module.as_deref(),
                        );
                    }
                }
            }
        }
    }
}

pub(super) fn can_export(function: &Function, default: &Expr) -> bool {
    if function.name.name == "main"
        || function.qualified_name.is_some()
        || portable_dependency_default(default)
    {
        return false;
    }
    !contains(default, |kind| {
        matches!(kind, ExprKind::Return { .. } | ExprKind::Yield { .. })
    })
}

fn contains(default: &Expr, predicate: fn(&ExprKind) -> bool) -> bool {
    let mut found = false;
    super::visit_expr(default, &mut |expr| {
        if found || predicate(&expr.kind) {
            found = true;
        } else if let ExprKind::Handle { handle } = &expr.kind {
            // 共通の走査はハンドラーの対象式をたどる。節の本体も既定式に含まれる。
            found = handle.handler.entries.iter().any(|entry| match entry {
                HandlerEntry::Operation { body, .. } | HandlerEntry::Return { body, .. } => {
                    contains(body, predicate)
                }
            });
        }
    });
    found
}

/// 既定式へ渡す値の位置を、仮引数の宣言順に返す。
pub(super) fn inputs(function: &Function, default: &Expr) -> Option<Vec<usize>> {
    if !can_export(function, default) {
        return None;
    }
    if contains(default, |kind| matches!(kind, ExprKind::For { .. })) {
        return None;
    }
    Some(referenced_inputs(&function.params, default))
}

pub(super) fn referenced_inputs(parameters: &[Param], default: &Expr) -> Vec<usize> {
    let mut positions = HashMap::new();
    for (position, param) in parameters.iter().enumerate() {
        let mut bindings = HashSet::new();
        collect_pattern_binding_names(&param.pattern, &mut bindings);
        positions.extend(bindings.into_iter().map(|name| (name, position)));
    }
    let names = positions.keys().cloned().collect();
    let referenced = referenced_parameters(default, &names);
    referenced
        .iter()
        .map(|name| positions[name])
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

pub(super) fn retain_visible_obligations(obligations: &mut Vec<TraitObligation>, signature: &Type) {
    let visible = signature.free_type_variables();
    obligations.retain(|obligation| {
        obligation
            .target_ty
            .free_type_variables()
            .into_iter()
            .chain(
                obligation
                    .arguments
                    .iter()
                    .flat_map(Type::free_type_variables),
            )
            .all(|variable| visible.contains(&variable))
    });
}

pub(super) fn set_default_call(
    info: &mut DefaultArgInfo,
    slot: usize,
    symbol: String,
    span: super::Span,
    inputs: Vec<usize>,
) {
    info.defaults[slot] = Some(Expr::call(
        Expr::identifier(Ident { name: symbol, span }),
        Vec::new(),
        span,
    ));
    if !inputs.is_empty() {
        info.default_inputs.insert(slot, inputs);
    }
}

pub(super) fn signatures(function: &Function) -> impl Iterator<Item = Function> + '_ {
    function
        .params
        .iter()
        .enumerate()
        .filter_map(|(position, param)| {
            let default = param.default.as_ref()?;
            let inputs = inputs(function, default)?;
            let mut signature = function.clone();
            signature.name.name = package_default_code_name(&function.name.name, position);
            signature.params = inputs
                .into_iter()
                .map(|position| {
                    let mut input = function.params[position].clone();
                    input.default = None;
                    input
                })
                .collect();
            signature.ret_type = param.type_annotation.clone();
            signature.effect = None;
            signature.is_async = false;
            Some(signature)
        })
}

pub(super) fn arguments(function: &Function, module_path: Option<&str>) -> DefaultArgInfo {
    let mut default_inputs = BTreeMap::new();
    DefaultArgInfo {
        defaults: function
            .params
            .iter()
            .enumerate()
            .map(|(position, param)| {
                let default = param.default.as_ref()?;
                if let Some(inputs) = inputs(function, default) {
                    if !inputs.is_empty() {
                        default_inputs.insert(position, inputs);
                    }
                    let symbol = package_default_code_name(&function.name.name, position);
                    let name = module_path
                        .map_or_else(|| symbol.clone(), |path| format!("root.{path}.{symbol}"));
                    let span = param.span;
                    return Some(Expr::call(
                        Expr::identifier(Ident { name, span }),
                        Vec::new(),
                        span,
                    ));
                }
                (module_path.is_none() || portable_dependency_default(default))
                    .then(|| default.clone())
            })
            .collect(),
        default_inputs,
        label_definitions: external_label_definitions(&function.params),
        label_module: module_path.map(str::to_owned),
        names: function
            .params
            .iter()
            .map(|param| param.call_name().map(|ident| ident.name.clone()))
            .collect(),
    }
}

pub(super) fn inherent_defaults(
    function: &Function,
) -> impl Iterator<Item = (usize, &Expr, Vec<usize>)> {
    function
        .params
        .iter()
        .enumerate()
        .filter_map(|(slot, param)| {
            let value = param.default.as_ref()?;
            Some((slot, value, inputs(function, value)?))
        })
}

pub(super) fn register_inherent_arguments(
    function: &Function,
    method: &str,
    parameter_types: &[Type],
    obligations: &[TraitObligation],
    env: &mut TypeEnv,
) -> DefaultArgInfo {
    let mut info = declared_arguments(&function.params, true);
    for (slot, value, inputs) in inherent_defaults(function) {
        let symbol = package_default_code_name(method, slot);
        let signature = Type::arrow(
            inputs
                .iter()
                .map(|&input| parameter_types[input].clone())
                .collect(),
            parameter_types[slot].clone(),
        );
        let mut obligations = obligations.to_vec();
        retain_visible_obligations(&mut obligations, &signature);
        let mut scheme = super::generalize_type(env, signature);
        scheme.trait_obligations = obligations;
        env.insert(symbol.clone(), scheme);
        set_default_call(&mut info, slot, symbol, value.span, inputs);
    }
    info
}

pub(super) fn implementation(
    function: &Function,
    parameter: &typed::TypedParam,
    mut inputs: Vec<typed::TypedParam>,
    dict_params: Vec<typed::DictParam>,
    name: String,
    body: typed::TypedExpr,
    package: &str,
    module: &str,
) -> typed::TypedFunction {
    inputs.extend(dict_params.iter().map(|dictionary| typed::TypedParam {
        name: dictionary.name.clone(),
        pattern: None,
        span: body.span,
        ty: "Int".into(),
        annotation: None,
    }));
    typed::TypedFunction {
        definition: semantic_definition_identity(package, module, &name),
        name,
        generic_parameters: function
            .generics
            .iter()
            .map(|generic| generic.name.clone())
            .collect(),
        is_public: false,
        span: body.span,
        attributes: Vec::new(),
        allocation_summary: typed::TypedAllocationSummary::Unknown,
        allocation_evidence: Vec::new(),
        capability_requirements: Vec::new(),
        declared_effects: Vec::new(),
        effect_annotation_span: None,
        effects: Vec::new(),
        effect_details: None,
        unresolved_effects: false,
        params: inputs,
        varargs: false,
        return_type: parameter.ty.clone(),
        return_annotation: parameter.annotation.clone(),
        is_async: false,
        is_unsafe: function.is_unsafe,
        dict_ref_ids: body.dict_ref_ids.clone(),
        body,
        scheme_id: None,
        dict_params,
    }
}
