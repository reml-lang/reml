use std::borrow::Cow;

use serde::{Deserialize, Serialize};

use crate::stdlib::{Signature, Stability, StdlibCategory, TypeExpr, TypeParameter};

use super::SurfaceKey;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceAlias {
    pub path: String,
    pub owner: String,
    pub removal_gate: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordField {
    pub name: String,
    pub ty: TypeExpr,
    pub layout_index: usize,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TraitAssociatedType {
    pub name: String,
    pub constraints: Vec<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConstructorTagPolicy {
    DeclarationOrder,
    Explicit,
    RuntimeDefined,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TypeDeclarationKind {
    Opaque {
        layout_owner: String,
    },
    Alias {
        target: TypeExpr,
    },
    Record {
        fields: Vec<RecordField>,
    },
    Sum {
        constructors: Vec<SurfaceKey>,
    },
    Builtin {
        runtime_layout: String,
    },
    Trait {
        associated_types: Vec<TraitAssociatedType>,
        methods: Vec<Signature>,
    },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeDeclaration {
    pub type_parameters: Vec<TypeParameter>,
    pub declaration: TypeDeclarationKind,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConstructorDeclaration {
    pub owner_type: SurfaceKey,
    pub parameters: Vec<TypeExpr>,
    pub tag_policy: ConstructorTagPolicy,
    pub explicit_tag: Option<u32>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SurfaceDeclaration {
    ValueIdentity,
    Type(TypeDeclaration),
    Constructor(ConstructorDeclaration),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceCatalogEntry {
    pub key: SurfaceKey,
    pub canonical_path: String,
    pub category: StdlibCategory,
    pub stability: Stability,
    pub namespace: String,
    pub catalog_family: String,
    pub subfamily: Option<String>,
    pub aliases: Vec<SurfaceAlias>,
    pub declaration: SurfaceDeclaration,
    pub specification_owner: String,
}

impl SurfaceCatalogEntry {
    /// 公開ソースで使う名前を返す。`canonical_path` は契約上の識別に使う。
    pub fn source_path(&self) -> Cow<'_, str> {
        source_spelling(&self.canonical_path)
    }
}

/// 契約上のパスを公開ソースの表記に変換する。
pub fn source_spelling(identity_path: &str) -> Cow<'_, str> {
    if identity_path.contains("::") {
        Cow::Owned(identity_path.replace("::", "."))
    } else {
        Cow::Borrowed(identity_path)
    }
}
