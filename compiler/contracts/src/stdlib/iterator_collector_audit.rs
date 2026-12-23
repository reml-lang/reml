//! Public audit record data that iterators preserve across collection boundaries.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct IteratorCollectorAudit {
    pub audit_id: Option<String>,
    pub change_set: Option<Value>,
    pub capability: Option<String>,
    pub metadata: Map<String, Value>,
}

impl IteratorCollectorAudit {
    /// Records how many items the collector accepted during the current call.
    pub fn set_items_accepted(&mut self, count: u64) {
        self.metadata
            .insert("collector.items_accepted".into(), Value::from(count));
    }

    pub fn is_empty(&self) -> bool {
        self.audit_id.is_none()
            && self.change_set.is_none()
            && self.capability.is_none()
            && self.metadata.is_empty()
    }

    /// Keeps the first correlation data and merges effect flags and counts according to the shared Rust effect rules.
    pub fn merge(&mut self, incoming: Self) {
        self.audit_id = self.audit_id.take().or(incoming.audit_id);
        self.change_set = self.change_set.take().or(incoming.change_set);
        self.capability = self.capability.take().or(incoming.capability);
        for (key, value) in incoming.metadata {
            let merged = self.metadata.get(&key).and_then(|previous| {
                let effect = key.strip_prefix("collector.effect.")?;
                match effect {
                    "mem" | "write" | "debug" | "async_pending" | "audit" | "cell" | "rc"
                    | "transfer" | "io" | "io_blocking" | "io_async" | "security" | "time"
                    | "unicode" | "fs_sync" => {
                        let previous = previous.as_bool()?;
                        let incoming = value.as_bool()?;
                        Some(Value::Bool(previous || incoming))
                    }
                    "mem_bytes" | "predicate_calls" | "rc_ops" | "time_calls"
                    | "io_blocking_calls" | "io_async_calls" | "security_events"
                    | "fs_sync_calls" => Some(Value::from(
                        previous.as_u64()?.saturating_add(value.as_u64()?),
                    )),
                    _ => None,
                }
            });
            self.metadata.insert(key, merged.unwrap_or(value));
        }
    }
}
