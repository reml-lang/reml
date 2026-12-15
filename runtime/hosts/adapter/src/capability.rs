use serde_json::{Map, Value};

/// Capability information for an adapter subsystem.
#[derive(Copy, Clone, Debug)]
pub struct AdapterCapability {
    /// Capability identifier, such as `adapter.fs`.
    pub id: &'static str,
    /// Stability stage, such as `stable` or `beta`.
    pub stage: &'static str,
    /// Supported effect scopes.
    pub effect_scope: &'static [&'static str],
    /// Audit key prefix, such as `adapter.fs`.
    pub audit_key_prefix: &'static str,
}

impl AdapterCapability {
    /// Creates a capability in a `const` context.
    pub const fn new(
        id: &'static str,
        stage: &'static str,
        effect_scope: &'static [&'static str],
        audit_key_prefix: &'static str,
    ) -> Self {
        Self {
            id,
            stage,
            effect_scope,
            audit_key_prefix,
        }
    }

    /// Builds metadata with the `adapter.*` audit keys.
    pub fn audit_metadata(&self, operation: &str, status: &str) -> Map<String, Value> {
        let mut metadata = Map::new();
        metadata.insert("capability.id".into(), Value::String(self.id.to_string()));
        metadata.insert(
            "capability.stage".into(),
            Value::String(self.stage.to_string()),
        );
        metadata.insert(
            "capability.audit_prefix".into(),
            Value::String(self.audit_key_prefix.to_string()),
        );
        metadata.insert(
            "capability.effect_scope".into(),
            Value::Array(
                self.effect_scope
                    .iter()
                    .map(|scope| Value::String(scope.to_string()))
                    .collect(),
            ),
        );
        metadata.insert(
            format!("{}.operation", self.audit_key_prefix),
            Value::String(operation.to_string()),
        );
        metadata.insert(
            format!("{}.status", self.audit_key_prefix),
            Value::String(status.to_string()),
        );
        metadata
    }
}
