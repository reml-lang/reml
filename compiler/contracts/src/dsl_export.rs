//! DSL export descriptors shared by source, manifests, MIR, the CLI, and LSP.

use reml_analysis_model::effect_row::{canonicalize_effect_row, compare_effects};
use serde::{Deserialize, Serialize};

pub const DSL_EXPORT_DESCRIPTOR_SCHEMA_VERSION: &str = "reml.dsl-export/1";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DslExportDeclarationKind {
    Function,
    Value,
    ExecutionGraph,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct DslExportStageBounds {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minimum: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maximum: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct DslExportDescriptor {
    pub schema_version: String,
    pub name: String,
    pub declaration_kind: DslExportDeclarationKind,
    pub public: bool,
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub ty: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default)]
    pub allows_effects: Vec<String>,
    #[serde(default)]
    pub requires_capabilities: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage_bounds: Option<DslExportStageBounds>,
}

impl DslExportDescriptor {
    pub fn canonicalize(&mut self) {
        canonicalize_effect_row(&mut self.allows_effects);
        self.requires_capabilities.sort();
        self.requires_capabilities.dedup();
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != DSL_EXPORT_DESCRIPTOR_SCHEMA_VERSION {
            return Err(format!(
                "unsupported DSL export descriptor: {}",
                self.schema_version
            ));
        }
        if self.name.trim().is_empty() {
            return Err("DSL export name is empty".to_string());
        }
        if self.ty.as_ref().is_some_and(|ty| ty.trim().is_empty()) {
            return Err("DSL export type is empty".to_string());
        }
        validate_nonempty("allows_effects", &self.allows_effects)?;
        // 同じ版の既存 descriptor は、効果行を辞書順で出力していた。
        if !is_effect_order(&self.allows_effects)
            && !self.allows_effects.windows(2).all(|pair| pair[0] < pair[1])
        {
            return Err(
                "allows_effects must use the canonical or legacy order without duplicates".into(),
            );
        }
        validate_sorted_unique("requires_capabilities", &self.requires_capabilities)?;
        Ok(())
    }

    /// Validation for the current producer.
    pub fn validate_for_current_writer(&self) -> Result<(), String> {
        self.validate()?;
        if !is_effect_order(&self.allows_effects) {
            return Err("allows_effects must use the canonical effect order".into());
        }
        Ok(())
    }
}

fn validate_sorted_unique(label: &str, values: &[String]) -> Result<(), String> {
    validate_nonempty(label, values)?;
    if !values.windows(2).all(|pair| pair[0] < pair[1]) {
        return Err(format!("{label} must be sorted and unique"));
    }
    Ok(())
}

fn validate_nonempty(label: &str, values: &[String]) -> Result<(), String> {
    if values.iter().any(|value| value.trim().is_empty()) {
        return Err(format!("{label} contains an empty value"));
    }
    Ok(())
}

fn is_effect_order(values: &[String]) -> bool {
    values
        .windows(2)
        .all(|pair| compare_effects(&pair[0], &pair[1]).is_lt())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptor_is_versioned_and_canonical() {
        let mut descriptor = DslExportDescriptor {
            schema_version: DSL_EXPORT_DESCRIPTOR_SCHEMA_VERSION.to_string(),
            name: "Demo".to_string(),
            declaration_kind: DslExportDeclarationKind::Function,
            public: true,
            ty: Some("() -> Parser<Int>".to_owned()),
            category: Some("config".to_string()),
            version: Some("0.1".to_string()),
            allows_effects: vec!["io".to_string(), "audit".to_string(), "io".to_string()],
            requires_capabilities: vec!["fs".to_string(), "audit".to_string()],
            stage_bounds: None,
        };
        descriptor.canonicalize();
        descriptor.validate().expect("canonical descriptor");
        assert_eq!(descriptor.allows_effects, ["io", "audit"]);
        descriptor.allows_effects.reverse();
        descriptor.validate().expect("legacy descriptor");
        assert!(descriptor.validate_for_current_writer().is_err());
    }
}
