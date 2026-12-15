//! Authority for the physical target and data layout in RCPS-7C.

use serde::{Deserialize, Serialize};
use std::fmt;

use reml_analysis_model::canonical_json::canonical_json_sha256;

pub mod c_struct;

pub const PHYSICAL_TARGET_LAYOUT_SCHEMA: &str = "reml.physical-target-layout/1";
pub const LAYOUT_PROJECTION_SCHEMA: &str = "reml.layout-projection/1";
pub const ABI_LAYOUT_CORRESPONDENCE_SCHEMA: &str = "reml.abi-layout-correspondence/1";

/// MIRが保持する `type(MemoryLayout<T>).item` の問い合わせ。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MemoryLayoutQuery<'a> {
    pub type_token: &'a str,
    item: MemoryLayoutItem<'a>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum MemoryLayoutItem<'a> {
    Size,
    Alignment,
    Stride,
    FieldOffset(&'a str),
}

impl<'a> MemoryLayoutQuery<'a> {
    pub fn parse(identifier: &'a str) -> Option<Self> {
        let rest = identifier.strip_prefix("type(MemoryLayout<")?;
        let (type_token, item) = rest.rsplit_once(">)::")?;
        let type_token = type_token.trim();
        if type_token.is_empty() {
            return None;
        }
        let item = match item {
            "size" => MemoryLayoutItem::Size,
            "alignment" => MemoryLayoutItem::Alignment,
            "stride" => MemoryLayoutItem::Stride,
            _ => MemoryLayoutItem::FieldOffset(
                item.strip_prefix("offset_of(")?.strip_suffix(')')?.trim(),
            ),
        };
        Some(Self { type_token, item })
    }

    pub fn value(self, size: u64, alignment: u64) -> Option<u64> {
        match self.item {
            MemoryLayoutItem::Size => Some(size),
            MemoryLayoutItem::Alignment => Some(alignment),
            MemoryLayoutItem::Stride => size.checked_next_multiple_of(alignment.max(1)),
            MemoryLayoutItem::FieldOffset(_) => None,
        }
    }

    pub fn field(self) -> Option<&'a str> {
        match self.item {
            MemoryLayoutItem::FieldOffset(field) => Some(field),
            _ => None,
        }
    }

    pub fn result_type(self) -> &'static str {
        if self.field().is_some() {
            "MemoryOffset"
        } else {
            "MemorySize"
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PhysicalTargetLayoutArtifact {
    pub schema: String,
    pub semantic_target_sha256: String,
    pub target_triple: String,
    pub cpu: String,
    pub features: Vec<String>,
    pub backend_abi: String,
    pub data_layout: String,
    pub endian: String,
    pub pointer_width_bits: u16,
    pub pointer_abi_alignment_bits: u16,
    pub layout_sha256: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TypeLayoutProjection {
    pub type_identity: String,
    pub size: u64,
    pub alignment: u64,
    pub stride: u64,
    pub carrier: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NominalLayoutRoleProjection {
    pub type_identity: String,
    pub signed: bool,
    pub width_bits: u16,
    pub carrier: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LayoutProjectionArtifact {
    pub schema: String,
    pub physical_layout_sha256: String,
    pub layouts: Vec<TypeLayoutProjection>,
    pub nominal_roles: Vec<NominalLayoutRoleProjection>,
    pub projection_sha256: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AbiValueLayout {
    pub name: String,
    pub type_identity: String,
    pub size: u64,
    pub alignment: u64,
    pub carrier: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AbiSignatureLayout {
    pub extern_name: String,
    pub symbol: String,
    pub abi: String,
    pub calling_convention: String,
    pub target_constraint: Option<String>,
    pub parameters: Vec<AbiValueLayout>,
    pub result: Option<AbiValueLayout>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AbiLayoutCorrespondenceArtifact {
    pub schema: String,
    pub physical_layout_sha256: String,
    pub layout_projection_sha256: String,
    pub signatures: Vec<AbiSignatureLayout>,
    pub correspondence_sha256: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PhysicalTargetLayoutError {
    InvalidField(String),
    DigestMismatch,
    Canonicalization(String),
}

impl fmt::Display for PhysicalTargetLayoutError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidField(message) => write!(formatter, "invalid target layout: {message}"),
            Self::DigestMismatch => write!(formatter, "target layout digest mismatch"),
            Self::Canonicalization(message) => {
                write!(
                    formatter,
                    "target layout canonicalization failed: {message}"
                )
            }
        }
    }
}

impl std::error::Error for PhysicalTargetLayoutError {}

impl PhysicalTargetLayoutArtifact {
    #[allow(clippy::too_many_arguments)]
    pub fn seal(
        semantic_target_sha256: String,
        target_triple: String,
        cpu: String,
        mut features: Vec<String>,
        backend_abi: String,
        data_layout: String,
        pointer_width_bits: u16,
        pointer_abi_alignment_bits: u16,
    ) -> Result<Self, PhysicalTargetLayoutError> {
        features.sort();
        features.dedup();
        let endian = data_layout
            .split('-')
            .next()
            .and_then(|prefix| match prefix {
                "e" => Some("little"),
                "E" => Some("big"),
                _ => None,
            })
            .ok_or_else(|| {
                PhysicalTargetLayoutError::InvalidField(
                    "DataLayout endian prefix is missing".into(),
                )
            })?
            .into();
        let mut artifact = Self {
            schema: PHYSICAL_TARGET_LAYOUT_SCHEMA.into(),
            semantic_target_sha256,
            target_triple,
            cpu,
            features,
            backend_abi,
            data_layout,
            endian,
            pointer_width_bits,
            pointer_abi_alignment_bits,
            layout_sha256: String::new(),
        };
        artifact.reseal()?;
        artifact.validate()?;
        Ok(artifact)
    }

    pub fn reseal(&mut self) -> Result<(), PhysicalTargetLayoutError> {
        self.layout_sha256 = self.compute_layout_sha256()?;
        Ok(())
    }

    pub fn compute_layout_sha256(&self) -> Result<String, PhysicalTargetLayoutError> {
        canonical_json_sha256(&(
            &self.schema,
            &self.semantic_target_sha256,
            &self.target_triple,
            &self.cpu,
            &self.features,
            &self.backend_abi,
            &self.data_layout,
            &self.endian,
            self.pointer_width_bits,
            self.pointer_abi_alignment_bits,
        ))
        .map_err(|error| PhysicalTargetLayoutError::Canonicalization(error.to_string()))
    }

    pub fn validate(&self) -> Result<(), PhysicalTargetLayoutError> {
        let expected_endian = match self.data_layout.split('-').next() {
            Some("e") => "little",
            Some("E") => "big",
            _ => {
                return Err(PhysicalTargetLayoutError::InvalidField(
                    "DataLayout endian prefix is invalid".into(),
                ))
            }
        };
        if self.schema != PHYSICAL_TARGET_LAYOUT_SCHEMA
            || !valid_sha256(&self.semantic_target_sha256)
            || self.target_triple.is_empty()
            || self.cpu.is_empty()
            || self.backend_abi.is_empty()
            || self.data_layout.is_empty()
            || self.endian != expected_endian
            || !matches!(self.pointer_width_bits, 32 | 64)
            || !matches!(self.pointer_abi_alignment_bits, 32 | 64)
            || self.features.windows(2).any(|pair| pair[0] >= pair[1])
            || self.features.iter().any(|feature| feature.is_empty())
            || !valid_sha256(&self.layout_sha256)
        {
            return Err(PhysicalTargetLayoutError::InvalidField(
                "schema, identity, DataLayout, pointer layout, or feature order".into(),
            ));
        }
        if self.compute_layout_sha256()? != self.layout_sha256 {
            return Err(PhysicalTargetLayoutError::DigestMismatch);
        }
        Ok(())
    }
}

impl LayoutProjectionArtifact {
    pub fn seal(
        physical: &PhysicalTargetLayoutArtifact,
        mut layouts: Vec<TypeLayoutProjection>,
        mut nominal_roles: Vec<NominalLayoutRoleProjection>,
    ) -> Result<Self, PhysicalTargetLayoutError> {
        physical.validate()?;
        layouts.sort_by(|left, right| left.type_identity.cmp(&right.type_identity));
        nominal_roles.sort_by(|left, right| left.type_identity.cmp(&right.type_identity));
        let mut artifact = Self {
            schema: LAYOUT_PROJECTION_SCHEMA.into(),
            physical_layout_sha256: physical.layout_sha256.clone(),
            layouts,
            nominal_roles,
            projection_sha256: String::new(),
        };
        artifact.reseal()?;
        artifact.validate(physical)?;
        Ok(artifact)
    }

    pub fn reseal(&mut self) -> Result<(), PhysicalTargetLayoutError> {
        self.projection_sha256 = self.compute_projection_sha256()?;
        Ok(())
    }

    pub fn compute_projection_sha256(&self) -> Result<String, PhysicalTargetLayoutError> {
        canonical_json_sha256(&(
            &self.schema,
            &self.physical_layout_sha256,
            &self.layouts,
            &self.nominal_roles,
        ))
        .map_err(|error| PhysicalTargetLayoutError::Canonicalization(error.to_string()))
    }

    pub fn validate(
        &self,
        physical: &PhysicalTargetLayoutArtifact,
    ) -> Result<(), PhysicalTargetLayoutError> {
        physical.validate()?;
        let canonical_layouts = self
            .layouts
            .windows(2)
            .all(|pair| pair[0].type_identity < pair[1].type_identity);
        let canonical_roles = self
            .nominal_roles
            .windows(2)
            .all(|pair| pair[0].type_identity < pair[1].type_identity);
        if self.schema != LAYOUT_PROJECTION_SCHEMA
            || self.physical_layout_sha256 != physical.layout_sha256
            || self.layouts.is_empty()
            || !canonical_layouts
            || !canonical_roles
            || self.layouts.iter().any(|layout| {
                layout.type_identity.is_empty()
                    || layout.size == 0
                    || layout.alignment == 0
                    || !layout.alignment.is_power_of_two()
                    || layout.stride < layout.size
                    || !layout.stride.is_multiple_of(layout.alignment)
                    || layout.carrier.is_empty()
            })
            || self.nominal_roles.len() != 5
            || self.nominal_roles.iter().any(|role| {
                role.type_identity.is_empty()
                    || role.width_bits != physical.pointer_width_bits
                    || role.carrier != format!("i{}", physical.pointer_width_bits)
            })
            || !valid_sha256(&self.projection_sha256)
        {
            return Err(PhysicalTargetLayoutError::InvalidField(
                "layout projection identity, geometry, role set, or order".into(),
            ));
        }
        let expected_roles = [
            ("CPtrDiff", true),
            ("CSize", false),
            ("MemoryAddress", false),
            ("MemoryOffset", true),
            ("MemorySize", false),
        ];
        if self
            .nominal_roles
            .iter()
            .map(|role| (role.type_identity.as_str(), role.signed))
            .ne(expected_roles)
        {
            return Err(PhysicalTargetLayoutError::InvalidField(
                "layout nominal role semantics differ".into(),
            ));
        }
        if self.compute_projection_sha256()? != self.projection_sha256 {
            return Err(PhysicalTargetLayoutError::DigestMismatch);
        }
        Ok(())
    }
}

impl AbiLayoutCorrespondenceArtifact {
    pub fn seal(
        physical: &PhysicalTargetLayoutArtifact,
        projection: &LayoutProjectionArtifact,
        mut signatures: Vec<AbiSignatureLayout>,
    ) -> Result<Self, PhysicalTargetLayoutError> {
        projection.validate(physical)?;
        signatures.sort_by(|left, right| left.extern_name.cmp(&right.extern_name));
        let mut artifact = Self {
            schema: ABI_LAYOUT_CORRESPONDENCE_SCHEMA.into(),
            physical_layout_sha256: physical.layout_sha256.clone(),
            layout_projection_sha256: projection.projection_sha256.clone(),
            signatures,
            correspondence_sha256: String::new(),
        };
        artifact.reseal()?;
        artifact.validate(physical, projection)?;
        Ok(artifact)
    }

    pub fn reseal(&mut self) -> Result<(), PhysicalTargetLayoutError> {
        self.correspondence_sha256 = self.compute_correspondence_sha256()?;
        Ok(())
    }

    pub fn compute_correspondence_sha256(&self) -> Result<String, PhysicalTargetLayoutError> {
        canonical_json_sha256(&(
            &self.schema,
            &self.physical_layout_sha256,
            &self.layout_projection_sha256,
            &self.signatures,
        ))
        .map_err(|error| PhysicalTargetLayoutError::Canonicalization(error.to_string()))
    }

    pub fn validate(
        &self,
        physical: &PhysicalTargetLayoutArtifact,
        projection: &LayoutProjectionArtifact,
    ) -> Result<(), PhysicalTargetLayoutError> {
        projection.validate(physical)?;
        if self.schema != ABI_LAYOUT_CORRESPONDENCE_SCHEMA
            || self.physical_layout_sha256 != physical.layout_sha256
            || self.layout_projection_sha256 != projection.projection_sha256
            || self
                .signatures
                .windows(2)
                .any(|pair| pair[0].extern_name >= pair[1].extern_name)
            || !valid_sha256(&self.correspondence_sha256)
        {
            return Err(PhysicalTargetLayoutError::InvalidField(
                "ABI correspondence identity, order, or target link".into(),
            ));
        }
        for signature in &self.signatures {
            if signature.extern_name.is_empty()
                || signature.symbol.is_empty()
                || !matches!(signature.abi.as_str(), "C" | "system")
                || signature.calling_convention.is_empty()
                || signature
                    .target_constraint
                    .as_ref()
                    .is_some_and(|target| target != &physical.target_triple)
            {
                return Err(PhysicalTargetLayoutError::InvalidField(
                    "ABI signature identity or target constraint".into(),
                ));
            }
            for value in signature.parameters.iter().chain(signature.result.iter()) {
                let Some(layout) = projection
                    .layouts
                    .iter()
                    .find(|layout| layout.type_identity == value.type_identity)
                else {
                    return Err(PhysicalTargetLayoutError::InvalidField(
                        "ABI value type is absent from layout projection".into(),
                    ));
                };
                if value.name.is_empty()
                    || value.size != layout.size
                    || value.alignment != layout.alignment
                    || value.carrier != layout.carrier
                {
                    return Err(PhysicalTargetLayoutError::InvalidField(
                        "ABI value layout differs from target projection".into(),
                    ));
                }
            }
        }
        if self.compute_correspondence_sha256()? != self.correspondence_sha256 {
            return Err(PhysicalTargetLayoutError::DigestMismatch);
        }
        Ok(())
    }
}

fn valid_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_or_pointer_mutation_invalidates_layout_seal() {
        let mut artifact = PhysicalTargetLayoutArtifact::seal(
            "a".repeat(64),
            "wasm32-unknown-unknown".into(),
            "generic".into(),
            Vec::new(),
            "wasm".into(),
            "e-m:e-p:32:32-i64:64-n32:64".into(),
            32,
            32,
        )
        .unwrap();
        artifact.pointer_width_bits = 64;
        assert_eq!(
            artifact.validate(),
            Err(PhysicalTargetLayoutError::DigestMismatch)
        );

        artifact.reseal().unwrap();
        artifact.features = vec!["+z".into(), "+a".into()];
        artifact.reseal().unwrap();
        assert!(matches!(
            artifact.validate(),
            Err(PhysicalTargetLayoutError::InvalidField(_))
        ));
    }
}
