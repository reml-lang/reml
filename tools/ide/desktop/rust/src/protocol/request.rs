use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct RequestEnvelope {
    pub id: String,
    pub method: String,
    #[allow(dead_code)]
    pub params: Option<serde_json::Value>,
}
