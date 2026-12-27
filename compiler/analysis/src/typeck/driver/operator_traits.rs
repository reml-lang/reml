//! 算術演算子に対応する標準トレイト。
//!
//! 演算子は、利用者が同じ名前のトレイトを宣言しても、ここで定める同一性だけを使う。

use super::{
    BuiltinType, FunctionSignature, Ident, Param, Pattern, PatternKind, Span, StructuredTraitRef,
    TraitDecl, TraitIdentity, TraitImplEntry, TraitImplIndex, TraitItem, TraitItemKind,
    TraitObligationKey, Type, TypeAnnot, TypeEnv, TypeKind,
};
use reml_contracts::float_math::complex;
use reml_contracts::trait_environment::TraitIdentity as ArtifactTraitIdentity;

/// 演算子が使うトレイトとメソッド。
#[derive(Clone, Copy)]
pub(super) struct OperatorTrait {
    pub(super) name: &'static str,
    pub(super) qualified: &'static str,
    pub(super) method: &'static str,
    binary: bool,
}

const fn operator(
    name: &'static str,
    qualified: &'static str,
    method: &'static str,
    binary: bool,
) -> OperatorTrait {
    OperatorTrait {
        name,
        qualified,
        method,
        binary,
    }
}

const TRAITS: [OperatorTrait; 6] = [
    operator("Add", "std.prelude.Add", "add", true),
    operator("Sub", "std.prelude.Sub", "sub", true),
    operator("Mul", "std.prelude.Mul", "mul", true),
    operator("Div", "std.prelude.Div", "div", true),
    operator("Rem", "std.prelude.Rem", "rem", true),
    operator("Neg", "std.prelude.Neg", "neg", false),
];
const OUTPUT: &str = "Output";
pub(super) const NEG: OperatorTrait = TRAITS[5];

/// 二項演算子の記号からトレイトを選ぶ。
pub(super) fn binary(symbol: &str) -> Option<OperatorTrait> {
    let index = ["+", "-", "*", "/", "%"]
        .iter()
        .position(|candidate| *candidate == symbol)?;
    Some(TRAITS[index])
}

/// メソッドの名前と、レシーバーを除く引数の数からトレイトを選ぶ。
pub(super) fn by_method(method: &str, arguments: usize) -> Option<OperatorTrait> {
    TRAITS
        .into_iter()
        .find(|operator| operator.method == method && usize::from(operator.binary) == arguments)
}

pub(in crate::typeck) fn is_operator_trait(identity: &TraitIdentity) -> bool {
    identity.definition_package == "stdlib"
        && identity.module_path == "std.prelude"
        && TRAITS
            .iter()
            .any(|operator| operator.name == identity.declaration_name)
}

/// 制約に書いた演算子の結果の型。`T: Add` は、`T + T` の結果も `T` であることを表す。
///
/// `float: Mul<T>` のように右辺だけが型パラメータなら、結果も右辺と同じ `T` になる。
pub(in crate::typeck) fn bound_result<'a>(target: &'a Type, arguments: &'a [Type]) -> &'a Type {
    match arguments {
        [right] if target.free_type_variables().is_empty()
            && !right.free_type_variables().is_empty() => right,
        _ => target,
    }
}

pub(super) fn bound_output(
    identity: &TraitIdentity,
    target: &Type,
) -> std::collections::BTreeMap<String, Type> {
    is_operator_trait(identity)
        .then(|| (OUTPUT.to_owned(), target.clone()))
        .into_iter()
        .collect()
}

/// 演算子のトレイトから、ソースに書く記号を選ぶ。
pub(super) fn symbol(identity: &TraitIdentity) -> Option<&'static str> {
    is_operator_trait(identity).then(|| {
        TRAITS
            .into_iter()
            .find(|operator| operator.name == identity.declaration_name)
            .map_or("", symbol_of)
    })
}

pub(super) fn symbol_of(operator: OperatorTrait) -> &'static str {
    match operator.name {
        "Add" => "+",
        "Mul" => "*",
        "Div" => "/",
        "Rem" => "%",
        _ => "-",
    }
}

const BUILTIN_IMPL: &str = "language.operator::";

/// 言語が基本型に用意した演算子の実装か。
pub(in crate::typeck) fn is_builtin_impl(impl_identity: &str) -> bool {
    impl_identity.starts_with(BUILTIN_IMPL)
}

/// 辞書に載せた組み込みの演算を計算する方法。
pub(super) enum BuiltinImpl {
    /// 演算子の式。
    Symbol(&'static str),
    /// 標準ライブラリの関数。
    Function(&'static str),
}

/// 複素数どうしの演算を計算する標準関数。
fn complex_function(operator: OperatorTrait) -> Option<&'static str> {
    let operation = match operator.name {
        "Add" => complex::Operation::Add,
        "Sub" => complex::Operation::Sub,
        "Mul" => complex::Operation::Mul,
        _ => return None,
    };
    Some(operation.path())
}

/// 辞書に載せた組み込みの演算なら、その計算の方法を返す。
pub(super) fn builtin_impl(impl_identity: &str) -> Option<BuiltinImpl> {
    let (name, target) = impl_identity.strip_prefix(BUILTIN_IMPL)?.split_once('<')?;
    let operator = TRAITS.into_iter().find(|operator| operator.name == name)?;
    if target.strip_suffix('>') == Some(complex::TYPE_NAME) {
        return complex_function(operator).map(BuiltinImpl::Function);
    }
    Some(BuiltinImpl::Symbol(symbol_of(operator)))
}

/// 組み込みの数値、文字列、複素数の演算を、標準トレイトの実装として証明できるようにする。
///
/// 具体的な型の演算は式の検査が直接扱うので、ここの項目は制約の証明と辞書だけが使う。
pub(super) fn register_builtin_impls(index: &mut TraitImplIndex) {
    use BuiltinType::*;
    let numeric = [
        Int, Int8, Int16, Int32, UInt, UInt8, UInt16, UInt32, Float, Float32,
    ];
    for operator in TRAITS {
        let types = numeric
            .into_iter()
            .filter(|ty| operator.binary || ty.is_signed_integer() || ty.is_float())
            .chain((operator.name == "Add").then_some(Str))
            .map(|builtin| (builtin.as_str(), Type::builtin(builtin)))
            .chain(complex_function(operator).map(|_| {
                (
                    complex::TYPE_NAME,
                    Type::app(complex::TYPE_NAME, Vec::new()),
                )
            }));
        for (name, ty) in types {
            let arguments = operator.binary.then(|| ty.clone()).into_iter();
            let label = super::normalize_impl_target_for_match(&ty.label());
            let key = TraitObligationKey {
                trait_ref: StructuredTraitRef {
                    identity: identity(operator),
                    arguments: operator.binary.then(|| label.clone()).into_iter().collect(),
                },
                target: label,
            };
            index.entry(key).or_default().push(TraitImplEntry {
                impl_id: format!("{BUILTIN_IMPL}{}<{name}>", operator.name),
                trait_identity: identity(operator),
                head_target: ty.clone(),
                head_arguments: arguments.collect(),
                generic_parameters: Vec::new(),
                dictionary_bounds: 0,
                requirements: Vec::new(),
                associated_types: bound_output(&identity(operator), &ty),
            });
        }
    }
}

/// 演算子のメソッド名。
pub(super) fn method(identity: &TraitIdentity) -> Option<&'static str> {
    is_operator_trait(identity).then(|| {
        TRAITS
            .iter()
            .find(|operator| operator.name == identity.declaration_name)
            .map_or("", |operator| operator.method)
    })
}

fn identity(operator: OperatorTrait) -> TraitIdentity {
    TraitIdentity {
        definition_package: "stdlib".into(),
        module_path: "std.prelude".into(),
        declaration_name: operator.name.into(),
        declaration_id: format!("std.prelude::{}", operator.name),
        schema_version: 1,
    }
}

/// ソースでトレイトを指す名前。型の位置に書いた `std.prelude.Add` は `::` 区切りになる。
fn names(operator: OperatorTrait) -> [String; 3] {
    [
        operator.name.into(),
        operator.qualified.into(),
        operator.qualified.replace('.', "::"),
    ]
}

/// パッケージの成果物に書く同一性を、型検査で使う同一性へ戻す。
pub(super) fn from_artifact(artifact: &ArtifactTraitIdentity) -> Option<TraitIdentity> {
    TRAITS
        .into_iter()
        .find(|operator| *artifact == ArtifactTraitIdentity::operator(operator.name))
        .map(identity)
}

/// 型検査で使う同一性、ソースで使う名前、成果物に書く同一性の組。
pub(in crate::typeck) fn artifact_identities(
) -> impl Iterator<Item = (String, [String; 3], ArtifactTraitIdentity)> {
    TRAITS.into_iter().map(|operator| {
        (
            identity(operator).canonical_id(),
            names(operator),
            ArtifactTraitIdentity::operator(operator.name),
        )
    })
}

pub(super) fn register(env: &mut TypeEnv) {
    for operator in TRAITS {
        let identity = identity(operator);
        for name in names(operator) {
            env.insert_trait_identity(&name, identity.clone());
            env.insert_trait_arity(name, usize::from(operator.binary));
        }
    }
}

/// `trait Add<Rhs> { type Output; fn add(self, other: Rhs) -> Output }` と同じ宣言を作る。
pub(super) fn declarations() -> impl Iterator<Item = TraitDecl> {
    let span = Span::default();
    let ident = move |name: &str| Ident {
        name: name.into(),
        span,
    };
    let annotation = move |name: &str| TypeAnnot {
        kind: TypeKind::Ident { name: ident(name) },
        annotation_kind: None,
        span,
    };
    let parameter = move |name: &str, type_annotation| Param {
        external_label: None,
        pattern: Pattern {
            kind: PatternKind::Var(ident(name)),
            span,
        },
        type_annotation,
        default: None,
        span,
    };
    TRAITS.into_iter().map(move |operator| {
        let mut params = vec![parameter("self", None)];
        if operator.binary {
            params.push(parameter("other", Some(annotation("Rhs"))));
        }
        let item = |kind| TraitItem {
            attrs: Vec::new(),
            kind,
            span,
        };
        TraitDecl {
            name: ident(operator.qualified),
            generics: operator.binary.then(|| ident("Rhs")).into_iter().collect(),
            where_clause: Vec::new(),
            items: vec![
                item(TraitItemKind::AssociatedType {
                    name: ident(OUTPUT),
                    bounds: Vec::new(),
                    default: None,
                }),
                item(TraitItemKind::Function {
                    signature: Box::new(FunctionSignature {
                        name: ident(operator.method),
                        qualified_name: None,
                        generics: Vec::new(),
                        params,
                        varargs: false,
                        ret_type: Some(annotation(OUTPUT)),
                        where_clause: Vec::new(),
                        effect: None,
                        is_async: false,
                        is_unsafe: false,
                        is_prop: false,
                        span,
                    }),
                    default_body: None,
                }),
            ],
            span,
        }
    })
}
