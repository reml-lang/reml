#![cfg(feature = "prelude")]
//! Registration helper for the `collections.table.csv_load` capability.

use std::sync::Once;

use crate::{
    capability_handle::CapabilityHandle, registry::CapabilityRegistry, CapabilityDescriptor,
    CapabilityProvider, StageId,
};

/// Fixed capability ID for loading a table from CSV.
const TABLE_CSV_CAPABILITY_ID: &str = "collections.table.csv_load";

/// Registers the `collections.table.csv_load` capability.
///
/// # Notes
///
/// - [`Once`] ensures registration runs only once per process.
/// - Ignores `register` errors such as an existing registration.
/// - Call during initialization because this modifies the global registry.
pub fn register_table_csv_capability() {
    static REGISTER: Once = Once::new();
    REGISTER.call_once(|| {
        let descriptor = CapabilityDescriptor::new(
            TABLE_CSV_CAPABILITY_ID,
            StageId::Stable,
            vec![String::from("io"), String::from("write"), String::from("mem")],
            CapabilityProvider::RuntimeComponent {
                name: TABLE_CSV_CAPABILITY_ID.into(),
            },
        );
        let handle = CapabilityHandle::io(descriptor);
        let _ = CapabilityRegistry::registry().register(handle);
    });
}
