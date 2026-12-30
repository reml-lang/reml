//! Typed AST representation used as input to MIR generation.
//!
//! A [`TypedModule`](crate::semantics::typed::TypedModule) records type information for expressions, statements, and patterns.

use serde::{Deserialize, Serialize};

use reml_api_ids::{RuntimeCallId, StdApiId};

use crate::parser::ast::{Ident, Literal};
use crate::span::Span;
use crate::typeck::env::StageRequirement;

/// Identifier for a dictionary reference.
pub type DictRefId = usize;

/// Returns true for false values so Serde can omit them.
fn is_false(value: &bool) -> bool {
    !*value
}

/// Target type of an `as` cast.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CastTarget {
    SignedInt { bits: u16 },
    UnsignedInt { bits: u16 },
    Float { bits: u16 },
    Bool,
    Char,
}

impl CastTarget {
    /// Returns the canonical frontend type label.
    pub fn canonical_type_label(&self) -> &'static str {
        match self {
            CastTarget::SignedInt { .. } => "Int",
            CastTarget::UnsignedInt { .. } => "UInt",
            CastTarget::Float { .. } => "Float",
            CastTarget::Bool => "Bool",
            CastTarget::Char => "Char",
        }
    }
}

/// The typed AST produced by the type-checking driver.
/// Packages the module's typed declarations with the information needed for lowering,
/// including functions, dictionary references, and type schemes.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TypedModule {
    /// Structured metadata for effects declared by the module.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effect_declarations: Vec<TypedEffectDeclaration>,
    /// Execution graphs extracted statically from ordinary API calls and sealed by the shared validator.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub execution_graphs: Vec<reml_contracts::execution_graph::ExecutionGraph>,
    /// Function definitions in the module.
    pub functions: Vec<TypedFunction>,
    /// First-class test declarations, stored separately from functions for production code generation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tests: Vec<TypedTestDecl>,
    /// Active pattern definitions.
    pub active_patterns: Vec<TypedActivePattern>,
    /// Module bindings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub module_bindings: Vec<TypedModuleBinding>,
    #[serde(default, skip_serializing_if = "crate::private_fields::omitted")]
    pub(crate) comptime_implementations: Vec<TypedComptimeImplementation>,
    #[serde(default, skip_serializing_if = "crate::private_fields::omitted")]
    #[serde(with = "crate::typeck::map_entries")]
    pub(crate) comptime_trait_defaults: std::collections::HashMap<
        (Span, String),
        reml_contracts::trait_environment::PackageComptimeValue,
    >,
    #[serde(default, skip_serializing_if = "crate::private_fields::omitted")]
    pub(crate) comptime_projection_lengths: std::collections::HashMap<String, i64>,
    /// Extern definitions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub externs: Vec<TypedExtern>,
    /// Type class dictionary references.
    pub dict_refs: Vec<DictRef>,
    /// Type schemes.
    pub schemes: Vec<SchemeInfo>,
    /// Types with a `@must_use` contract, including the standard Option and Result.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub must_use_types: Vec<String>,
    /// Functions with a `@must_use` contract.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub must_use_functions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct TypedComptimeImplementation {
    pub(crate) implementation_span: Span,
    pub(crate) name: String,
    pub(crate) symbol: String,
    pub(crate) value: reml_contracts::trait_environment::PackageComptimeValue,
}

/// A typed first-class test declaration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedTestDecl {
    pub identifier: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    pub span: Span,
    pub attributes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capability_requirements: Vec<TypedCapabilityRequirement>,
    pub return_type: String,
    pub body: TypedExpr,
}

/// Normalized metadata for an effect declaration.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TypedEffectDeclaration {
    pub name: String,
    pub span: Span,
    /// Canonical names and signatures of declared operations.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub operations: Vec<TypedEffectOperation>,
    pub stage: String,
    pub realm: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    pub provenance: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capability_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct TypedEffectOperation {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
    /// Canonical operation payload types in declaration order, used to check handler parameters.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parameter_types: Vec<String>,
    /// Canonical type of the value the operation passes to resume.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub return_type: Option<String>,
}

/// A capability requirement validated and normalized from source.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TypedCapabilityRequirement {
    pub id: String,
    pub stage: String,
    pub span: Span,
}

/// Allocation summary computed to a fixed point during type checking.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TypedAllocationSummary {
    NoAlloc,
    MayAlloc,
    #[default]
    Unknown,
}

/// A typed function definition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedFunction {
    /// Definition identity established by the type checker and reused by semantic queries.
    pub definition: reml_analysis_model::semantic_query::SemanticDefinitionIdentity,
    /// The function name.
    pub name: String,
    /// Generic parameter names in source declaration order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub generic_parameters: Vec<String>,
    /// Whether the function is visible outside the module.
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_public: bool,
    /// The definition span.
    pub span: Span,
    /// Function attributes.
    pub attributes: Vec<String>,
    /// Frontend representation of `reml.allocation-summary/1`.
    #[serde(default)]
    pub allocation_summary: TypedAllocationSummary,
    /// Direct and transitive evidence based on `reml.allocation-source/1`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allocation_evidence: Vec<reml_mir::MirAllocationEvidence>,
    /// Canonical capability identity required by the function.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capability_requirements: Vec<TypedCapabilityRequirement>,
    /// The canonical effect row declared in the source signature.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub declared_effects: Vec<String>,
    /// 注釈を省略した場合と明示的に空集合を指定した場合を区別する。
    #[serde(default, skip_serializing_if = "crate::private_fields::omitted")]
    pub effect_annotation_span: Option<Span>,
    /// 呼び出し元へ公開する効果。注釈がなければ本体から推論する。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<String>,
    /// 呼び出し側の効果行とは独立した、本体と公開設定の照合結果。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect_details: Option<reml_analysis_model::effect_row::FunctionEffectDetails>,
    /// ソース集合で呼び出し先の効果が未確定であることを伝える。
    #[serde(default, skip_serializing_if = "crate::private_fields::omitted")]
    pub unresolved_effects: bool,
    /// The parameters.
    pub params: Vec<TypedParam>,
    /// Whether the function is variadic.
    #[serde(default, skip_serializing_if = "is_false")]
    pub varargs: bool,
    /// The return type.
    pub return_type: String,
    /// The explicit return type annotation, if present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub return_annotation: Option<String>,
    /// Whether the function is unsafe.
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_unsafe: bool,
    /// The body expression.
    pub body: TypedExpr,
    /// IDs of referenced dictionaries.
    pub dict_ref_ids: Vec<DictRefId>,
    /// The type scheme ID.
    pub scheme_id: Option<usize>,
    /// Dictionary arguments.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dict_params: Vec<DictParam>,
}

/// Type class dictionary argument information.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DictParam {
    /// The structured dictionary schema version.
    pub schema_version: u16,
    /// The package that owns the trait declaration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trait_package: Option<String>,
    /// The module that declares the trait.
    pub trait_module: String,
    /// The dictionary argument name.
    pub name: String,
    /// The trait name.
    pub trait_name: String,
    /// All arguments of the trait reference.
    pub trait_arguments: Vec<String>,
    /// The target type.
    pub target_ty: String,
    /// Candidates derived from the logical witness table.
    pub impl_candidates: Vec<DictImplCandidate>,
    /// The argument position.
    pub param_index: usize,
    /// Whether callers in other modules may supply implementations outside this table.
    #[serde(default, skip_serializing_if = "crate::private_fields::omitted")]
    pub(crate) open: bool,
}

/// A dictionary ABI candidate. The `tag` is a discriminator local to this table.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DictImplCandidate {
    pub impl_identity: String,
    pub target_ty: String,
    pub explicit_arguments: Vec<String>,
    pub tag: i64,
    pub methods: Vec<DictImplMethod>,
    /// Whether the selected standard Collector uses the standard CollectError as its associated Error.
    #[serde(default, skip_serializing_if = "crate::private_fields::omitted")]
    pub(crate) collect_error_audit: bool,
    /// The witness of an implementation that the callee does not know. Linking assigns its tag.
    #[serde(default, skip_serializing_if = "crate::private_fields::omitted")]
    pub(crate) external: Option<DictRefId>,
}

/// Method slot and implementation symbol for an impl candidate.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DictImplMethod {
    pub name: String,
    pub implementation: String,
    #[serde(default, skip_serializing_if = "crate::private_fields::omitted")]
    pub(crate) native_io_dict_ref: Option<DictRefId>,
}

/// A typed function parameter.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedParam {
    /// The parameter name.
    pub name: String,
    /// The binding pattern for a positional parameter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<Box<TypedPattern>>,
    /// The definition span.
    pub span: Span,
    /// The parameter type.
    pub ty: String,
    /// The optional type annotation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotation: Option<String>,
}

/// Type information for a lambda capture.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedLambdaCapture {
    /// The captured name.
    pub name: String,
    /// The definition span.
    pub span: Span,
    /// The captured type.
    pub ty: String,
    /// Whether the capture is mutable.
    #[serde(default, skip_serializing_if = "is_false")]
    pub mutable: bool,
    /// 並列コールバックで共有できる組み込みの不変整数リスト。
    #[serde(default, skip_serializing_if = "crate::private_fields::omitted")]
    pub(crate) parallel_int_list: bool,
}

/// Kind of active pattern.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ActivePatternKind {
    /// A partial active pattern.
    Partial,
    /// A total active pattern.
    Total,
}

/// Whether the active pattern returns an Option-like carrier or a direct value.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "carrier", rename_all = "snake_case")]
pub enum ActiveReturnCarrier {
    /// Returns an Option-like value.
    OptionLike,
    /// Returns the value directly.
    Value,
}

/// A typed active pattern definition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedActivePattern {
    /// The active pattern name.
    pub name: String,
    /// The definition span.
    pub span: Span,
    /// The active pattern kind.
    pub kind: ActivePatternKind,
    /// The return carrier.
    pub return_carrier: ActiveReturnCarrier,
    /// Whether the runtime needs a fallthrough to the next arm when the pattern returns None.
    /// Total active patterns always match, so this is false for them.
    pub has_miss_path: bool,
    /// The parameters.
    pub params: Vec<TypedParam>,
    /// 本体と呼出し先から推論した効果。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<String>,
    /// The body expression.
    pub body: TypedExpr,
    /// IDs of referenced dictionaries.
    pub dict_ref_ids: Vec<DictRefId>,
}

/// A typed extern definition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedExtern {
    /// The extern name.
    pub name: String,
    /// The definition span.
    pub span: Span,
    /// The ABI name.
    pub abi: String,
    /// The linker symbol name.
    pub symbol: String,
    /// The parameter contracts.
    pub params: Vec<TypedExternParam>,
    /// The return type.
    pub return_type: String,
    /// Whether it uses C variadic arguments.
    pub varargs: bool,
    /// The normalized calling convention.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calling_convention: Option<String>,
    /// Target triples on which the extern is available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// Ownership contract requested in source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ownership: Option<String>,
    /// Per-parameter and return ownership contract validated and normalized from source.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ownership_contracts: Vec<reml_mir::MirFfiOwnershipContract>,
    /// Libraries requested with `@link`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<reml_mir::extern_links::MirExternLink>,
}

/// A typed extern parameter contract.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedExternParam {
    pub name: String,
    pub ty: String,
}

/// A typed module-level binding.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedModuleBinding {
    /// The binding name.
    pub name: String,
    /// The definition span.
    pub span: Span,
    /// Whether the binding is mutable.
    pub mutable: bool,
    /// The binding type.
    pub ty: String,
    /// The expression bound to the name.
    pub value: TypedExpr,
}

/// A typed expression.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedExpr {
    /// The expression span.
    pub span: Span,
    /// The expression kind.
    pub kind: TypedExprKind,
    /// The expression type.
    pub ty: String,
    /// The standard API ID resolved from the type environment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub std_api_id: Option<StdApiId>,
    /// Stable ID of an internal compiler runtime operation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_call_id: Option<RuntimeCallId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub factory_layout: Option<reml_mir::MirFactoryLayout>,
    /// Dictionary reference IDs used by the expression.
    pub dict_ref_ids: Vec<DictRefId>,
}

/// A frontend witness that a `for` loop source is finite.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedFiniteForWitness {
    pub schema: String,
    pub loop_id: String,
    pub source_kind: String,
    /// 走査の開始位置、更新、終了を記述するモデル。
    pub progress_model: String,
    pub element_type: String,
    pub witness_sha256: String,
}

/// Kind of qualified call.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QualifiedCallKind {
    /// A call to a type method.
    TypeMethod,
    /// A call to a type's associated function.
    TypeAssoc,
    /// A call to a trait method.
    TraitMethod,
    /// An unresolved call kind.
    Unknown,
}

/// Trait witness constraint written explicitly in source.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExplicitWitnessConstraint {
    pub self_type: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trait_arguments: Vec<String>,
}

/// Semantic kind of a resolved static owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResolvedOwnerKind {
    Type,
    Trait,
}

/// Semantic kind of a resolved item slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResolvedItemKind {
    ReceiverMethod,
    AssociatedFunction,
    TraitMethod,
}

/// Qualified call identity independent of its source spelling.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedCallIdentity {
    pub owner_kind: ResolvedOwnerKind,
    pub package_id: String,
    pub def_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declaring_trait_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trait_arguments: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub self_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub witness_id: Option<String>,
    pub item_kind: ResolvedItemKind,
}

/// Call evaluation order independent of syntactic sugar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallEvaluationPlan {
    pub receiver_evaluations: u8,
    pub argument_order: Vec<u32>,
}

/// Resolution information for a qualified call.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QualifiedCall {
    /// The qualified call kind.
    pub kind: QualifiedCallKind,
    /// The owner type or trait name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// The callee name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The resolved implementation ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impl_id: Option<String>,
    /// The witness constraint specified with `via`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub witness: Option<Box<ExplicitWitnessConstraint>>,
    /// Source-independent identity including the definition ID and witness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<Box<ResolvedCallIdentity>>,
    /// Evaluation plan that fixes argument order and evaluates the receiver once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evaluation: Option<Box<CallEvaluationPlan>>,
}

/// A typed statement.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedStmt {
    /// The statement span.
    pub span: Span,
    /// The statement kind.
    pub kind: TypedStmtKind,
}

/// Kind of typed statement.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TypedStmtKind {
    /// A binding statement.
    Let {
        /// The binding pattern.
        pattern: TypedPattern,
        /// The bound value.
        value: TypedExpr,
    },
    /// A mutable binding statement.
    Var {
        /// The binding pattern.
        pattern: TypedPattern,
        /// The bound value.
        value: TypedExpr,
    },
    /// An expression statement.
    Expr {
        /// The expression to evaluate.
        expr: TypedExpr,
    },
    /// An assignment statement.
    Assign {
        /// The assignment target.
        target: TypedExpr,
        /// The value to assign.
        value: Box<TypedExpr>,
        /// Local declaration selected by lexical resolution, for effect checking.
        #[serde(default, skip_serializing_if = "crate::private_fields::omitted")]
        local_var: Option<Span>,
    },
    /// A defer statement.
    Defer {
        /// The expression evaluated later.
        expr: TypedExpr,
    },
    /// A test assertion that permits execution to continue.
    Expect { condition: TypedExpr },
    /// A test assertion that stops the test body on failure.
    Require { condition: TypedExpr },
}

/// `scope` と `race` の実行に使う操作。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskOperation {
    /// スコープを始め、その値を返す。
    ScopeEnter,
    /// 本体が末尾まで進んだスコープで、すべてのタスクの完了を待つ。
    ScopeFinish,
    /// 終わっていないスコープのタスクを取り消し、後始末を待つ。終わっていれば何もしない。
    ScopeClose,
    /// `race` の枝を始める。
    RaceArm,
    /// 最初に終わった枝の番号を返し、残りの枝の後始末を待つ。
    RaceWait,
    /// 選んだ枝の値を取り出す。
    RaceTake,
}

impl TaskOperation {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::ScopeEnter => "scope_enter",
            Self::ScopeFinish => "scope_finish",
            Self::ScopeClose => "scope_close",
            Self::RaceArm => "race_arm",
            Self::RaceWait => "race_wait",
            Self::RaceTake => "race_take",
        }
    }
}

/// Kind of typed expression.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TypedExprKind {
    /// Typed tuple elements.
    Tuple { elements: Vec<TypedExpr> },
    /// Typed array elements, evaluated in source order.
    Array { elements: Vec<TypedExpr> },
    /// 一度だけ評価した値を並べた固定長配列。
    ArrayRepeat { value: Box<TypedExpr>, length: u64 },
    Record {
        fields: Vec<(String, TypedExpr)>,
        type_name: Option<String>,
    },
    /// A literal expression.
    Literal(Literal),
    /// An interpolated string expression.
    InterpolatedString {
        /// The string fragments.
        segments: Vec<TypedInterpolatedStringSegment>,
    },
    /// An explicit cast expression.
    AsCast {
        /// The expression being cast.
        expr: Box<TypedExpr>,
        /// The cast target.
        target: CastTarget,
    },
    /// An identifier reference.
    Identifier {
        /// The referenced identifier.
        ident: Ident,
    },
    /// A function pointer value from a C ABI extern declaration.
    ExternAddress { binding: String },
    /// A function call.
    Call {
        /// The callee expression.
        callee: Box<TypedExpr>,
        /// The arguments.
        args: Vec<TypedExpr>,
        /// Resolution details for a qualified call, if present.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        qualified: Option<QualifiedCall>,
        /// The extern binding name resolved by the type environment.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        extern_binding: Option<String>,
        /// Direct function identity resolved in the lexical scope.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        resolved_function: Option<Box<reml_analysis_model::semantic_query::SemanticDefinitionIdentity>>,
        /// Latent effects introduced at the call site by `plan.run` from the graph carrier.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        invoked_latent_effects: Vec<String>,
        /// 呼び出し位置で具体化した多相関数型の型引数。
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        invocation_types: Vec<String>,
        /// Parameter slots in evaluation order when they differ from ABI order.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        evaluation_order: Vec<usize>,
        /// 型解決でデータコンストラクターへ結び付いた呼出し。
        #[serde(default, skip_serializing_if = "is_false")]
        is_constructor: bool,
    },
    /// Reml の関数を C の関数ポインタに変換した値。
    FunctionAddress { function: Box<TypedExpr> },
    /// A format call.
    FormatCall {
        /// The format string.
        template: String,
        /// The placeholders.
        placeholders: Vec<TypedFormatPlaceholder>,
        /// The arguments.
        args: Vec<TypedExpr>,
    },
    /// A lambda expression.
    Lambda {
        /// 明示した多相関数型の束縛を、呼び出し時の型引数の順に保持する。
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        layout_parameters: Vec<String>,
        /// The parameters.
        params: Vec<TypedParam>,
        /// The optional return type annotation.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        return_annotation: Option<String>,
        /// The body expression.
        body: Box<TypedExpr>,
        /// The captures.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        captures: Vec<TypedLambdaCapture>,
    },
    /// A recursive expression (`rec`).
    Rec {
        /// The expression being bound recursively.
        target: Box<TypedExpr>,
        /// The optional recursive binding name.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ident: Option<Ident>,
    },
    /// A block expression.
    Block {
        /// 公開 MIR に変換する前に評価するブロック。
        #[serde(default, skip_serializing_if = "is_false")]
        comptime: bool,
        /// The statements.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        statements: Vec<TypedStmt>,
        /// The optional tail expression.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tail: Option<Box<TypedExpr>>,
        /// The expressions registered for deferred execution.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        defers: Vec<TypedExpr>,
    },
    /// A return expression.
    Return {
        /// The optional return value.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<Box<TypedExpr>>,
    },
    /// A lexical jump within the current loop boundary.
    LoopControl {
        action: reml_mir::MirLoopAction,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<Box<TypedExpr>>,
    },
    /// An error propagation expression.
    Propagate {
        /// The expression whose result is propagated.
        expr: Box<TypedExpr>,
    },
    /// A binary operation.
    Binary {
        /// The spelling of the operator.
        operator: String,
        /// The left operand.
        left: Box<TypedExpr>,
        /// The right operand.
        right: Box<TypedExpr>,
    },
    /// A field reference.
    FieldAccess {
        /// The receiver expression.
        target: Box<TypedExpr>,
        /// The field identifier.
        field: Ident,
    },
    /// A tuple element reference.
    TupleAccess {
        /// The tuple expression.
        target: Box<TypedExpr>,
        /// The element index.
        index: u32,
    },
    /// An indexing expression.
    Index {
        /// The indexed expression.
        target: Box<TypedExpr>,
        /// The index expression.
        index: Box<TypedExpr>,
    },
    /// A match expression.
    Match {
        /// The scrutinee expression.
        target: Box<TypedExpr>,
        /// The match arms.
        arms: Vec<TypedMatchArm>,
        /// Exhaustiveness witness generated by the type checker.
        coverage: Box<TypedMatchCoverage>,
    },
    /// An if-else expression.
    IfElse {
        /// The condition.
        condition: Box<TypedExpr>,
        /// The then branch.
        then_branch: Box<TypedExpr>,
        /// The else branch.
        else_branch: Box<TypedExpr>,
    },
    /// A while loop.
    While {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pattern: Option<TypedPattern>,
        /// The loop condition.
        condition: Box<TypedExpr>,
        /// The loop body.
        body: Box<TypedExpr>,
    },
    /// 無条件に反復し、break から結果を受け取る。
    Loop { body: Box<TypedExpr> },
    /// A for loop over a finite source or an owned lazy iterator.
    For {
        pattern: TypedPattern,
        iterator: Box<TypedExpr>,
        body: Box<TypedExpr>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        witness: Option<Box<TypedFiniteForWitness>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        iter_element: Option<String>,
    },
    /// An effect invocation.
    PerformCall {
        /// The effect invocation details.
        call: TypedEffectCall,
    },
    /// A resume expression.
    Resume {
        /// The expression for the value passed to resume.
        value: Box<TypedExpr>,
    },
    /// An expression that applies a handler.
    Handle {
        /// The expression to handle.
        target: Box<TypedExpr>,
        /// The handler definition.
        handler: TypedHandlerDecl,
    },
    /// An effect block.
    EffectBlock {
        /// The restricted expression or block.
        body: Box<TypedExpr>,
        /// The normalized upper bound of `effect {tags}`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        bound: Vec<String>,
    },
    /// 別のタスクで実行する本体。型は `() -> T` とする。
    TaskBody {
        /// 計算の本体。
        body: Box<TypedExpr>,
        /// 本体が使う外側の束縛。
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        captures: Vec<TypedLambdaCapture>,
    },
    /// A yield expression.
    Yield {
        /// The yielded expression.
        expr: Box<TypedExpr>,
    },
    /// A spawn expression.
    Spawn {
        /// The expression to spawn.
        expr: Box<TypedExpr>,
    },
    /// A join expression.
    Join {
        /// The expression to join.
        expr: Box<TypedExpr>,
    },
    /// `scope` と `race` を展開した、実行側のタスク操作。
    TaskOp {
        operation: TaskOperation,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        argument: Option<Box<TypedExpr>>,
    },
    /// An unsafe block.
    Unsafe {
        /// The body of the unsafe block.
        body: Box<TypedExpr>,
    },
    /// Inline assembly.
    Asm {
        /// The assembly template.
        template: String,
        /// The output operands.
        outputs: Vec<TypedAsmOutput>,
        /// The input operands.
        inputs: Vec<TypedAsmInput>,
        /// The clobbers.
        clobbers: Vec<String>,
        /// The assembly options.
        options: Vec<String>,
    },
    /// Embedded LLVM IR.
    LlvmIr {
        /// The result type.
        result_type: String,
        /// The IR template.
        template: String,
        /// The input expressions.
        inputs: Vec<TypedExpr>,
    },
    /// An unclassified expression.
    #[serde(rename = "unknown")]
    Unknown,
}

/// A typed interpolated string component.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TypedInterpolatedStringSegment {
    /// A plain text fragment.
    Text { value: String },
    /// An embedded expression.
    Expr { expr: Box<TypedExpr> },
}

/// A typed format placeholder.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedFormatPlaceholder {
    /// The placeholder position.
    pub index: usize,
    /// The placeholder's exact source spelling.
    pub raw: String,
    /// The format specifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec: Option<String>,
}

/// A typed effect invocation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedEffectCall {
    /// The effect name.
    pub effect: Ident,
    /// Identity of the effect and module that own the operation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// The operation name within its owner.
    pub operation: String,
    /// The resolved handler identity, if available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handler_identity: Option<String>,
    /// The argument expression.
    pub argument: Box<TypedExpr>,
}

/// A typed handler definition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedHandlerDecl {
    /// The handler name.
    pub name: Ident,
    /// Resolved owner for a standard effect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// The handler entries.
    pub entries: Vec<TypedHandlerEntry>,
    /// The definition span.
    pub span: Span,
    /// Optional effect metadata.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect_meta: Option<TypedEffectMeta>,
}

/// A typed handler entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TypedHandlerEntry {
    /// A handler for an effect operation.
    Operation {
        /// The operation name.
        name: Ident,
        /// The parameters.
        params: Vec<TypedParam>,
        /// The body expression.
        body: TypedExpr,
        /// The definition span.
        span: Span,
    },
    /// A return handler.
    Return {
        /// The identifier bound to the return value.
        value_ident: Ident,
        /// The body expression.
        body: TypedExpr,
        /// The definition span.
        span: Span,
    },
}

/// Type metadata for an effect.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedEffectMeta {
    /// The optional effect tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect_tag: Option<Ident>,
    /// The optional stage requirement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<StageRequirement>,
    /// The optional capability ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capability_id: Option<String>,
}

/// Type information for an inline assembly output.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedAsmOutput {
    /// The constraint string.
    pub constraint: String,
    /// The output target expression.
    pub target: Box<TypedExpr>,
}

/// Type information for an inline assembly input.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedAsmInput {
    /// The constraint string.
    pub constraint: String,
    /// The input expression.
    pub expr: Box<TypedExpr>,
}

/// A typed match arm.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedMatchArm {
    /// The match pattern.
    pub pattern: TypedPattern,
    /// The optional guard condition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard: Option<TypedExpr>,
    /// The optional alias.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    /// The body expression.
    pub body: TypedExpr,
}

/// Exhaustiveness witness owned by the type checker.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TypedMatchCoverage {
    /// Schema for the serialized witness.
    pub schema: String,
    /// Match identity derived from the function identity and structural path.
    pub match_id: String,
    /// The exhaustiveness analysis domain.
    pub domain: TypedMatchCoverageDomain,
    /// Nominal identity of a finite sum type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nominal_identity: Option<String>,
    /// The domain's canonical constructors.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constructors: Vec<String>,
    /// Arm coverage in source order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arms: Vec<TypedMatchArmCoverage>,
    /// Whether the arms cover the entire domain.
    pub exhaustive: bool,
    /// The missing constructors.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing_constructors: Vec<String>,
    /// Indices of unreachable arms.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unreachable_arm_indices: Vec<usize>,
    /// The canonical digest of the witness.
    pub coverage_sha256: String,
}

/// Closed domain classification for match coverage.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TypedMatchCoverageDomain {
    #[default]
    Unsupported,
    Bool,
    Option,
    Result,
    FiniteSum,
    RecordProduct,
}

/// Structured contribution of one match arm to the coverage domain.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedMatchArmCoverage {
    pub index: usize,
    pub pattern_class: TypedMatchPatternClass,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constructors: Vec<String>,
    pub has_guard: bool,
}

/// Closed classification of patterns for verification eligibility.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TypedMatchPatternClass {
    Wildcard,
    Variable,
    Literal,
    Constructor,
    Record,
    Binding,
    Or,
    Unsupported,
}

/// A typed pattern.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedPattern {
    /// The pattern span.
    pub span: Span,
    /// The type of the value being matched.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ty: Option<String>,
    /// The pattern kind.
    pub kind: TypedPatternKind,
}

/// Kind of typed pattern.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TypedPatternKind {
    /// A wildcard.
    Wildcard,
    /// A variable binding.
    Var {
        /// The binding name.
        name: String,
    },
    /// A literal.
    Literal(Literal),
    /// A tuple pattern.
    Tuple {
        /// The element patterns.
        elements: Vec<TypedPattern>,
    },
    /// A record pattern.
    Record {
        /// The fields.
        fields: Vec<TypedPatternRecordField>,
        /// Whether the pattern includes `..`.
        has_rest: bool,
    },
    /// A constructor pattern.
    Constructor {
        /// The constructor name.
        name: String,
        /// The argument patterns.
        args: Vec<TypedPattern>,
    },
    /// A binding pattern.
    Binding {
        /// The binding name.
        name: String,
        /// The nested pattern.
        pattern: Box<TypedPattern>,
    },
    /// An or-pattern.
    Or {
        /// The alternative patterns.
        variants: Vec<TypedPattern>,
    },
    /// A slice pattern.
    Slice {
        /// The slice elements.
        elements: Vec<TypedSlicePatternItem>,
    },
    /// A range pattern.
    Range {
        /// The optional lower bound pattern.
        start: Option<Box<TypedPattern>>,
        /// The optional upper bound pattern.
        end: Option<Box<TypedPattern>>,
        /// Whether the upper bound is inclusive.
        inclusive: bool,
    },
    /// A regular expression pattern.
    Regex {
        /// The regular expression string.
        pattern: String,
    },
    /// An active pattern invocation.
    ActivePattern {
        /// The active pattern name.
        name: String,
        /// Whether the active pattern is partial.
        is_partial: bool,
        /// The optional argument pattern.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        argument: Option<Box<TypedPattern>>,
    },
}

/// A field in a typed record pattern.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedPatternRecordField {
    /// The field name.
    pub key: String,
    /// The optional field pattern.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<Box<TypedPattern>>,
}

/// An element of a typed slice pattern.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TypedSlicePatternItem {
    /// An element pattern.
    #[serde(with = "crate::parser::ast::nested_value")]
    Element(TypedPattern),
    /// A rest element.
    Rest {
        /// The optional name bound to the rest.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ident: Option<String>,
    },
}

/// Dictionary reference information.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DictRef {
    /// The dictionary reference ID.
    pub id: DictRefId,
    /// The referenced implementation ID.
    pub impl_id: String,
    /// The reference span.
    pub span: Span,
    /// Requirements for resolving the reference.
    pub requirements: Vec<String>,
    /// The referenced type.
    pub ty: String,
    /// Versioned witness produced by the canonical solver.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub witness: Option<TraitWitness>,
}

/// Logical representation of a `reml.trait-witness/1` witness.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraitWitness {
    pub schema: String,
    pub trait_definition_package: String,
    pub trait_module_path: String,
    pub trait_declaration_name: String,
    pub trait_declaration_id: String,
    pub trait_schema_version: u16,
    pub trait_identity: String,
    pub impl_identity: String,
    pub self_type: String,
    pub explicit_args: Vec<String>,
    pub substitution: Vec<TraitWitnessBinding>,
    pub method_slots: Vec<TraitWitnessSlot>,
    pub const_slots: Vec<TraitWitnessSlot>,
    pub associated_type_slots: Vec<TraitWitnessSlot>,
    pub nested_witnesses: Vec<TraitWitness>,
}

impl TraitWitness {
    pub(crate) fn is_native_io_resource(&self) -> bool {
        self.trait_definition_package == "stdlib"
            && self.trait_module_path == "std.io"
            && matches!(
                (
                    self.trait_declaration_name.as_str(),
                    self.impl_identity.as_str()
                ),
                (
                    "Reader",
                    "std.io.Reader.native_resource" | "std.io.Reader.native_file"
                ) | (
                    "Writer",
                    "std.io.Writer.native_resource" | "std.io.Writer.native_file"
                )
            )
    }
}

/// A generic substitution in the witness.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraitWitnessBinding {
    pub parameter: String,
    pub ty: String,
}

/// An associated item slot independent of source ordinal.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraitWitnessSlot {
    pub id: String,
    pub name: String,
    pub implementation: String,
}

/// Type scheme information.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchemeInfo {
    /// The scheme ID.
    pub id: usize,
    /// The quantified variables.
    pub quantifiers: Vec<String>,
    /// The constraints.
    pub constraints: Vec<String>,
    /// Structured obligations for user-defined traits.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trait_obligations: Vec<TraitObligationInfo>,
    /// The canonical effect row propagated at a call.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<String>,
    /// The allocation summary propagated at a call.
    #[serde(default)]
    pub allocation_summary: reml_mir::MirAllocationSummary,
    /// The body of the type scheme.
    pub ty: String,
    /// 型変数、入出力、潜在効果を保った関数型。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub callable_type: Option<crate::typeck::Type>,
    /// Futureの受け渡しと実行に関する型契約。
    /// Latent execution graph contracts for each nested position in a type.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub execution_graph_types: Vec<TypedExecutionGraphType>,
}

impl TypedFunction {
    /// 関数型で確定した行を成果物に渡す。未確定の場合も検査済みの部分を渡す。
    pub(crate) fn exported_call_effects(
        &self,
        scheme: Option<&SchemeInfo>,
    ) -> reml_analysis_model::effect_row::CallableEffectRow {
        use reml_analysis_model::effect_row::CallableEffectRow;
        match scheme
            .and_then(|scheme| scheme.callable_type.as_ref())
            .and_then(|ty| ty.call_effects())
        {
            Some(row) => CallableEffectRow::new(row.to_vec(), true),
            None => CallableEffectRow::new(
                self.effects.clone(),
                self.effect_details
                    .as_ref()
                    .map_or(!self.unresolved_effects, |details| {
                        details.declared_upper_bound.is_some() || details.inference_complete
                    }),
            ),
        }
    }
}

/// Internal `ExecutionGraph<I, O>` contract retained across the typed AST and MIR boundary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedExecutionGraphType {
    pub path: String,
    pub input: String,
    pub output: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub latent_effects: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub required_capabilities: Vec<TypedExecutionGraphCapability>,
    pub capture: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedExecutionGraphCapability {
    pub id: String,
    pub stage: String,
}

/// Public representation of a trait obligation retained in a scheme.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraitObligationInfo {
    pub trait_module: String,
    pub trait_name: String,
    pub trait_schema_version: u16,
    pub target_ty: String,
    pub arguments: Vec<String>,
    pub span: Span,
}

// リスト生成中の内部操作だけに付ける。MIR では標準のバッファ操作に戻す。
pub(crate) const LIST_STORAGE_PREFIX: &str = "$list_storage$";
