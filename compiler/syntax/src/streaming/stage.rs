use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// One step in the stage resolution trace.
///
/// # Examples
///
/// ```
/// use reml_syntax::streaming::StageTraceStep;
///
/// let step = StageTraceStep {
///     source: "cli_option".to_string(),
///     stage: Some("stable".to_string()),
///     capability: None,
///     note: None,
///     file: None,
///     target: None,
/// };
/// assert_eq!(step.source, "cli_option");
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StageTraceStep {
    /// The source category.
    pub source: String,
    /// The stage name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    /// The capability involved, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capability: Option<String>,
    /// Additional information.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The relevant file path, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// The target, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

impl StageTraceStep {
    /// Converts the step to a JSON object.
    pub fn to_value(&self) -> Value {
        let mut metadata = Map::new();
        metadata.insert("source".to_string(), Value::String(self.source.clone()));
        if let Some(stage) = &self.stage {
            metadata.insert("stage".to_string(), Value::String(stage.clone()));
        }
        if let Some(capability) = &self.capability {
            metadata.insert("capability".to_string(), Value::String(capability.clone()));
        }
        if let Some(note) = &self.note {
            metadata.insert("note".to_string(), Value::String(note.clone()));
        }
        if let Some(file) = &self.file {
            metadata.insert("file".to_string(), Value::String(file.clone()));
        }
        if let Some(target) = &self.target {
            metadata.insert("target".to_string(), Value::String(target.clone()));
        }
        Value::Object(metadata)
    }
}
