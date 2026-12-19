//! Structured identities for trait declarations, references, and implementations.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::span::Span;
use crate::typeck::Type;

/// Trait identity, including its declaring module.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct TraitIdentity {
    pub definition_package: String,
    pub module_path: String,
    pub declaration_name: String,
    pub declaration_id: String,
    pub schema_version: u16,
}

impl TraitIdentity {
    pub(crate) fn local(module_path: impl Into<String>, name: impl Into<String>) -> Self {
        let module_path = module_path.into();
        let declaration_name = name.into();
        Self {
            definition_package: "<current>".to_string(),
            declaration_id: format!("{module_path}::{declaration_name}"),
            module_path,
            declaration_name,
            schema_version: 1,
        }
    }

    pub(crate) fn resolved_local(
        package: impl Into<String>,
        module_path: impl Into<String>,
        name: impl Into<String>,
    ) -> Self {
        let definition_package = package.into();
        let module_path = module_path.into();
        let declaration_name = name.into();
        Self {
            definition_package,
            declaration_id: format!("{module_path}::{declaration_name}"),
            module_path,
            declaration_name,
            schema_version: 1,
        }
    }

    #[cfg(test)]
    pub(crate) fn imported(
        package: impl Into<String>,
        module_path: impl Into<String>,
        name: impl Into<String>,
    ) -> Self {
        let definition_package = package.into();
        let module_path = module_path.into();
        let declaration_name = name.into();
        Self {
            declaration_id: format!("{definition_package}::{module_path}::{declaration_name}"),
            definition_package,
            module_path,
            declaration_name,
            schema_version: 1,
        }
    }

    pub(crate) fn canonical_id(&self) -> String {
        format!(
            "{}::{}::{}#{}@{}",
            self.definition_package,
            self.module_path,
            self.declaration_name,
            self.declaration_id,
            self.schema_version
        )
    }
}

/// A trait reference retaining all type arguments.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct StructuredTraitRef {
    pub identity: TraitIdentity,
    pub arguments: Vec<String>,
}

/// An obligation head with separate `for` target and trait arguments.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct TraitObligationKey {
    pub trait_ref: StructuredTraitRef,
    pub target: String,
}

/// An obligation with source provenance that supports type substitution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct TraitObligation {
    pub trait_identity: TraitIdentity,
    pub target_ty: Type,
    pub arguments: Vec<Type>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub associated_types: BTreeMap<String, Type>,
    pub span: Span,
}

impl TraitObligation {
    pub(crate) fn map_types(&self, map: impl Fn(&Type) -> Type) -> Self {
        Self {
            trait_identity: self.trait_identity.clone(),
            target_ty: map(&self.target_ty),
            arguments: self.arguments.iter().map(&map).collect(),
            associated_types: self
                .associated_types
                .iter()
                .map(|(item, ty)| (item.clone(), map(ty)))
                .collect(),
            span: self.span,
        }
    }
}

/// Semantic identity of an implementation definition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ImplIdentity {
    pub head: TraitObligationKey,
    pub definition_module: String,
    pub definition_span: Span,
    pub requirements: Vec<TraitObligation>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn namespace_and_all_arguments_are_part_of_trait_identity() {
        let make_key = |package: &str, module: &str, arguments: &[&str]| TraitObligationKey {
            trait_ref: StructuredTraitRef {
                identity: TraitIdentity::imported(package, module, "Convert"),
                arguments: arguments.iter().map(|value| (*value).to_string()).collect(),
            },
            target: "i64".to_string(),
        };
        assert_ne!(
            make_key("pkg", "alpha", &["i64", "Bool"]),
            make_key("pkg", "beta", &["i64", "Bool"])
        );
        assert_ne!(
            make_key("pkg", "alpha", &["i64", "Bool"]),
            make_key("pkg", "alpha", &["i64", "i64"])
        );
        assert_ne!(
            make_key("pkg-a", "alpha", &["i64", "Bool"]),
            make_key("pkg-b", "alpha", &["i64", "Bool"])
        );
    }
}
