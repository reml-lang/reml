//! Schema definitions and validation for `std.encode.schema.*`.
//!
//! The public facade belongs to the parent [`data`](crate::data) module.
//! This module provides schema builders, field definitions, and diff computation.

use serde::{Deserialize, Serialize};
#[cfg(test)]
use serde_json::json;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// Schema model for `std.encode.schema.*`.
///
/// Stores field definitions and metadata. Used to expose schemas to consumers
/// and as input to validation.
///
/// # Examples
///
/// ```
/// use reml_runtime::data::{Field, Schema, SchemaDataType, SchemaVersion};
///
/// let schema = Schema::builder("User")
///     .description("User profile")
///     .version(SchemaVersion::new(1, 0, 0))
///     .field(Field::builder("id", SchemaDataType::String).finish())
///     .finish();
/// assert_eq!(schema.len(), 1);
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Schema {
    /// Schema name.
    pub name: String,
    /// Short description of the schema.
    pub description: Option<String>,
    /// Schema version.
    pub version: Option<SchemaVersion>,
    /// Definitions keyed by field name.
    #[serde(default)]
    pub fields: BTreeMap<String, Field>,
    /// Free-form metadata for the entire schema.
    #[serde(default)]
    pub metadata: Map<String, Value>,
}

impl Schema {
    /// Creates a schema builder.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::{Field, Schema, SchemaDataType};
    ///
    /// let schema = Schema::builder("User")
    ///     .field(Field::builder("id", SchemaDataType::String).finish())
    ///     .finish();
    /// assert!(!schema.is_empty());
    /// ```
    pub fn builder(name: impl Into<String>) -> SchemaBuilder {
        SchemaBuilder::new(name)
    }

    /// Looks up a registered field.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::{Field, Schema, SchemaDataType};
    ///
    /// let schema = Schema::builder("User")
    ///     .field(Field::builder("id", SchemaDataType::String).finish())
    ///     .finish();
    /// assert!(schema.field("id").is_some());
    /// ```
    pub fn field(&self, name: &str) -> Option<&Field> {
        self.fields.get(name)
    }

    /// Computes the difference between schemas.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::{Field, Schema, SchemaDataType};
    ///
    /// let old = Schema::builder("Config")
    ///     .field(Field::builder("host", SchemaDataType::String).finish())
    ///     .finish();
    /// let new = Schema::builder("Config")
    ///     .field(Field::builder("host", SchemaDataType::String).finish())
    ///     .field(Field::builder("port", SchemaDataType::Integer).finish())
    ///     .finish();
    /// let diff = Schema::diff(&old, &new);
    /// assert_eq!(diff.added.len(), 1);
    /// ```
    pub fn diff(old: &Schema, new: &Schema) -> SchemaDiff {
        SchemaDiff::between(old, new)
    }

    /// Returns the number of fields.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::{Field, Schema, SchemaDataType};
    ///
    /// let schema = Schema::builder("User")
    ///     .field(Field::builder("id", SchemaDataType::String).finish())
    ///     .finish();
    /// assert_eq!(schema.len(), 1);
    /// ```
    pub fn len(&self) -> usize {
        self.fields.len()
    }

    /// Returns whether the schema has no fields.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::Schema;
    ///
    /// let schema = Schema::builder("Empty").finish();
    /// assert!(schema.is_empty());
    /// ```
    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }
}

impl Default for Schema {
    fn default() -> Self {
        Self {
            name: String::new(),
            description: None,
            version: None,
            fields: BTreeMap::new(),
            metadata: Map::new(),
        }
    }
}

/// Schema version.
///
/// # Examples
///
/// ```
/// use reml_runtime::data::SchemaVersion;
///
/// let version = SchemaVersion::new(1, 2, 3);
/// assert_eq!(version.as_string(), "1.2.3");
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct SchemaVersion {
    /// Major version.
    pub major: u32,
    /// Minor version.
    pub minor: u32,
    /// Patch version.
    pub patch: u32,
}

/// Opaque snapshot of the compatibility check between two schema versions.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompatibilityResult {
    /// Whether the new version can replace the old version.
    pub compatible: bool,
    /// Semantic version bump required by the change (`none`, `patch`, `minor`, or `major`).
    pub required_bump: String,
    /// Stable codes explaining the result.
    pub reasons: Vec<String>,
}

/// Checks semantic version compatibility.
pub fn check_compatibility(old: &SchemaVersion, new: &SchemaVersion) -> CompatibilityResult {
    if (new.major, new.minor, new.patch) < (old.major, old.minor, old.patch) {
        return CompatibilityResult {
            compatible: false,
            required_bump: "major".into(),
            reasons: vec!["data.schema.version.regression".into()],
        };
    }
    if new.major > old.major {
        return CompatibilityResult {
            compatible: false,
            required_bump: "major".into(),
            reasons: vec!["data.schema.version.major_change".into()],
        };
    }
    if new.minor > old.minor {
        return CompatibilityResult {
            compatible: true,
            required_bump: "minor".into(),
            reasons: vec!["data.schema.version.minor_change".into()],
        };
    }
    CompatibilityResult {
        compatible: true,
        required_bump: if new.patch > old.patch {
            "patch"
        } else {
            "none"
        }
        .into(),
        reasons: vec![if new.patch > old.patch {
            "data.schema.version.patch_change"
        } else {
            "data.schema.version.equal"
        }
        .into()],
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemaVersionComponent {
    Major,
    Minor,
    Patch,
}

impl SchemaVersionComponent {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Major => "major",
            Self::Minor => "minor",
            Self::Patch => "patch",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaVersionError {
    pub version: SchemaVersion,
    pub component: SchemaVersionComponent,
}

/// Determines the next semantic version, or reports the component that cannot be incremented.
pub fn auto_version_schema(
    old: &Schema,
    new: &Schema,
) -> Result<SchemaVersion, SchemaVersionError> {
    use SchemaVersionComponent::{Major, Minor, Patch};

    let base = old
        .version
        .clone()
        .unwrap_or_else(|| SchemaVersion::new(0, 1, 0));
    let diff = SchemaDiff::between(old, new);
    if diff.is_empty()
        && old.name == new.name
        && old.description == new.description
        && old.metadata == new.metadata
    {
        return Ok(base);
    }
    let breaking = !diff.removed.is_empty()
        || diff.added.iter().any(|field| field.required)
        || diff.changed.iter().any(|change| {
            change.attributes.contains(&FieldAttribute::DataType)
                || change.attributes.contains(&FieldAttribute::Required)
        });
    let mut next = base.clone();
    let (component, value) = if breaking {
        next.minor = 0;
        next.patch = 0;
        (Major, &mut next.major)
    } else if !diff.added.is_empty() {
        next.patch = 0;
        (Minor, &mut next.minor)
    } else {
        (Patch, &mut next.patch)
    };
    *value = value.checked_add(1).ok_or(SchemaVersionError {
        version: base,
        component,
    })?;
    Ok(next)
}

impl SchemaVersion {
    /// Creates a version from its major, minor, and patch components.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::SchemaVersion;
    ///
    /// let version = SchemaVersion::new(2, 0, 1);
    /// assert_eq!(version.major, 2);
    /// ```
    pub fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    /// Formats the version as `x.y.z`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::SchemaVersion;
    ///
    /// let version = SchemaVersion::new(0, 9, 0);
    /// assert_eq!(version.as_string(), "0.9.0");
    /// ```
    pub fn as_string(&self) -> String {
        format!("{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// Builder for constructing a schema incrementally.
///
/// # Examples
///
/// ```
/// use reml_runtime::data::{Field, SchemaBuilder, SchemaDataType};
///
/// let schema = SchemaBuilder::new("Profile")
///     .field(Field::builder("name", SchemaDataType::String).finish())
///     .finish();
/// assert_eq!(schema.name, "Profile");
/// ```
#[derive(Debug, Clone)]
pub struct SchemaBuilder {
    /// Schema under construction.
    schema: Schema,
}

impl SchemaBuilder {
    /// Creates a builder for a named schema.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::SchemaBuilder;
    ///
    /// let builder = SchemaBuilder::new("Event");
    /// let _ = builder;
    /// ```
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            schema: Schema {
                name: name.into(),
                ..Schema::default()
            },
        }
    }

    /// Sets the description.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::SchemaBuilder;
    ///
    /// let builder = SchemaBuilder::new("Event").description("Event information");
    /// let _ = builder;
    /// ```
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.schema.description = Some(description.into());
        self
    }

    /// Sets the version.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::{SchemaBuilder, SchemaVersion};
    ///
    /// let builder = SchemaBuilder::new("Event").version(SchemaVersion::new(1, 0, 0));
    /// let _ = builder;
    /// ```
    pub fn version(mut self, version: SchemaVersion) -> Self {
        self.schema.version = Some(version);
        self
    }

    /// Adds metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::SchemaBuilder;
    /// use serde_json::json;
    ///
    /// let builder = SchemaBuilder::new("Event").metadata("owner", json!("team"));
    /// let _ = builder;
    /// ```
    pub fn metadata(mut self, key: impl Into<String>, value: Value) -> Self {
        self.schema.metadata.insert(key.into(), value);
        self
    }

    /// Adds a field.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::{Field, SchemaBuilder, SchemaDataType};
    ///
    /// let builder = SchemaBuilder::new("Event")
    ///     .field(Field::builder("id", SchemaDataType::String).finish());
    /// let _ = builder;
    /// ```
    pub fn field(mut self, field: Field) -> Self {
        self.schema.fields.insert(field.name.clone(), field);
        self
    }

    /// Adds a field from a field builder.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::{FieldBuilder, SchemaBuilder, SchemaDataType};
    ///
    /// let builder = SchemaBuilder::new("Event")
    ///     .field_with(FieldBuilder::new("id".into(), SchemaDataType::String));
    /// let _ = builder;
    /// ```
    pub fn field_with(self, builder: FieldBuilder) -> Self {
        self.field(builder.finish())
    }

    /// Finishes and returns the schema.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::{Field, SchemaBuilder, SchemaDataType};
    ///
    /// let schema = SchemaBuilder::new("Event")
    ///     .field(Field::builder("id", SchemaDataType::String).finish())
    ///     .finish();
    /// assert_eq!(schema.name, "Event");
    /// ```
    pub fn finish(self) -> Schema {
        self.schema
    }
}

/// Schema field.
///
/// # Examples
///
/// ```
/// use reml_runtime::data::{Field, SchemaDataType};
///
/// let field = Field::builder("id", SchemaDataType::String)
///     .description("Primary key")
///     .finish();
/// assert_eq!(field.name, "id");
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Field {
    /// Field name.
    pub name: String,
    /// Field data type.
    pub data_type: SchemaDataType,
    /// Whether the field is required.
    #[serde(default = "Field::default_required")]
    pub required: bool,
    /// Description.
    #[serde(default)]
    pub description: Option<String>,
    /// Default value.
    #[serde(default)]
    pub default_value: Option<Value>,
    /// Example values.
    #[serde(default)]
    pub examples: Vec<Value>,
    /// Validation rules.
    #[serde(default)]
    pub rules: Vec<ValidationRule>,
    /// Field-specific metadata.
    #[serde(default)]
    pub metadata: Map<String, Value>,
}

impl Field {
    /// Returns the default value `true` for `required`.
    fn default_required() -> bool {
        true
    }

    /// Creates a field builder.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::{Field, SchemaDataType};
    ///
    /// let builder = Field::builder("score", SchemaDataType::Number);
    /// let _ = builder;
    /// ```
    pub fn builder(name: impl Into<String>, data_type: SchemaDataType) -> FieldBuilder {
        FieldBuilder::new(name.into(), data_type)
    }
}

/// Builder for constructing a field incrementally.
///
/// # Examples
///
/// ```
/// use reml_runtime::data::{FieldBuilder, SchemaDataType};
///
/// let field = FieldBuilder::new("score".into(), SchemaDataType::Number)
///     .required(false)
///     .finish();
/// assert!(!field.required);
/// ```
#[derive(Debug, Clone)]
pub struct FieldBuilder {
    /// Field under construction.
    field: Field,
}

impl FieldBuilder {
    /// Creates a builder with the field name and data type.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::{FieldBuilder, SchemaDataType};
    ///
    /// let builder = FieldBuilder::new("score".into(), SchemaDataType::Number);
    /// let _ = builder;
    /// ```
    pub fn new(name: String, data_type: SchemaDataType) -> Self {
        Self {
            field: Field {
                name,
                data_type,
                required: true,
                description: None,
                default_value: None,
                examples: Vec::new(),
                rules: Vec::new(),
                metadata: Map::new(),
            },
        }
    }

    /// Sets whether the field is required.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::{FieldBuilder, SchemaDataType};
    ///
    /// let field = FieldBuilder::new("score".into(), SchemaDataType::Number)
    ///     .required(false)
    ///     .finish();
    /// assert!(!field.required);
    /// ```
    pub fn required(mut self, required: bool) -> Self {
        self.field.required = required;
        self
    }

    /// Sets the description.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::{FieldBuilder, SchemaDataType};
    ///
    /// let field = FieldBuilder::new("score".into(), SchemaDataType::Number)
    ///     .description("Score")
    ///     .finish();
    /// assert_eq!(field.description.as_deref(), Some("Score"));
    /// ```
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.field.description = Some(description.into());
        self
    }

    /// Sets the default value.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::{FieldBuilder, SchemaDataType};
    /// use serde_json::json;
    ///
    /// let field = FieldBuilder::new("score".into(), SchemaDataType::Number)
    ///     .default_value(json!(0))
    ///     .finish();
    /// assert_eq!(field.default_value, Some(json!(0)));
    /// ```
    pub fn default_value(mut self, value: Value) -> Self {
        self.field.default_value = Some(value);
        self
    }

    /// Adds an example value.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::{FieldBuilder, SchemaDataType};
    /// use serde_json::json;
    ///
    /// let field = FieldBuilder::new("score".into(), SchemaDataType::Number)
    ///     .example(json!(42))
    ///     .finish();
    /// assert_eq!(field.examples.len(), 1);
    /// ```
    pub fn example(mut self, value: Value) -> Self {
        self.field.examples.push(value);
        self
    }

    /// Adds metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::{FieldBuilder, SchemaDataType};
    /// use serde_json::json;
    ///
    /// let field = FieldBuilder::new("score".into(), SchemaDataType::Number)
    ///     .metadata("unit", json!("pt"))
    ///     .finish();
    /// assert!(field.metadata.contains_key("unit"));
    /// ```
    pub fn metadata(mut self, key: impl Into<String>, value: Value) -> Self {
        self.field.metadata.insert(key.into(), value);
        self
    }

    /// Adds a validation rule.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::{
    ///     FieldBuilder, SchemaDataType, ValidationRule, ValidationRuleKind,
    /// };
    /// use serde_json::json;
    ///
    /// let rule = ValidationRule::builder("rule.score.range", ValidationRuleKind::Range {
    ///     min: Some(json!(0)),
    ///     max: Some(json!(100)),
    /// })
    /// .finish();
    /// let field = FieldBuilder::new("score".into(), SchemaDataType::Number)
    ///     .rule(rule)
    ///     .finish();
    /// assert_eq!(field.rules.len(), 1);
    /// ```
    pub fn rule(mut self, rule: ValidationRule) -> Self {
        self.field.rules.push(rule);
        self
    }

    /// Finishes and returns the field.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::{FieldBuilder, SchemaDataType};
    ///
    /// let field = FieldBuilder::new("score".into(), SchemaDataType::Number).finish();
    /// assert_eq!(field.name, "score");
    /// ```
    pub fn finish(self) -> Field {
        self.field
    }
}

/// Data type of a field.
///
/// # Examples
///
/// ```
/// use reml_runtime::data::SchemaDataType;
///
/// let data_type = SchemaDataType::list(SchemaDataType::String);
/// if let SchemaDataType::List { items } = data_type {
///     assert!(matches!(*items, SchemaDataType::String));
/// }
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SchemaDataType {
    /// Boolean.
    Boolean,
    /// Signed integer.
    Integer,
    /// Number.
    Number,
    /// String.
    String,
    /// Byte sequence.
    Bytes,
    /// Timestamp.
    Timestamp,
    /// Date.
    Date,
    /// Array.
    List {
        /// Element type of the array.
        items: Box<SchemaDataType>,
    },
    /// Associative map.
    Map {
        /// Key type.
        key: Box<SchemaDataType>,
        /// Value type.
        value: Box<SchemaDataType>,
    },
    /// Enumeration.
    Enum {
        /// Permitted enumeration values.
        values: Vec<Value>,
    },
    /// Nested object.
    Object {
        /// Field definitions in the object.
        fields: BTreeMap<String, Field>,
    },
    /// Reference to another schema.
    Reference {
        /// Name of the referenced schema.
        schema: String,
    },
    /// Unrestricted data type.
    Any,
}

impl SchemaDataType {
    /// Creates a schema reference type.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::SchemaDataType;
    ///
    /// let data_type = SchemaDataType::reference("User");
    /// if let SchemaDataType::Reference { schema } = data_type {
    ///     assert_eq!(schema, "User");
    /// }
    /// ```
    pub fn reference(name: impl Into<String>) -> Self {
        Self::Reference {
            schema: name.into(),
        }
    }

    /// Creates a list type.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::SchemaDataType;
    ///
    /// let data_type = SchemaDataType::list(SchemaDataType::String);
    /// if let SchemaDataType::List { items } = data_type {
    ///     assert!(matches!(*items, SchemaDataType::String));
    /// }
    /// ```
    pub fn list(items: SchemaDataType) -> Self {
        Self::List {
            items: Box::new(items),
        }
    }

    /// Creates a map type.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::SchemaDataType;
    ///
    /// let data_type = SchemaDataType::map(SchemaDataType::String, SchemaDataType::Number);
    /// if let SchemaDataType::Map { key, value } = data_type {
    ///     assert!(matches!(*key, SchemaDataType::String));
    ///     assert!(matches!(*value, SchemaDataType::Number));
    /// }
    /// ```
    pub fn map(key: SchemaDataType, value: SchemaDataType) -> Self {
        Self::Map {
            key: Box::new(key),
            value: Box::new(value),
        }
    }
}

/// Validation rule.
///
/// # Examples
///
/// ```
/// use reml_runtime::data::{ValidationRule, ValidationRuleKind};
/// use serde_json::json;
///
/// let rule = ValidationRule::builder(
///     "rule.score.range",
///     ValidationRuleKind::Range { min: Some(json!(0)), max: Some(json!(100)) },
/// )
/// .finish();
/// assert_eq!(rule.id, "rule.score.range");
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ValidationRule {
    /// Rule identifier.
    pub id: String,
    /// Rule kind.
    pub kind: ValidationRuleKind,
    /// Severity.
    #[serde(default)]
    pub severity: ValidationRuleSeverity,
    /// Error or warning message.
    #[serde(default)]
    pub message: Option<String>,
    /// Additional parameters passed to the rule.
    #[serde(default)]
    pub params: Map<String, Value>,
}

impl ValidationRule {
    /// Creates a validation rule builder.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::{ValidationRule, ValidationRuleKind};
    ///
    /// let builder = ValidationRule::builder(
    ///     "rule.name.length",
    ///     ValidationRuleKind::Length { min: Some(1), max: Some(32) },
    /// );
    /// let _ = builder;
    /// ```
    pub fn builder(id: impl Into<String>, kind: ValidationRuleKind) -> ValidationRuleBuilder {
        ValidationRuleBuilder::new(id.into(), kind)
    }
}

/// Builder for constructing a validation rule incrementally.
///
/// # Examples
///
/// ```
/// use reml_runtime::data::{ValidationRuleBuilder, ValidationRuleKind};
///
/// let rule = ValidationRuleBuilder::new(
///     "rule.name.length".into(),
///     ValidationRuleKind::Length { min: Some(1), max: Some(32) },
/// )
/// .finish();
/// assert_eq!(rule.id, "rule.name.length");
/// ```
#[derive(Debug, Clone)]
pub struct ValidationRuleBuilder {
    /// Rule under construction.
    rule: ValidationRule,
}

impl ValidationRuleBuilder {
    /// Creates a builder with the rule ID and kind.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::{ValidationRuleBuilder, ValidationRuleKind};
    ///
    /// let builder = ValidationRuleBuilder::new(
    ///     "rule.name.length".into(),
    ///     ValidationRuleKind::Length { min: Some(1), max: Some(32) },
    /// );
    /// let _ = builder;
    /// ```
    pub fn new(id: String, kind: ValidationRuleKind) -> Self {
        Self {
            rule: ValidationRule {
                id,
                kind,
                severity: ValidationRuleSeverity::Error,
                message: None,
                params: Map::new(),
            },
        }
    }

    /// Sets the severity.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::{
    ///     ValidationRuleBuilder, ValidationRuleKind, ValidationRuleSeverity,
    /// };
    ///
    /// let rule = ValidationRuleBuilder::new(
    ///     "rule.name.length".into(),
    ///     ValidationRuleKind::Length { min: Some(1), max: Some(32) },
    /// )
    /// .severity(ValidationRuleSeverity::Warning)
    /// .finish();
    /// assert_eq!(rule.severity, ValidationRuleSeverity::Warning);
    /// ```
    pub fn severity(mut self, severity: ValidationRuleSeverity) -> Self {
        self.rule.severity = severity;
        self
    }

    /// Sets the message.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::{ValidationRuleBuilder, ValidationRuleKind};
    ///
    /// let rule = ValidationRuleBuilder::new(
    ///     "rule.name.length".into(),
    ///     ValidationRuleKind::Length { min: Some(1), max: Some(32) },
    /// )
    /// .message("Enter between 1 and 32 characters")
    /// .finish();
    /// assert!(rule.message.is_some());
    /// ```
    pub fn message(mut self, message: impl Into<String>) -> Self {
        self.rule.message = Some(message.into());
        self
    }

    /// Adds a parameter.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::{ValidationRuleBuilder, ValidationRuleKind};
    /// use serde_json::json;
    ///
    /// let rule = ValidationRuleBuilder::new(
    ///     "rule.custom".into(),
    ///     ValidationRuleKind::Custom,
    /// )
    /// .param("mode", json!("strict"))
    /// .finish();
    /// assert!(rule.params.contains_key("mode"));
    /// ```
    pub fn param(mut self, key: impl Into<String>, value: Value) -> Self {
        self.rule.params.insert(key.into(), value);
        self
    }

    /// Finishes and returns the rule.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::{ValidationRuleBuilder, ValidationRuleKind};
    ///
    /// let rule = ValidationRuleBuilder::new(
    ///     "rule.custom".into(),
    ///     ValidationRuleKind::Custom,
    /// )
    /// .finish();
    /// assert_eq!(rule.id, "rule.custom");
    /// ```
    pub fn finish(self) -> ValidationRule {
        self.rule
    }
}

/// Kind of validation rule.
///
/// # Examples
///
/// ```
/// use reml_runtime::data::ValidationRuleKind;
///
/// let kind = ValidationRuleKind::Regex { pattern: "^foo".into() };
/// let _ = kind;
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "rule", rename_all = "snake_case")]
pub enum ValidationRuleKind {
    /// Range of permitted numbers or strings.
    Range {
        /// Minimum value.
        #[serde(default)]
        min: Option<Value>,
        /// Maximum value.
        #[serde(default)]
        max: Option<Value>,
    },
    /// Regular expression match.
    Regex {
        /// Regular expression pattern.
        pattern: String,
    },
    /// Length limit for strings or arrays.
    Length {
        /// Minimum length.
        #[serde(default)]
        min: Option<u64>,
        /// Maximum length.
        #[serde(default)]
        max: Option<u64>,
    },
    /// Restricts enumeration values.
    Enum {
        /// Allowed values.
        values: Vec<Value>,
    },
    /// Externally defined rule, such as a plugin rule.
    Custom,
}

/// Severity of a rule finding.
///
/// # Examples
///
/// ```
/// use reml_runtime::data::ValidationRuleSeverity;
///
/// let severity = ValidationRuleSeverity::Warning;
/// let _ = severity;
/// ```
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ValidationRuleSeverity {
    /// Informational.
    Info,
    /// Warning.
    Warning,
    #[default]
    /// Error.
    Error,
    /// Fatal error.
    Critical,
}

/// Difference between schemas.
///
/// # Examples
///
/// ```
/// use reml_runtime::data::{Field, Schema, SchemaDataType};
///
/// let old = Schema::builder("Config")
///     .field(Field::builder("host", SchemaDataType::String).finish())
///     .finish();
/// let new = Schema::builder("Config")
///     .field(Field::builder("host", SchemaDataType::String).finish())
///     .field(Field::builder("port", SchemaDataType::Integer).finish())
///     .finish();
/// let diff = Schema::diff(&old, &new);
/// assert_eq!(diff.added.len(), 1);
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SchemaDiff {
    /// Added fields.
    pub added: Vec<Field>,
    /// Removed fields.
    pub removed: Vec<Field>,
    /// Changed fields.
    pub changed: Vec<FieldChange>,
}

impl SchemaDiff {
    /// Computes the difference between two schemas.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::{Field, Schema, SchemaDataType, SchemaDiff};
    ///
    /// let old = Schema::builder("Config")
    ///     .field(Field::builder("host", SchemaDataType::String).finish())
    ///     .finish();
    /// let new = Schema::builder("Config")
    ///     .field(Field::builder("host", SchemaDataType::String).finish())
    ///     .field(Field::builder("port", SchemaDataType::Integer).finish())
    ///     .finish();
    /// let diff = SchemaDiff::between(&old, &new);
    /// assert_eq!(diff.added.len(), 1);
    /// ```
    pub fn between(old: &Schema, new: &Schema) -> Self {
        let mut added = Vec::new();
        let mut removed = Vec::new();
        let mut changed = Vec::new();
        for (name, old_field) in &old.fields {
            match new.fields.get(name) {
                Some(next) => {
                    if old_field != next {
                        changed.push(FieldChange::from_fields(name, old_field, next));
                    }
                }
                None => removed.push(old_field.clone()),
            }
        }
        for (name, field) in &new.fields {
            if !old.fields.contains_key(name) {
                added.push(field.clone());
            }
        }
        added.sort_by(|a, b| a.name.cmp(&b.name));
        removed.sort_by(|a, b| a.name.cmp(&b.name));
        changed.sort_by(|a, b| a.name.cmp(&b.name));
        Self {
            added,
            removed,
            changed,
        }
    }

    /// Returns whether the diff is empty.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::data::{Schema, SchemaDiff};
    ///
    /// let schema = Schema::builder("Empty").finish();
    /// let diff = SchemaDiff::between(&schema, &schema);
    /// assert!(diff.is_empty());
    /// ```
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty()
    }
}

/// Difference between field definitions.
///
/// # Examples
///
/// ```
/// use reml_runtime::data::{Field, Schema, SchemaDataType};
///
/// let old = Schema::builder("Config")
///     .field(Field::builder("port", SchemaDataType::Integer).finish())
///     .finish();
/// let new = Schema::builder("Config")
///     .field(Field::builder("port", SchemaDataType::Integer).finish())
///     .finish();
/// let diff = Schema::diff(&old, &new);
/// assert!(diff.changed.is_empty());
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FieldChange {
    /// Name of the changed field.
    pub name: String,
    /// Previous definition.
    pub previous: Field,
    /// Current definition.
    pub current: Field,
    /// Attributes that changed.
    pub attributes: BTreeSet<FieldAttribute>,
}

impl FieldChange {
    /// Builds the diff from field definitions.
    fn from_fields(name: &str, previous: &Field, current: &Field) -> Self {
        let mut attributes = BTreeSet::new();
        if previous.data_type != current.data_type {
            attributes.insert(FieldAttribute::DataType);
        }
        if previous.required != current.required {
            attributes.insert(FieldAttribute::Required);
        }
        if previous.description != current.description {
            attributes.insert(FieldAttribute::Description);
        }
        if previous.default_value != current.default_value {
            attributes.insert(FieldAttribute::DefaultValue);
        }
        if previous.examples != current.examples {
            attributes.insert(FieldAttribute::Examples);
        }
        if previous.rules != current.rules {
            attributes.insert(FieldAttribute::Rules);
        }
        if previous.metadata != current.metadata {
            attributes.insert(FieldAttribute::Metadata);
        }
        Self {
            name: name.to_string(),
            previous: previous.clone(),
            current: current.clone(),
            attributes,
        }
    }
}

/// Field attributes considered in a diff.
///
/// # Examples
///
/// ```
/// use reml_runtime::data::FieldAttribute;
///
/// let attribute = FieldAttribute::DefaultValue;
/// let _ = attribute;
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum FieldAttribute {
    /// Data type.
    DataType,
    /// Whether the field is required.
    Required,
    /// Description.
    Description,
    /// Default value.
    DefaultValue,
    /// Example values.
    Examples,
    /// Validation rules.
    Rules,
    /// Metadata.
    Metadata,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_builder_constructs_fields() {
        let schema = Schema::builder("User")
            .description("ユーザプロファイル")
            .version(SchemaVersion::new(1, 0, 0))
            .field(
                Field::builder("id", SchemaDataType::String)
                    .description("主キー")
                    .finish(),
            )
            .field(
                Field::builder("score", SchemaDataType::Number)
                    .required(false)
                    .default_value(json!(0))
                    .example(json!(42))
                    .rule(
                        ValidationRule::builder(
                            "rule.score.range",
                            ValidationRuleKind::Range {
                                min: Some(json!(0)),
                                max: Some(json!(100)),
                            },
                        )
                        .severity(ValidationRuleSeverity::Warning)
                        .message("スコアは 0〜100 の間で指定してください")
                        .finish(),
                    )
                    .finish(),
            )
            .finish();
        assert_eq!(schema.name, "User");
        assert_eq!(schema.description, Some("ユーザプロファイル".into()));
        assert_eq!(
            schema
                .version
                .as_ref()
                .map(|version| version.as_string())
                .unwrap(),
            "1.0.0"
        );
        assert_eq!(schema.fields.len(), 2);
        assert!(schema.field("id").is_some());
    }

    #[test]
    fn schema_diff_detects_changes() {
        let legacy = Schema::builder("Config")
            .field(Field::builder("host", SchemaDataType::String).finish())
            .field(
                Field::builder("port", SchemaDataType::Integer)
                    .default_value(json!(8080))
                    .finish(),
            )
            .finish();
        let updated = Schema::builder("Config")
            .field(Field::builder("host", SchemaDataType::String).finish())
            .field(
                Field::builder("port", SchemaDataType::Integer)
                    .default_value(json!(9000))
                    .finish(),
            )
            .field(
                Field::builder("tls", SchemaDataType::Boolean)
                    .required(false)
                    .default_value(Value::Bool(false))
                    .finish(),
            )
            .finish();
        let diff = Schema::diff(&legacy, &updated);
        assert_eq!(diff.added.len(), 1);
        assert_eq!(diff.removed.len(), 0);
        assert_eq!(diff.changed.len(), 1);
        let change = diff.changed.first().expect("port diff");
        assert!(change.attributes.contains(&FieldAttribute::DefaultValue));
        assert_eq!(change.current.default_value, Some(json!(9000)));
        assert_eq!(diff.added.first().unwrap().name, "tls");
        assert!(!diff.is_empty());
    }

    #[test]
    fn schema_version_compatibility_rejects_downgrades_and_major_changes() {
        let old = SchemaVersion::new(1, 2, 3);
        assert!(!check_compatibility(&old, &SchemaVersion::new(1, 2, 2)).compatible);
        assert!(!check_compatibility(&old, &SchemaVersion::new(2, 0, 0)).compatible);
        assert!(check_compatibility(&old, &SchemaVersion::new(1, 3, 0)).compatible);
        assert!(check_compatibility(&old, &SchemaVersion::new(1, 2, 4)).compatible);
    }

    #[test]
    fn schema_diffs_map_deterministically_to_major_minor_and_patch_versions() {
        let old = Schema::builder("Config")
            .version(SchemaVersion::new(1, 2, 3))
            .field(Field::builder("host", SchemaDataType::String).finish())
            .finish();
        let additive = Schema::builder("Config")
            .field(Field::builder("host", SchemaDataType::String).finish())
            .field(
                Field::builder("port", SchemaDataType::Integer)
                    .required(false)
                    .finish(),
            )
            .finish();
        assert_eq!(
            auto_version_schema(&old, &additive),
            Ok(SchemaVersion::new(1, 3, 0))
        );

        let mut breaking = additive.clone();
        breaking.fields.get_mut("port").unwrap().required = true;
        assert_eq!(
            auto_version_schema(&old, &breaking),
            Ok(SchemaVersion::new(2, 0, 0))
        );
        assert_eq!(
            auto_version_schema(&old, &Schema::builder("Config").finish()),
            Ok(SchemaVersion::new(2, 0, 0))
        );

        let mut described = old.clone();
        described.description = Some("接続先".into());
        assert_eq!(
            auto_version_schema(&old, &described),
            Ok(SchemaVersion::new(1, 2, 4))
        );
        let mut annotated = old.clone();
        annotated.metadata.insert("owner".into(), json!("net"));
        assert_eq!(
            auto_version_schema(&old, &annotated),
            Ok(SchemaVersion::new(1, 2, 4))
        );
        assert_eq!(
            auto_version_schema(&old, &old),
            Ok(SchemaVersion::new(1, 2, 3))
        );
        let mut same = old.clone();
        same.version = Some(SchemaVersion::new(9, 9, 9));
        assert_eq!(
            auto_version_schema(&old, &same),
            Ok(SchemaVersion::new(1, 2, 3))
        );
    }

    #[test]
    fn schema_version_limits_only_reject_an_increment_of_the_full_component() {
        use SchemaVersionComponent::{Major, Minor, Patch};
        let max = u32::MAX;
        let mut old = Schema::builder("Config").finish();
        assert_eq!(
            auto_version_schema(&old, &old),
            Ok(SchemaVersion::new(0, 1, 0))
        );
        let mut described = old.clone();
        described.description = Some("接続先".into());
        assert_eq!(
            auto_version_schema(&old, &described),
            Ok(SchemaVersion::new(0, 1, 1))
        );
        let optional = Schema::builder("Config")
            .field(
                Field::builder("port", SchemaDataType::Integer)
                    .required(false)
                    .finish(),
            )
            .finish();
        let required = Schema::builder("Config")
            .field(Field::builder("port", SchemaDataType::Integer).finish())
            .finish();
        for (component, base, changed) in [
            (Major, SchemaVersion::new(max, 1, 2), &required),
            (Minor, SchemaVersion::new(1, max, 2), &optional),
            (Patch, SchemaVersion::new(1, 2, max), &described),
        ] {
            old.version = Some(base.clone());
            assert_eq!(auto_version_schema(&old, &old), Ok(base.clone()));
            assert_eq!(
                auto_version_schema(&old, changed),
                Err(SchemaVersionError {
                    version: base,
                    component
                })
            );
        }
        old.version = Some(SchemaVersion::new(max, max, max - 1));
        assert_eq!(
            auto_version_schema(&old, &described),
            Ok(SchemaVersion::new(max, max, max))
        );
    }
}
