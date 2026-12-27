//! Type representations and utilities used by the type checker.
//!
//! Represents type variables, built-in types, and compound types for inference and constraint solving.

use serde::{Deserialize, Serialize};
use smol_str::SmolStr;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt;

use super::env::StageRequirement;
use reml_analysis_model::effect_row::FutureEffectRow;

/// Callback capture reuse contract recorded by a typed execution graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionGraphCaptureContract {
    Reusable,
    SingleUse,
    NonSerializable,
}

/// Internal compiler type that accompanies the visible `ExecutionGraph<I, O>` type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionGraphType {
    pub input: Box<Type>,
    pub output: Box<Type>,
    pub latent_effects: BTreeSet<SmolStr>,
    pub required_capabilities: BTreeMap<SmolStr, StageRequirement>,
    pub capture: ExecutionGraphCaptureContract,
}

/// Internal type that retains the latent contract of a `PlanBuilder<I>` until it finishes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanBuilderType {
    pub input: Box<Type>,
    pub latent_effects: BTreeSet<SmolStr>,
    pub required_capabilities: BTreeMap<SmolStr, StageRequirement>,
    pub capture: ExecutionGraphCaptureContract,
}

/// Identifier for a type variable used during inference.
///
/// This identifier is used to construct and compare types that contain a variable.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::TypeVariable;
///
/// let variable = TypeVariable::new(7);
/// assert_eq!(variable.id(), 7);
/// ```
///
/// # Notes
///
/// - `TypeVariable` is a `Copy` value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TypeVariable {
    /// The internal identifier.
    id: u32,
}

impl TypeVariable {
    /// Creates a type variable identifier from its numeric ID.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::TypeVariable;
    ///
    /// let variable = TypeVariable::new(1);
    /// assert_eq!(variable.id(), 1);
    /// ```
    pub fn new(id: u32) -> Self {
        Self { id }
    }

    /// Returns the numeric type variable ID.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::TypeVariable;
    ///
    /// let variable = TypeVariable::new(42);
    /// assert_eq!(variable.id(), 42);
    /// ```
    pub fn id(&self) -> u32 {
        self.id
    }
}

impl fmt::Display for TypeVariable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "'t{}", self.id)
    }
}

/// Coarse category of a type.
///
/// Identifies a type's category for [`Type::kind`].
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::{BuiltinType, Type, TypeKind};
///
/// let ty = Type::builtin(BuiltinType::Bool);
/// assert_eq!(ty.kind(), TypeKind::Builtin);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TypeKind {
    /// A type variable.
    Variable,
    /// A built-in type.
    Builtin,
    /// A function type.
    Arrow,
    /// A type constructor application.
    Application,
    /// A typed execution graph that retains latent effects.
    ExecutionGraph,
    /// A latent contract for a plan under construction.
    PlanBuilder,
    /// A fixed-length array type.
    FixedArray,
    /// A slice type.
    Slice,
    /// A reference type.
    Ref,
}

/// Core representation of a Reml type.
///
/// Used as input to type inference and constraint generation.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::{BuiltinType, Type, TypeVariable};
///
/// let variable = TypeVariable::new(0);
/// let ty = Type::arrow(vec![Type::var(variable)], Type::builtin(BuiltinType::Int));
/// assert_eq!(ty.to_string(), "('t0) -> Int");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Type {
    /// A type variable.
    Var(TypeVariable),
    /// A built-in type.
    Builtin(BuiltinType),
    /// A function type.
    Arrow {
        /// The parameter types.
        parameters: Vec<Type>,
        /// The return type.
        result: Box<Type>,
        /// 呼び出し時の潜在効果。型から確定できない場合は省略する。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        call_effects: Option<Vec<String>>,
        /// 呼び出し側で安全性の前提を保証する関数型。
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        requires_unsafe: bool,
    },
    /// 呼び出しごとに具体化する関数型。束縛名は de Bruijn 添字で表す。
    Forall { arity: usize, body: Box<Type> },
    /// 内側から数えた束縛子の深さと、宣言内の位置。
    Bound { depth: usize, index: usize },
    /// A type constructor application.
    App {
        /// The type constructor name.
        constructor: SmolStr,
        /// The type arguments.
        arguments: Vec<Type>,
    },
    /// 実行結果の型と、その値を計算するときに必要な効果。
    Future {
        output: Box<Type>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        latent_effects: Option<FutureEffectRow>,
    },
    /// A latent contract displayed in source form as `ExecutionGraph<I, O>`.
    ExecutionGraph(Box<ExecutionGraphType>),
    /// A plan under construction, displayed in source form as `PlanBuilder<I>`.
    PlanBuilder(Box<PlanBuilderType>),
    /// A structural record with field labels ordered by Unicode scalar value.
    Record { fields: BTreeMap<String, Type> },
    /// An array whose length is part of its type.
    FixedArray { element: Box<Type>, length: u64 },
    /// A slice type.
    Slice {
        /// The element type.
        element: Box<Type>,
    },
    /// A reference type.
    Ref {
        /// The referenced type.
        target: Box<Type>,
        /// Whether the reference is mutable.
        mutable: bool,
    },
}

impl Type {
    /// Builds a record from field names and their types.
    pub fn record(fields: impl IntoIterator<Item = (String, Type)>) -> Self {
        Self::Record {
            fields: fields.into_iter().collect(),
        }
    }

    /// Creates a type from a type variable.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::{Type, TypeVariable};
    ///
    /// let variable = TypeVariable::new(1);
    /// let ty = Type::var(variable);
    /// assert_eq!(ty.to_string(), "'t1");
    /// ```
    pub fn var(variable: TypeVariable) -> Self {
        Self::Var(variable)
    }

    /// Creates a type from a built-in type.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::{BuiltinType, Type};
    ///
    /// let ty = Type::builtin(BuiltinType::Bool);
    /// assert_eq!(ty.to_string(), "Bool");
    /// ```
    pub fn builtin(builtin: BuiltinType) -> Self {
        Self::Builtin(builtin)
    }

    /// Creates a function type.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::{BuiltinType, Type};
    ///
    /// let ty = Type::arrow(vec![Type::builtin(BuiltinType::Int)], Type::builtin(BuiltinType::Bool));
    /// assert_eq!(ty.to_string(), "(Int) -> Bool");
    /// ```
    pub fn arrow(parameters: Vec<Type>, result: Type) -> Self {
        Self::Arrow {
            parameters,
            result: Box::new(result),
            call_effects: None,
            requires_unsafe: false,
        }
    }

    pub(crate) fn with_call_safety(mut self, requires_unsafe: bool) -> Self {
        if let Self::Arrow {
            requires_unsafe: permission,
            ..
        } = &mut self
        {
            *permission = requires_unsafe;
        }
        self
    }

    pub(crate) fn requires_unsafe_call(&self) -> bool {
        match self {
            Self::Arrow {
                requires_unsafe, ..
            } => *requires_unsafe,
            Self::Forall { body, .. } => body.requires_unsafe_call(),
            _ => false,
        }
    }

    /// 関数型で確定している潜在効果を返す。空の行は純粋な呼び出しを表す。
    pub fn call_effects(&self) -> Option<&[String]> {
        match self {
            Self::Arrow { call_effects, .. } => call_effects.as_deref(),
            Self::Forall { body, .. } => body.call_effects(),
            _ => None,
        }
    }

    /// 型の入出力を保ったまま、呼び出し時の潜在効果を更新する。
    pub(crate) fn set_call_effects(&mut self, mut effects: Option<Vec<String>>) {
        if let Some(row) = &mut effects {
            reml_analysis_model::effect_row::canonicalize_effect_row(row);
        }
        match self {
            Self::Arrow { call_effects, .. } => *call_effects = effects,
            Self::Forall { body, .. } => body.set_call_effects(effects),
            _ => {}
        }
    }

    pub(crate) fn future_result_effects(&self) -> Option<&FutureEffectRow> {
        match self {
            Self::Forall { body, .. } => body.future_result_effects(),
            Self::Arrow { result, .. } => match result.as_ref() {
                Self::Future { latent_effects, .. } => latent_effects.as_ref(),
                _ => None,
            },
            _ => None,
        }
    }

    pub(crate) fn set_future_result_effects(&mut self, effects: Option<FutureEffectRow>) {
        match self {
            Self::Forall { body, .. } => body.set_future_result_effects(effects),
            Self::Arrow { result, .. } => {
                if let Self::Future { latent_effects, .. } = result.as_mut() {
                    *latent_effects = effects;
                }
            }
            _ => {}
        }
    }

    /// 入出力を変換する際に潜在効果を引き継ぐ。
    pub(crate) fn arrow_with_effects(
        parameters: Vec<Type>,
        result: Type,
        call_effects: Option<Vec<String>>,
    ) -> Self {
        Self::Arrow {
            parameters,
            result: Box::new(result),
            call_effects,
            requires_unsafe: false,
        }
    }

    /// 異なる値に置き換わり得る位置の型から、値固有の効果行を外す。
    pub(crate) fn forget_call_effects(&mut self) {
        match self {
            Self::Arrow {
                parameters,
                result,
                call_effects,
                ..
            } => {
                *call_effects = None;
                parameters.iter_mut().for_each(Self::forget_call_effects);
                result.forget_call_effects();
            }
            Self::Forall { body, .. } => body.forget_call_effects(),
            Self::App { arguments, .. } => arguments.iter_mut().for_each(Self::forget_call_effects),
            Self::Future {
                output,
                latent_effects,
            } => {
                *latent_effects = None;
                output.forget_call_effects();
            }
            Self::Record { fields } => fields.values_mut().for_each(Self::forget_call_effects),
            Self::FixedArray { element, .. }
            | Self::Slice { element }
            | Self::Ref {
                target: element, ..
            } => element.forget_call_effects(),
            Self::ExecutionGraph(graph) => {
                graph.input.forget_call_effects();
                graph.output.forget_call_effects();
            }
            Self::PlanBuilder(builder) => builder.input.forget_call_effects(),
            Self::Builtin(_) | Self::Var(_) | Self::Bound { .. } => {}
        }
    }

    pub(super) fn forall(arity: usize, body: Type) -> Self {
        if arity == 0 {
            body
        } else {
            Self::Forall {
                arity,
                body: Box::new(body),
            }
        }
    }

    /// 新しい束縛子を通る型別名の実引数が、元の型引数を参照し続けるよう調整する。
    pub(super) fn under_new_binder(&self) -> Self {
        self.rewrite_bound(0, &|nested, depth, index| Type::Bound {
            depth: depth + usize::from(depth >= nested),
            index,
        })
    }

    /// 最外の量化を、呼び出しまたは型検査用の新しい変数で開く。
    pub(super) fn open_forall(&self, variables: &[TypeVariable]) -> Option<Self> {
        let Self::Forall { arity, body } = self else {
            return None;
        };
        if *arity != variables.len() {
            return None;
        }
        Some(body.rewrite_bound(0, &|nested, depth, index| {
            if depth == nested {
                Type::var(variables[index])
            } else {
                Type::Bound {
                    depth: depth - usize::from(depth > nested),
                    index,
                }
            }
        }))
    }

    fn rewrite_bound(&self, nested: usize, replace: &impl Fn(usize, usize, usize) -> Type) -> Self {
        let rewrite = |ty: &Type| ty.rewrite_bound(nested, replace);
        match self {
            Self::Bound { depth, index } => replace(nested, *depth, *index),
            Self::Forall { arity, body } => {
                Self::forall(*arity, body.rewrite_bound(nested + 1, replace))
            }
            Self::Arrow {
                parameters,
                result,
                call_effects,
                requires_unsafe,
            } => Self::arrow_with_effects(
                parameters.iter().map(rewrite).collect(),
                rewrite(result),
                call_effects.clone(),
            )
            .with_call_safety(*requires_unsafe),
            Self::App {
                constructor,
                arguments,
            } => Self::app(constructor.clone(), arguments.iter().map(rewrite).collect()),
            Self::Record { fields } => {
                Self::record(fields.iter().map(|(name, ty)| (name.clone(), rewrite(ty))))
            }
            Self::FixedArray { element, length } => Self::fixed_array(rewrite(element), *length),
            Self::Slice { element } => Self::slice(rewrite(element)),
            Self::Ref { target, mutable } => Self::reference(rewrite(target), *mutable),
            Self::Future {
                output,
                latent_effects,
            } => Self::Future {
                output: Box::new(rewrite(output)),
                latent_effects: latent_effects.clone(),
            },
            Self::ExecutionGraph(graph) => {
                let mut graph = graph.clone();
                graph.input = Box::new(rewrite(&graph.input));
                graph.output = Box::new(rewrite(&graph.output));
                Self::ExecutionGraph(graph)
            }
            Self::PlanBuilder(builder) => {
                let mut builder = builder.clone();
                builder.input = Box::new(rewrite(&builder.input));
                Self::PlanBuilder(builder)
            }
            _ => self.clone(),
        }
    }

    pub(super) fn has_open_binder(&self) -> bool {
        fn visit(ty: &Type, nested: usize) -> bool {
            let check = |ty: &Type| visit(ty, nested);
            match ty {
                Type::Bound { depth, .. } => *depth >= nested,
                Type::Forall { body, .. } => visit(body, nested + 1),
                Type::Arrow {
                    parameters, result, ..
                } => parameters.iter().any(check) || check(result),
                Type::App { arguments, .. } => arguments.iter().any(check),
                Type::Record { fields } => fields.values().any(check),
                Type::Slice { element } | Type::FixedArray { element, .. } => check(element),
                Type::Ref { target, .. } => check(target),
                Type::Future { output, .. } => check(output),
                Type::ExecutionGraph(graph) => check(&graph.input) || check(&graph.output),
                Type::PlanBuilder(builder) => check(&builder.input),
                _ => false,
            }
        }
        visit(self, 0)
    }

    /// Creates a type constructor application.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::{BuiltinType, Type};
    ///
    /// let ty = Type::app("List", vec![Type::builtin(BuiltinType::Int)]);
    /// assert_eq!(ty.to_string(), "List<Int>");
    /// ```
    pub fn app(constructor: impl Into<SmolStr>, arguments: Vec<Type>) -> Self {
        let constructor = constructor.into();
        if constructor == "Future" && arguments.len() == 1 {
            return Self::Future {
                output: Box::new(arguments.into_iter().next().expect("Future output")),
                latent_effects: None,
            };
        }
        if constructor == "ExecutionGraph" && arguments.len() == 2 {
            let mut arguments = arguments.into_iter();
            return Self::execution_graph(
                arguments.next().expect("ExecutionGraph input"),
                arguments.next().expect("ExecutionGraph output"),
            );
        }
        if constructor == "PlanBuilder" && arguments.len() == 1 {
            return Self::plan_builder(arguments.into_iter().next().expect("PlanBuilder input"));
        }
        Self::App {
            constructor,
            arguments,
        }
    }

    /// Returns whether this is the uninhabited bottom type `Never`.
    pub fn is_never(&self) -> bool {
        matches!(
            self,
            Self::App {
                constructor,
                arguments,
            } if constructor.as_str() == "Never" && arguments.is_empty()
        )
    }

    /// Creates a typed execution graph with an empty latent contract.
    pub fn execution_graph(input: Type, output: Type) -> Self {
        Self::ExecutionGraph(Box::new(ExecutionGraphType {
            input: Box::new(input),
            output: Box::new(output),
            latent_effects: BTreeSet::new(),
            required_capabilities: BTreeMap::new(),
            capture: ExecutionGraphCaptureContract::Reusable,
        }))
    }

    pub fn plan_builder(input: Type) -> Self {
        Self::PlanBuilder(Box::new(PlanBuilderType {
            input: Box::new(input),
            latent_effects: BTreeSet::new(),
            required_capabilities: BTreeMap::new(),
            capture: ExecutionGraphCaptureContract::Reusable,
        }))
    }

    /// Creates an array with a length known during type checking.
    pub fn fixed_array(element: Type, length: u64) -> Self {
        Self::FixedArray {
            element: Box::new(element),
            length,
        }
    }

    /// Creates a slice type.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::{BuiltinType, Type};
    ///
    /// let ty = Type::slice(Type::builtin(BuiltinType::Bytes));
    /// assert_eq!(ty.to_string(), "[Bytes]");
    /// ```
    pub fn slice(element: Type) -> Self {
        Self::Slice {
            element: Box::new(element),
        }
    }

    /// Creates a reference type.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::{BuiltinType, Type};
    ///
    /// let ty = Type::reference(Type::builtin(BuiltinType::Str), false);
    /// assert_eq!(ty.to_string(), "&Str");
    /// ```
    pub fn reference(target: Type, mutable: bool) -> Self {
        Self::Ref {
            target: Box::new(target),
            mutable,
        }
    }

    /// Returns the type category.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::{BuiltinType, Type, TypeKind};
    ///
    /// let ty = Type::builtin(BuiltinType::Float);
    /// assert_eq!(ty.kind(), TypeKind::Builtin);
    /// ```
    pub fn kind(&self) -> TypeKind {
        match self {
            Type::Var(_) => TypeKind::Variable,
            Type::Builtin(_) => TypeKind::Builtin,
            Type::Arrow { .. } | Type::Forall { .. } => TypeKind::Arrow,
            Type::Bound { .. } => TypeKind::Variable,
            Type::App { .. } | Type::Record { .. } | Type::Future { .. } => TypeKind::Application,
            Type::ExecutionGraph(_) => TypeKind::ExecutionGraph,
            Type::PlanBuilder(_) => TypeKind::PlanBuilder,
            Type::FixedArray { .. } => TypeKind::FixedArray,
            Type::Slice { .. } => TypeKind::Slice,
            Type::Ref { .. } => TypeKind::Ref,
        }
    }

    /// Checks whether this type contains the given type variable.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::{BuiltinType, Type, TypeVariable};
    ///
    /// let variable = TypeVariable::new(3);
    /// let ty = Type::arrow(vec![Type::var(variable)], Type::builtin(BuiltinType::Int));
    /// assert!(ty.contains_variable(&variable));
    /// ```
    pub fn contains_variable(&self, target: &TypeVariable) -> bool {
        match self {
            Type::Var(variable) => variable == target,
            Type::Forall { body, .. } => body.contains_variable(target),
            Type::Arrow {
                parameters, result, ..
            } => {
                parameters
                    .iter()
                    .any(|parameter| parameter.contains_variable(target))
                    || result.contains_variable(target)
            }
            Type::App { arguments, .. } => arguments
                .iter()
                .any(|argument| argument.contains_variable(target)),
            Type::Future { output, .. } => output.contains_variable(target),
            Type::ExecutionGraph(graph) => {
                graph.input.contains_variable(target) || graph.output.contains_variable(target)
            }
            Type::PlanBuilder(builder) => builder.input.contains_variable(target),
            Type::Record { fields } => fields.values().any(|ty| ty.contains_variable(target)),
            Type::Slice { element } | Type::FixedArray { element, .. } => {
                element.contains_variable(target)
            }
            Type::Ref { target: inner, .. } => inner.contains_variable(target),
            _ => false,
        }
    }

    /// Returns the set of free type variables.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::{BuiltinType, Type, TypeVariable};
    ///
    /// let variable = TypeVariable::new(0);
    /// let ty = Type::arrow(vec![Type::var(variable)], Type::builtin(BuiltinType::Unit));
    /// let vars = ty.free_type_variables();
    /// assert!(vars.contains(&variable));
    /// ```
    pub fn free_type_variables(&self) -> HashSet<TypeVariable> {
        let mut vars = HashSet::new();
        self.collect_free_type_variables(&mut vars);
        vars
    }

    /// Collects free type variables recursively.
    pub(super) fn collect_free_type_variables(&self, vars: &mut HashSet<TypeVariable>) {
        match self {
            Type::Var(variable) => {
                vars.insert(*variable);
            }
            Type::Forall { body, .. } => body.collect_free_type_variables(vars),
            Type::Arrow {
                parameters, result, ..
            } => {
                for parameter in parameters {
                    parameter.collect_free_type_variables(vars);
                }
                result.collect_free_type_variables(vars);
            }
            Type::App { arguments, .. } => {
                for argument in arguments {
                    argument.collect_free_type_variables(vars);
                }
            }
            Type::Future { output, .. } => output.collect_free_type_variables(vars),
            Type::ExecutionGraph(graph) => {
                graph.input.collect_free_type_variables(vars);
                graph.output.collect_free_type_variables(vars);
            }
            Type::PlanBuilder(builder) => builder.input.collect_free_type_variables(vars),
            Type::Record { fields } => {
                for ty in fields.values() {
                    ty.collect_free_type_variables(vars);
                }
            }
            Type::Slice { element } | Type::FixedArray { element, .. } => {
                element.collect_free_type_variables(vars);
            }
            Type::Ref { target, .. } => {
                target.collect_free_type_variables(vars);
            }
            _ => {}
        }
    }

    /// Returns a display label.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::{BuiltinType, Type};
    ///
    /// let ty = Type::builtin(BuiltinType::Str);
    /// assert_eq!(ty.label(), "Str");
    /// ```
    pub fn label(&self) -> String {
        format!("{self:#}")
    }

    /// 利用者に表示する型名を、解決済みの型から組み立てる。
    pub(crate) fn source_display(&self) -> impl fmt::Display + '_ {
        TypeDisplay {
            ty: self,
            runtime: false,
            source: true,
        }
    }

    /// Returns the semantic identity label with type aliases expanded.
    pub fn identity_label(&self) -> String {
        let label = self.to_string();
        let mut output = String::with_capacity(label.len());
        let mut token = String::new();
        let flush = |token: &mut String, output: &mut String| {
            if token.is_empty() {
                return;
            }
            output.push_str(match token.as_str() {
                "Int" => BuiltinType::Int.identity_name(),
                "UInt" => BuiltinType::UInt.identity_name(),
                "Float" => BuiltinType::Float.identity_name(),
                _ => token.as_str(),
            });
            token.clear();
        };
        for ch in label.chars() {
            if ch.is_alphanumeric() || ch == '_' || ch == '\'' {
                token.push(ch);
            } else {
                flush(&mut token, &mut output);
                output.push(ch);
            }
        }
        flush(&mut token, &mut output);
        output
    }
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        TypeDisplay {
            ty: self,
            runtime: f.alternate(),
            source: false,
        }
        .fmt(f)
    }
}

struct TypeDisplay<'a> {
    ty: &'a Type,
    runtime: bool,
    source: bool,
}

impl fmt::Display for TypeDisplay<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let nested = |ty| TypeDisplay { ty, ..*self };
        match self.ty {
            Type::Var(var) => write!(f, "{}", var),
            Type::Builtin(builtin) if self.source => f.write_str(builtin.source_name()),
            Type::Builtin(builtin) => write!(f, "{}", builtin),
            Type::Bound { depth, index } => write!(f, "'q{depth}_{index}"),
            Type::Forall { arity, body } => {
                if !self.runtime {
                    write!(f, "forall[{arity}] ")?;
                }
                write!(f, "{}", nested(body))
            }
            Type::Arrow {
                parameters,
                result,
                requires_unsafe,
                ..
            } => {
                if *requires_unsafe && !self.runtime {
                    f.write_str("unsafe fn")?;
                }
                write!(f, "(")?;
                for (idx, param) in parameters.iter().enumerate() {
                    if idx > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}", nested(param))?;
                }
                write!(f, ") -> {}", nested(result))
            }
            Type::App {
                constructor,
                arguments,
            } => {
                write!(f, "{}", constructor)?;
                if arguments.is_empty() {
                    return Ok(());
                }
                write!(f, "<")?;
                for (idx, arg) in arguments.iter().enumerate() {
                    if idx > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}", nested(arg))?;
                }
                write!(f, ">")
            }
            Type::Future { output, .. } => write!(f, "Future<{}>", nested(output)),
            Type::ExecutionGraph(graph) => {
                write!(
                    f,
                    "ExecutionGraph<{}, {}>",
                    nested(&graph.input),
                    nested(&graph.output)
                )
            }
            Type::PlanBuilder(builder) => write!(f, "PlanBuilder<{}>", nested(&builder.input)),
            Type::Record { fields } => {
                write!(f, "{{")?;
                for (index, (name, ty)) in fields.iter().enumerate() {
                    if index > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{name}: {}", nested(ty))?;
                }
                write!(f, "}}")
            }
            Type::FixedArray { element, length } => write!(f, "[{}; {length}]", nested(element)),
            Type::Slice { element } => write!(f, "[{}]", nested(element)),
            Type::Ref { target, mutable } => {
                if *mutable {
                    write!(f, "&write {}", nested(target))
                } else {
                    write!(f, "&{}", nested(target))
                }
            }
        }
    }
}

/// Kind of built-in type.
///
/// Represents the basic types provided by Reml.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::BuiltinType;
///
/// let builtin = BuiltinType::Bool;
/// assert_eq!(builtin.as_str(), "Bool");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuiltinType {
    /// A signed 64-bit integer, shared by the alias `Int` and canonical name `Int64`.
    Int,
    /// A signed 8-bit integer.
    Int8,
    /// A signed 16-bit integer.
    Int16,
    /// A signed 32-bit integer.
    Int32,
    /// An unsigned 64-bit integer, shared by the alias `UInt` and canonical name `UInt64`.
    UInt,
    /// An unsigned 8-bit integer.
    UInt8,
    /// An unsigned 16-bit integer.
    UInt16,
    /// An unsigned 32-bit integer.
    UInt32,
    /// IEEE 754 binary64, shared by the alias `Float` and canonical name `Float64`.
    Float,
    /// IEEE 754 binary32.
    Float32,
    /// A size in bytes of raw memory. Conversion to or from a regular integer must be explicit.
    MemorySize,
    /// A pointer or byte offset. Conversion to or from a regular integer must be explicit.
    MemoryOffset,
    /// An integer representation of a raw address. Conversion to or from a regular integer must be explicit.
    MemoryAddress,
    /// A C `size_t` ABI value. Conversion to or from a regular integer must be explicit.
    CSize,
    /// A C `ptrdiff_t` ABI value. Conversion to or from a regular integer must be explicit.
    CPtrDiff,
    /// A target-dependent C fundamental integer.
    CInteger(reml_mir::c_scalar::CIntegerType),
    /// A Boolean type.
    Bool,
    /// A character type.
    Char,
    /// A string type.
    Str,
    /// A byte sequence type.
    Bytes,
    /// A unit type.
    Unit,
    /// An unknown type.
    Unknown,
}

impl BuiltinType {
    pub(crate) fn source_name(self) -> &'static str {
        match self {
            Self::Unit => "()",
            Self::CSize => "size_t",
            Self::CPtrDiff => "ptrdiff_t",
            Self::CInteger(ty) => ty.source_name(),
            _ => reml_contracts::canonical_language_profile::builtin_type_source_name(self.as_str())
                .unwrap_or(self.as_str()),
        }
    }

    /// Returns a display label.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::BuiltinType;
    ///
    /// assert_eq!(BuiltinType::Int.as_str(), "Int");
    /// assert_eq!(BuiltinType::Str.as_str(), "Str");
    /// ```
    pub fn as_str(&self) -> &'static str {
        match self {
            BuiltinType::Int => "Int",
            BuiltinType::Int8 => "Int8",
            BuiltinType::Int16 => "Int16",
            BuiltinType::Int32 => "Int32",
            BuiltinType::UInt => "UInt",
            BuiltinType::UInt8 => "UInt8",
            BuiltinType::UInt16 => "UInt16",
            BuiltinType::UInt32 => "UInt32",
            BuiltinType::Float => "Float",
            BuiltinType::Float32 => "Float32",
            BuiltinType::MemorySize => "MemorySize",
            BuiltinType::MemoryOffset => "MemoryOffset",
            BuiltinType::MemoryAddress => "MemoryAddress",
            BuiltinType::CSize => reml_mir::c_scalar::C_SIZE_T,
            BuiltinType::CPtrDiff => reml_mir::c_scalar::C_PTRDIFF_T,
            BuiltinType::CInteger(ty) => ty.mir_token(),
            BuiltinType::Bool => "Bool",
            BuiltinType::Char => "Char",
            BuiltinType::Str => "Str",
            BuiltinType::Bytes => "Bytes",
            BuiltinType::Unit => "Unit",
            BuiltinType::Unknown => "Unknown",
        }
    }

    pub fn is_signed_integer(self) -> bool {
        matches!(self, Self::Int | Self::Int8 | Self::Int16 | Self::Int32)
    }

    pub fn is_unsigned_integer(self) -> bool {
        matches!(self, Self::UInt | Self::UInt8 | Self::UInt16 | Self::UInt32)
    }

    pub fn is_integer(self) -> bool {
        self.is_signed_integer() || self.is_unsigned_integer()
    }

    pub fn is_float(self) -> bool {
        matches!(self, Self::Float | Self::Float32)
    }

    pub fn is_numeric(self) -> bool {
        self.is_integer() || self.is_float()
    }

    /// Checks whether this is a nominal layout or C ABI scalar that supports explicit checked conversions.
    pub fn is_platform_role_scalar(self) -> bool {
        matches!(
            self,
            Self::MemorySize
                | Self::MemoryOffset
                | Self::MemoryAddress
                | Self::CSize
                | Self::CPtrDiff
                | Self::CInteger(_)
        )
    }

    /// Returns the ABI or layout bit width, expanding the default numeric aliases to 64 bits.
    pub fn bit_width(self) -> Option<u16> {
        match self {
            Self::Int8 | Self::UInt8 => Some(8),
            Self::Int16 | Self::UInt16 => Some(16),
            Self::Int32 | Self::UInt32 | Self::Float32 => Some(32),
            Self::Int | Self::UInt | Self::Float => Some(64),
            _ => None,
        }
    }

    /// Returns the expanded identity name used for reflection and serialization.
    pub fn identity_name(self) -> &'static str {
        match self {
            Self::Int => "Int64",
            Self::UInt => "UInt64",
            Self::Float => "Float64",
            _ => self.as_str(),
        }
    }
}

impl fmt::Display for BuiltinType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

/// Context for a capability check.
///
/// Holds the analysis stage and required capabilities for diagnostics and constraint generation.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::CapabilityContext;
///
/// let context = CapabilityContext::with_stage("beta").add_requirement("iterator");
/// assert_eq!(context.stage, "beta");
/// assert_eq!(context.requirements.len(), 1);
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityContext {
    /// The analysis stage label.
    pub stage: SmolStr,
    /// The required capabilities.
    pub requirements: Vec<SmolStr>,
}

impl Default for CapabilityContext {
    fn default() -> Self {
        Self {
            stage: SmolStr::new("stable"),
            requirements: Vec::new(),
        }
    }
}

impl CapabilityContext {
    /// Creates a context with the given stage.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::CapabilityContext;
    ///
    /// let context = CapabilityContext::with_stage("experimental");
    /// assert_eq!(context.stage, "experimental");
    /// ```
    pub fn with_stage(stage: impl Into<SmolStr>) -> Self {
        Self {
            stage: stage.into(),
            requirements: Vec::new(),
        }
    }

    /// Adds a required capability.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::CapabilityContext;
    ///
    /// let context = CapabilityContext::with_stage("stable").add_requirement("async");
    /// assert_eq!(context.requirements, vec!["async"]);
    /// ```
    pub fn add_requirement(mut self, requirement: impl Into<SmolStr>) -> Self {
        self.requirements.push(requirement.into());
        self
    }
}

/// Generates type variables in sequence.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::TypeVarGen;
///
/// let mut gen = TypeVarGen::default();
/// let first = gen.next();
/// let second = gen.next();
/// assert_ne!(first, second);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TypeVarGen {
    /// The next type variable ID to issue.
    counter: u32,
}

impl TypeVarGen {
    /// Creates the next type variable.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::TypeVarGen;
    ///
    /// let mut gen = TypeVarGen::default();
    /// let variable = gen.next_type_var();
    /// assert_eq!(variable.id(), 0);
    /// ```
    pub fn next_type_var(&mut self) -> TypeVariable {
        let current = self.counter;
        self.counter = self.counter.wrapping_add(1);
        TypeVariable::new(current)
    }

    /// Creates a type containing a fresh type variable.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::typeck::TypeVarGen;
    ///
    /// let mut gen = TypeVarGen::default();
    /// let ty = gen.fresh_type();
    /// assert_eq!(ty.to_string(), "'t0");
    /// ```
    pub fn fresh_type(&mut self) -> Type {
        Type::var(self.next_type_var())
    }
}
