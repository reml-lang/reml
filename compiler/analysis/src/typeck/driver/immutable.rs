//! 値の表現に基づく不変性、共有、安定したキー比較、コピー、C の値としての読み書きの証明。

use super::{
    apply_substitution_fully, builtin_c_integer, lookup_named_type_decl,
    type_from_annotation_with_alias_args, BuiltinType, DeclKind, HashMap, Module, Span, Substitution,
    TraitIdentity, TraitObligation, Type, TypeDeclBody, TypeDeclKind, TypeDeclVariantPayload,
    TypeEnv, TypecheckViolation,
};
use crate::parser::ast::TypeAnnot;
use crate::typeck::traits::solve::TRAIT_SOLVER_MAX_DEPTH;
use reml_contracts::float_math::complex::TYPE_NAME as COMPLEX_TYPE;

pub(super) fn identity() -> TraitIdentity {
    TraitIdentity::local("language.prelude", "Immutable")
}

pub(super) fn collection_key_identity() -> TraitIdentity {
    TraitIdentity::local("language.prelude", "CollectionKey")
}

pub(super) fn shareable_identity() -> TraitIdentity {
    TraitIdentity::local("language.prelude", "Shareable")
}

/// C ポインタの先に置き、直接読み書きできる値。
pub(super) fn c_value_identity() -> TraitIdentity {
    TraitIdentity::local("language.prelude", "CValue")
}

/// C ポインタの先を、1つの命令でアトミックに読み書きできる値。
pub(super) fn atomic_value_identity() -> TraitIdentity {
    TraitIdentity::local("language.prelude", "AtomicValue")
}

/// C ポインタの先で、アトミックに加算やビット演算ができる整数。
pub(super) fn atomic_integer_identity() -> TraitIdentity {
    TraitIdentity::local("language.prelude", "AtomicInteger")
}

/// C に預けたまま、同じ値を何度も読み出せる値。
pub(super) fn held_value_identity() -> TraitIdentity {
    TraitIdentity::local("language.prelude", "HeldValue")
}

fn copy_identity() -> TraitIdentity {
    TraitIdentity::local("language.prelude", "Copy")
}

/// 型検査だけで判定し、実行時の辞書を持たない、言語が用意した制約。
pub(super) fn markers() -> [TraitIdentity; 9] {
    [
        copy_identity(),
        TraitIdentity::local("language.prelude", "Integer"),
        identity(),
        collection_key_identity(),
        shareable_identity(),
        c_value_identity(),
        atomic_value_identity(),
        atomic_integer_identity(),
        held_value_identity(),
    ]
}

pub(super) fn copy_scalar_types() -> impl Iterator<Item = BuiltinType> {
    [
        BuiltinType::Int,
        BuiltinType::Int8,
        BuiltinType::Int16,
        BuiltinType::Int32,
        BuiltinType::UInt,
        BuiltinType::UInt8,
        BuiltinType::UInt16,
        BuiltinType::UInt32,
        BuiltinType::Float,
        BuiltinType::Float32,
        BuiltinType::MemorySize,
        BuiltinType::MemoryOffset,
        BuiltinType::MemoryAddress,
        BuiltinType::CSize,
        BuiltinType::CPtrDiff,
        BuiltinType::Bool,
        BuiltinType::Char,
        BuiltinType::Unit,
    ]
    .into_iter()
    .chain(
        reml_mir::c_scalar::CIntegerType::ALL
            .iter()
            .filter_map(|ty| match builtin_c_integer(ty.mir_token()) {
                ty @ Some(BuiltinType::CInteger(_)) => ty,
                _ => None,
            }),
    )
}

pub(super) fn requirement_proof<'a>(
    env: &'a TypeEnv,
    assumptions: &'a [TraitObligation],
    substitution: &'a Substitution,
) -> impl Fn(&TraitIdentity, &Type) -> Option<bool> + 'a {
    let immutable = identity();
    let collection_key = collection_key_identity();
    let shareable = shareable_identity();
    let copy = copy_identity();
    let c_value = c_value_identity();
    let atomic_value = atomic_value_identity();
    let atomic_integer = atomic_integer_identity();
    let held_value = held_value_identity();
    let integer = TraitIdentity::local("language.prelude", "Integer");
    move |trait_identity, target| {
        if *trait_identity == integer {
            let target = apply_substitution_fully(substitution, target);
            return target.free_type_variables().is_empty().then(|| {
                matches!(target, Type::Builtin(builtin) if builtin.is_integer())
            });
        }
        let guarantee = if *trait_identity == immutable {
            Guarantee::Immutable
        } else if *trait_identity == collection_key {
            Guarantee::CollectionKey
        } else if *trait_identity == shareable {
            Guarantee::Shareable
        } else if *trait_identity == copy {
            Guarantee::Copy
        } else if *trait_identity == c_value {
            Guarantee::CValue
        } else if *trait_identity == atomic_value {
            Guarantee::AtomicValue
        } else if *trait_identity == atomic_integer {
            Guarantee::AtomicInteger
        } else if *trait_identity == held_value {
            Guarantee::HeldValue
        } else {
            return None;
        };
        let target = apply_substitution_fully(substitution, target);
        let proven = proves(&target, env, assumptions, substitution, guarantee);
        if guarantee == Guarantee::Copy && !proven {
            // 構造的な証明が得られない場合は、通常のトレイト解決へ戻す。
            None
        } else {
            Some(proven)
        }
    }
}

fn proves(
    target: &Type,
    env: &TypeEnv,
    assumptions: &[TraitObligation],
    substitution: &Substitution,
    guarantee: Guarantee,
) -> bool {
    let marker = match guarantee {
        Guarantee::Immutable => identity(),
        Guarantee::CollectionKey => collection_key_identity(),
        Guarantee::Shareable => shareable_identity(),
        Guarantee::Copy => copy_identity(),
        Guarantee::CValue => c_value_identity(),
        Guarantee::AtomicValue => atomic_value_identity(),
        Guarantee::AtomicInteger => atomic_integer_identity(),
        Guarantee::HeldValue => held_value_identity(),
    };
    // アトミックに計算できる整数は、アトミックに読み書きでき、普通の読み書きもできる。
    let implied = match guarantee {
        Guarantee::CValue => &[atomic_value_identity(), atomic_integer_identity()][..],
        Guarantee::AtomicValue => &[atomic_integer_identity()][..],
        // 共有できる値と C の値は、読み出すたびに写せる。
        Guarantee::HeldValue => &[
            shareable_identity(),
            c_value_identity(),
            atomic_value_identity(),
            atomic_integer_identity(),
        ][..],
        _ => &[],
    };
    let assumptions = assumptions
        .iter()
        .filter(|bound| bound.trait_identity == marker || implied.contains(&bound.trait_identity))
        .map(|bound| apply_substitution_fully(substitution, &bound.target_ty))
        .filter(|ty| !ty.free_type_variables().is_empty())
        .collect();
    Proof {
        env,
        assumptions,
        visiting: Vec::new(),
        guarantee,
    }
    .check(target)
}

pub(super) fn can_copy(ty: &Type, state: &super::InferState<'_, '_>) -> bool {
    state_proves(ty, state, Guarantee::Copy)
}

/// 値を写して、元の値と一緒に使えるか。
pub(super) fn can_share(ty: &Type, state: &super::InferState<'_, '_>) -> bool {
    state_proves(ty, state, Guarantee::Shareable)
}

/// 型だけで、値を写せると分かるか。
pub(super) fn is_shareable(ty: &Type, env: &TypeEnv) -> bool {
    proves(ty, env, &[], &Substitution::default(), Guarantee::Shareable)
}

/// 利用者が別名で宣言し、値を共有できるレコードの、構造で書いた型。
///
/// 別名の名前だけでは、実行側にフィールドの並びが伝わらない。
pub(super) fn shared_record_shape(
    ty: &Type,
    env: &super::TypeEnv,
    shares: impl Fn(&Type) -> bool,
) -> Option<Type> {
    if let Type::Ref { target, mutable } = ty {
        let shape = shared_record_shape(target, env, shares)?;
        return Some(Type::reference(shape, *mutable));
    }
    let Type::App { constructor, .. } = ty else {
        return None;
    };
    if !env.is_user_type(constructor.as_str()) {
        return None;
    }
    let shape = super::expand_type_aliases(ty, env, &mut Vec::new());
    (matches!(shape, Type::Record { .. }) && shares(&shape)).then_some(shape)
}

fn state_proves(ty: &Type, state: &super::InferState<'_, '_>, guarantee: Guarantee) -> bool {
    proves(
        ty,
        state.env,
        state.context.where_trait_obligations,
        state.solver.substitution(),
        guarantee,
    )
}

pub(super) fn validate_declarations(module: &Module) -> Vec<TypecheckViolation> {
    module
        .decls
        .iter()
        .filter_map(|declaration| {
            let name = match &declaration.kind {
                DeclKind::Trait(declaration) => &declaration.name,
                DeclKind::Impl(declaration) => &declaration.trait_ref.as_ref()?.name,
                _ => return None,
            };
            let (code, message) = match name.name.as_str() {
                "Immutable" => (
                    "type.immutable.sealed",
                    "Immutable は値の表現から型検査器が判定します。宣言や手書きの実装はできません。",
                ),
                "CollectionKey" => (
                    "type.collection_key.sealed",
                    "CollectionKey は値の比較規則から型検査器が判定します。宣言や手書きの実装はできません。",
                ),
                "Shareable" => (
                    "type.shareable.sealed",
                    "Shareable は値の所有権に基づいて型検査器が判定します。宣言や手書きの実装はできません。",
                ),
                "AtomicInteger" => (
                    "type.atomic_integer.sealed",
                    "AtomicInteger は C の値としての配置から型検査器が判定します。宣言や手書きの実装はできません。",
                ),
                "HeldValue" => (
                    "type.held_value.sealed",
                    "HeldValue は値の所有権に基づいて型検査器が判定します。宣言や手書きの実装はできません。",
                ),
                "AtomicValue" => (
                    "type.atomic_value.sealed",
                    "AtomicValue は C の値としての配置から型検査器が判定します。宣言や手書きの実装はできません。",
                ),
                "CValue" => (
                    "type.c_value.sealed",
                    "CValue は C の値としての配置から型検査器が判定します。宣言や手書きの実装はできません。",
                ),
                _ => return None,
            };
            Some(TypecheckViolation::unique_ownership(name.span, code, message, Vec::new()))
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Guarantee {
    Immutable,
    Shareable,
    CollectionKey,
    Copy,
    CValue,
    AtomicValue,
    AtomicInteger,
    HeldValue,
}

struct Proof<'a> {
    env: &'a TypeEnv,
    assumptions: Vec<Type>,
    visiting: Vec<(String, Vec<Type>)>,
    guarantee: Guarantee,
}

impl Proof<'_> {
    fn check(&mut self, ty: &Type) -> bool {
        if self.assumptions.contains(ty) {
            return true;
        }
        if matches!(
            self.guarantee,
            Guarantee::CValue | Guarantee::AtomicValue | Guarantee::AtomicInteger
        ) {
            let ty = super::expand_type_aliases(ty, self.env, &mut Vec::new());
            return self.assumptions.contains(&ty)
                || match self.guarantee {
                    Guarantee::AtomicValue => super::c_structs::atomic_value_type(&ty),
                    Guarantee::AtomicInteger => super::c_structs::atomic_integer_type(&ty),
                    _ => super::c_structs::pointer_value_type(&ty, self.env),
                };
        }
        match ty {
            Type::Builtin(ty) => match self.guarantee {
                Guarantee::Immutable | Guarantee::Shareable | Guarantee::HeldValue => {
                    !matches!(ty, BuiltinType::MemoryAddress | BuiltinType::Unknown)
                }
                Guarantee::CollectionKey => {
                    ty.is_numeric()
                        || matches!(
                            ty,
                            BuiltinType::Bool
                                | BuiltinType::Char
                                | BuiltinType::Str
                                | BuiltinType::Bytes
                                | BuiltinType::Unit
                        )
                }
                Guarantee::Copy => copy_scalar_types().any(|scalar| scalar == *ty),
                Guarantee::CValue | Guarantee::AtomicValue | Guarantee::AtomicInteger => {
                    unreachable!("C の値の判定は済んでいる")
                }
            },
            // 関数の値と C の番地は、参照を増やすか写すだけで読み出せる。
            Type::Arrow { .. } if self.guarantee == Guarantee::HeldValue => true,
            Type::App { constructor, .. }
                if self.guarantee == Guarantee::HeldValue
                    && matches!(constructor.as_str(), "CPtr" | "CMutPtr" | "FnPtr") =>
            {
                true
            }
            Type::App { constructor, arguments } if constructor == "Tuple" => {
                arguments.iter().all(|ty| self.check(ty))
            }
            Type::Slice { .. } if self.guarantee == Guarantee::Copy => false,
            Type::Record { fields } => fields.values().all(|ty| self.check(ty)),
            Type::Slice { element } | Type::FixedArray { element, .. }
                if self.guarantee != Guarantee::CollectionKey =>
            {
                self.check(element)
            }
            Type::App {
                constructor,
                arguments,
            } => self.check_declared(constructor, arguments),
            _ => false,
        }
    }

    fn check_declared(&mut self, name: &str, arguments: &[Type]) -> bool {
        if self.guarantee == Guarantee::Copy && name == COMPLEX_TYPE {
            return true;
        }
        let Some(declaration) = lookup_named_type_decl(self.env, name) else {
            return false;
        };
        if declaration.generics.len() != arguments.len() {
            return false;
        }
        // 標準ライブラリの型、直和型と、値に意味を付ける `newtype` は、中身が `Copy` でも自動ではコピーできない。
        if self.guarantee == Guarantee::Copy
            && (matches!(declaration.kind, TypeDeclKind::Sum | TypeDeclKind::Newtype)
                || declaration.span == Span::default())
        {
            return false;
        }
        if declaration.span == Span::default() {
            match (self.guarantee, declaration.name.as_str()) {
                (_, "Option" | "Result")
                | (
                    Guarantee::Immutable | Guarantee::Shareable | Guarantee::HeldValue,
                    "List" | "Map" | "Set",
                )
                | (Guarantee::Immutable, "Box") => {
                    return arguments.iter().all(|ty| self.check(ty));
                }
                // `TypeRef<T>` は型記述を持つ読み取り専用の値で、`T` の値は持たない。
                (
                    Guarantee::Immutable | Guarantee::Shareable | Guarantee::HeldValue,
                    "Grapheme" | "Json" | "Ordering" | "TypeRef",
                ) => return true,
                // 持ち主が何人いても、読み書きはアトミックに行う。
                (Guarantee::Shareable | Guarantee::HeldValue, "Atomic") => return true,
                _ => {}
            }
        }
        if declaration.kind == TypeDeclKind::Opaque {
            return false;
        }

        // 同じ実体型への再帰を許す。関連型の選択に影響する型引数も照合する。
        let key = (name.to_owned(), arguments.to_vec());
        if self.visiting.contains(&key) {
            return self.guarantee != Guarantee::Copy;
        }
        if self.visiting.len() >= TRAIT_SOLVER_MAX_DEPTH {
            return false;
        }
        self.visiting.push(key);
        let arguments = declaration
            .generics
            .iter()
            .cloned()
            .zip(arguments.iter().cloned())
            .collect();
        let immutable = declaration
            .record_fields
            .iter()
            .all(|field| self.check_field(&field.ty, &arguments))
            && match &declaration.body {
                Some(TypeDeclBody::Alias { ty } | TypeDeclBody::Newtype { ty }) => {
                    self.check_field(ty, &arguments)
                }
                Some(TypeDeclBody::Sum { variants }) => {
                    variants.iter().all(|variant| match &variant.payload {
                        Some(TypeDeclVariantPayload::Tuple { elements }) => elements
                            .iter()
                            .all(|item| self.check_field(&item.ty, &arguments)),
                        Some(TypeDeclVariantPayload::Record { fields, has_rest }) => {
                            !has_rest
                                && fields
                                    .iter()
                                    .all(|field| self.check_field(&field.ty, &arguments))
                        }
                        None => true,
                    })
                }
                None => {
                    declaration.kind == TypeDeclKind::CStruct
                        && !declaration.record_fields.is_empty()
                }
            };
        self.visiting.pop();
        immutable
    }

    fn check_field(&mut self, field: &TypeAnnot, arguments: &HashMap<String, Type>) -> bool {
        let mut diagnostics = Vec::new();
        let ty = type_from_annotation_with_alias_args(
            field,
            None,
            Some(arguments),
            self.env,
            &mut diagnostics,
        );
        diagnostics.is_empty() && ty.is_some_and(|ty| self.check(&ty))
    }
}
