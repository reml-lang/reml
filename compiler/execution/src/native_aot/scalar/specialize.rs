//! Generates the monomorphic instances required by directly resolved typed function values.

use super::*;
use reml_llvm_backend::integration::StaticCollectorCalls;
use reml_mir::rewrite_type_identifiers;
use std::borrow::Cow;
use std::collections::VecDeque;

pub(super) type TypeArguments = BTreeMap<String, String>;

pub(super) fn has_type_parameters(wire: &WireFunction) -> bool {
    wire.return_type.contains('\'') || wire.params.iter().any(|param| param.ty.contains('\''))
}

#[derive(Default)]
pub(super) struct Specializations {
    templates: BTreeMap<String, Template>,
    instances: BTreeMap<(usize, String, Option<i128>), Signature>,
    collector_calls: StaticCollectorCalls,
    pub(super) pending: VecDeque<Instance>,
}

struct Template {
    index: usize,
    params: Vec<String>,
    result: String,
    layout_variables: Vec<String>,
}

pub(super) struct Instance {
    pub(super) template: usize,
    pub(super) signature: Signature,
    pub(super) arguments: TypeArguments,
    pub(super) ancestry: Vec<usize>,
    pub(super) collector_tag: Option<i128>,
    callbacks: BTreeMap<usize, String>,
}

impl Instance {
    pub(super) fn wire<'a>(&self, template: &'a WireFunction) -> Cow<'a, WireFunction> {
        if self.callbacks.is_empty() {
            return Cow::Borrowed(template);
        }
        let mut specialized = template.clone();
        // Replace only callbacks whose typed dictionary arguments matched in the reader.
        for expr in &mut specialized.exprs {
            if let Some(name) = self.callbacks.get(&expr.id) {
                expr.kind = MirWireExprKind::Identifier {
                    ident: serde_json::json!({ "name": name }),
                };
            }
        }
        Cow::Owned(specialized)
    }
}

impl Specializations {
    pub(super) fn new(collector_calls: StaticCollectorCalls) -> Self {
        Self {
            collector_calls,
            ..Self::default()
        }
    }

    pub(super) fn register(&mut self, function: &WireFunction, index: usize) {
        self.templates.insert(
            function.name.clone(),
            Template {
                index,
                params: function
                    .params
                    .iter()
                    .map(|param| param.ty.clone())
                    .collect(),
                result: function.return_type.clone(),
                layout_variables: function
                    .generic_layout_params
                    .iter()
                    .map(|param| param.type_variable.clone())
                    .collect(),
            },
        );
    }

    fn signature(
        &mut self,
        name: &str,
        concrete: &str,
        call: Option<(&str, usize, Option<i128>)>,
        ancestry: &[usize],
        types: &mut TypeTable,
        generated: &mut GeneratedFunctions,
    ) -> Result<Option<Signature>, String> {
        let Some(template) = self.templates.get(name) else {
            return Ok(None);
        };
        let selected = match call {
            Some((caller, id, inherited)) => {
                self.collector_calls.select(caller, id, name, inherited)?
            }
            None => None,
        };
        let concrete = if selected.is_some() {
            let (params, result) = closure::split_callable_type(concrete)
                .ok_or("Collector 呼び出しに具体的な関数型が必要です")?;
            let params = if params.is_empty() {
                String::from("i64")
            } else {
                format!("{params}, i64")
            };
            Cow::Owned(format!("({params}) -> {result}"))
        } else {
            Cow::Borrowed(concrete)
        };
        let tag = selected.map(|(tag, _)| tag);
        let key = (template.index, concrete.to_string(), tag);
        if let Some(signature) = self.instances.get(&key) {
            return Ok(Some(signature.clone()));
        }
        if ancestry.contains(&template.index) {
            return Err(format!(
                "単相化中に関数 {name} へ異なる型で再帰する呼び出しは未対応です"
            ));
        }
        let ScalarType::Closure(layout) = types.parse(&concrete, 0)? else {
            return Err(format!("関数 {name} の具体的な関数型が必要です"));
        };
        let (params, result) = closure::split_callable_type(&concrete).expect("関数型は検査済み");
        let params = split_fields(params)?;
        if params.len() != template.params.len() {
            return Err(format!(
                "関数 {name} の型引数に対応する引数の個数が一致しません"
            ));
        }
        let mut arguments = TypeArguments::new();
        for (formal, actual) in template
            .params
            .iter()
            .zip(params)
            .chain(std::iter::once((&template.result, result)))
        {
            infer_arguments(types, formal, actual, &mut arguments)?;
        }
        if let Some(variable) = template
            .layout_variables
            .iter()
            .find(|var| !arguments.contains_key(*var))
        {
            return Err(format!("関数 {name} の型変数 {variable} が確定しません"));
        }
        let callable = &types.callables[layout];
        let signature = Signature {
            index: generated.reserve(),
            params: callable.params.clone(),
            result: callable.result,
        };
        // Register the instance before lowering it so recursive calls at the same concrete types reuse it.
        self.instances.insert(key, signature.clone());
        self.pending.push_back(Instance {
            template: template.index,
            signature: signature.clone(),
            arguments,
            ancestry: ancestry
                .iter()
                .copied()
                .chain(std::iter::once(template.index))
                .collect(),
            collector_tag: tag,
            callbacks: selected
                .map(|(_, callbacks)| callbacks.clone())
                .unwrap_or_default(),
        });
        Ok(Some(signature))
    }
}

impl Lowerer<'_> {
    pub(super) fn parse_type(&mut self, id: usize, ty: &str) -> Result<ScalarType, LowerError> {
        let ty = apply_arguments(ty, self.type_arguments);
        self.module
            .types
            .parse(&ty, 0)
            .map_err(|message| self.error(id, message))
    }

    pub(super) fn function_signature(
        &mut self,
        id: usize,
        name: &str,
        ty: &str,
    ) -> Result<Option<Signature>, LowerError> {
        self.resolve_function_signature(id, name, ty, None)
    }

    pub(super) fn direct_function_signature(
        &mut self,
        id: usize,
        name: &str,
        ty: &str,
    ) -> Result<Option<Signature>, LowerError> {
        self.resolve_function_signature(id, name, ty, Some(id))
    }

    fn resolve_function_signature(
        &mut self,
        id: usize,
        name: &str,
        ty: &str,
        call: Option<usize>,
    ) -> Result<Option<Signature>, LowerError> {
        if let Some(signature) = self.module.signatures.get(name) {
            return Ok(Some(signature.clone()));
        }
        let concrete = apply_arguments(ty, self.type_arguments);
        let module = &mut self.module;
        module
            .specializations
            .signature(
                name,
                &concrete,
                call.map(|id| (self.wire.name.as_str(), id, self.collector_tag)),
                self.ancestry,
                &mut module.types,
                &mut module.generated,
            )
            .map_err(|message| self.error(id, message))
    }
}

pub(super) fn apply_arguments<'a>(
    ty: &'a str,
    arguments: &TypeArguments,
) -> std::borrow::Cow<'a, str> {
    if arguments.is_empty() || !ty.contains('\'') {
        return std::borrow::Cow::Borrowed(ty);
    }
    rewrite_type_identifiers(ty, |token| arguments.get(token).cloned()).into()
}

fn infer_arguments(
    types: &mut TypeTable,
    formal: &str,
    actual: &str,
    arguments: &mut TypeArguments,
) -> Result<(), String> {
    let formal = formal.trim();
    let actual = actual.trim();
    if !formal.contains('\'') {
        return if types.parse(formal, 0)? == types.parse(actual, 0)? {
            Ok(())
        } else {
            Err(format!(
                "単相化する型が一致しません（{formal} と {actual}）"
            ))
        };
    }
    if formal.strip_prefix('\'').is_some_and(|name| {
        !name.is_empty() && name.chars().all(|ch| ch.is_alphanumeric() || ch == '_')
    }) {
        if let Some(previous) = arguments.get(formal) {
            if types.parse(previous, 0)? != types.parse(actual, 0)? {
                return Err(format!("型変数 {formal} に異なる型が割り当てられました"));
            }
        } else {
            arguments.insert(formal.into(), actual.into());
        }
        return Ok(());
    }
    if let (Some((formal_args, formal_result)), Some((actual_args, actual_result))) = (
        closure::split_callable_type(formal),
        closure::split_callable_type(actual),
    ) {
        infer_fields(types, formal_args, actual_args, arguments)?;
        return infer_arguments(types, formal_result, actual_result, arguments);
    }
    if let (Some((formal_name, formal_args)), Some((actual_name, actual_args))) =
        (type_application(formal), type_application(actual))
    {
        if formal_name == actual_name {
            return infer_fields(types, formal_args, actual_args, arguments);
        }
    }
    Err(format!(
        "単相化する型構造が一致しません（{formal} と {actual}）"
    ))
}

fn type_application(ty: &str) -> Option<(&str, &str)> {
    if let Some(element) = ty.strip_prefix('[').and_then(|ty| ty.strip_suffix(']')) {
        return Some(("Array", element));
    }
    if let Some(fields) = ty.strip_prefix('{').and_then(|ty| ty.strip_suffix('}')) {
        return Some(("{", fields));
    }
    let (name, args) = ty.split_once('<')?;
    Some((name, args.strip_suffix('>')?))
}

fn infer_fields(
    types: &mut TypeTable,
    formal: &str,
    actual: &str,
    arguments: &mut TypeArguments,
) -> Result<(), String> {
    let formals = split_fields(formal)?;
    let actuals = split_fields(actual)?;
    if formals.len() != actuals.len() {
        return Err("単相化する型の要素数が一致しません".into());
    }
    for (formal, actual) in formals.into_iter().zip(actuals) {
        let (formal, actual) = match (record_field(formal), record_field(actual)) {
            (Some((left, formal)), Some((right, actual))) if left == right => (formal, actual),
            (None, None) => (formal, actual),
            _ => return Err("単相化するレコードのフィールドが一致しません".into()),
        };
        infer_arguments(types, formal, actual, arguments)?;
    }
    Ok(())
}

fn record_field(field: &str) -> Option<(&str, &str)> {
    let (name, ty) = field.split_once(':')?;
    let name = name.trim();
    (!name.is_empty()
        && name.chars().all(|ch| ch.is_alphanumeric() || ch == '_')
        && !ty.starts_with(':'))
    .then_some((name, ty))
}
