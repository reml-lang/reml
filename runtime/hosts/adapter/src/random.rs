use std::io;

use getrandom::getrandom;
use serde_json::{Map, Value};

use crate::capability::AdapterCapability;

const RANDOM_EFFECT_SCOPE: &[&str] = &["effect {io.random}", "effect {security}"];

/// Capability for the random API.
pub const RANDOM_CAPABILITY: AdapterCapability = AdapterCapability::new(
    "adapter.random",
    "beta",
    RANDOM_EFFECT_SCOPE,
    "adapter.random",
);

/// Fills a buffer using the operating system's random source.
pub fn fill_random(buffer: &mut [u8]) -> io::Result<()> {
    getrandom(buffer).map_err(|err| io::Error::new(io::ErrorKind::Other, err.to_string()))
}

/// Audit metadata.
pub fn audit_metadata(operation: &str, status: &str) -> Map<String, Value> {
    RANDOM_CAPABILITY.audit_metadata(operation, status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_exports_random_keys() {
        let metadata = audit_metadata("fill", "success");
        assert_eq!(metadata["capability.id"], "adapter.random");
        assert!(metadata["capability.effect_scope"].is_array());
    }

    #[test]
    fn fill_random_mutates_buffer() {
        let mut buf = [0u8; 16];
        fill_random(&mut buf).expect("random fill");
        assert!(buf.iter().any(|&b| b != 0));
    }
}
