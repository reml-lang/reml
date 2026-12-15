use crate::protocol::HealthResult;

pub fn health_check() -> HealthResult {
    HealthResult {
        name: "reml-ide-backend".to_string(),
        protocol_version: 2,
        status: "ready".to_string(),
    }
}
