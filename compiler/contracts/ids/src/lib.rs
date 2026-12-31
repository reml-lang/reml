//! Standard API identifiers shared by the frontend, MIR, and backend.
//!
//! Derive a stable 64-bit ID from the canonical manifest key so inter-layer protocols can use IDs
//! in place of source paths. The derivation stays stable across releases.

use serde::{Deserialize, Serialize};

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

const fn stable_id(domain: &[u8], key: &[u8]) -> u64 {
    let mut hash = FNV_OFFSET_BASIS;
    let mut index = 0;
    while index < domain.len() {
        hash ^= domain[index] as u64;
        hash = hash.wrapping_mul(FNV_PRIME);
        index += 1;
    }
    hash ^= 0xff;
    hash = hash.wrapping_mul(FNV_PRIME);
    index = 0;
    while index < key.len() {
        hash ^= key[index] as u64;
        hash = hash.wrapping_mul(FNV_PRIME);
        index += 1;
    }
    hash
}

/// Names of the library layers that ship with the toolchain, from the lowest to the highest.
///
/// Each name is an origin of `use`. A package can still declare modules with these names; they
/// are reached through `package.`.
pub const LIBRARY_LAYERS: [&str; 3] = ["base", "std", "vendor"];

/// Reports whether `name` is the name of a library layer.
pub fn is_library_layer(name: &str) -> bool {
    LIBRARY_LAYERS.contains(&name)
}

/// Splits a path such as `std.math.sin` into its library layer and the rest.
///
/// Returns `None` for the name of a layer alone and for paths outside the libraries.
pub fn split_library_path(path: &str) -> Option<(&str, &str)> {
    path.split_once('.')
        .filter(|(layer, _)| is_library_layer(layer))
}

/// Reports whether `path` names something inside a library layer.
pub fn is_library_path(path: &str) -> bool {
    split_library_path(path).is_some()
}

/// Stable identifier for a Reml standard API.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct StdApiId(pub u64);

impl StdApiId {
    /// Derives a stable ID from a canonical source path.
    pub const fn from_canonical_path(path: &str) -> Self {
        Self(stable_id(b"reml.std-api.v1", path.as_bytes()))
    }
}

/// Stable identifier for an effect operation.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct EffectOpId(pub u64);

impl EffectOpId {
    /// Derives a stable ID from an effect manifest key.
    pub const fn from_manifest_key(key: &str) -> Self {
        Self(stable_id(b"reml.effect-op.v1", key.as_bytes()))
    }
}

/// Stable identifier for a runtime call.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct RuntimeCallId(pub u64);

impl RuntimeCallId {
    /// Derives a stable ID from a runtime manifest key.
    pub const fn from_manifest_key(key: &str) -> Self {
        Self(stable_id(b"reml.runtime-call.v1", key.as_bytes()))
    }
}

/// Constructs a suspended source-level generator from its zero-argument body.
pub const GENERATOR_FROM_THUNK_KEY: &str = "internal.generator.from_thunk";
pub const GENERATOR_FROM_THUNK: RuntimeCallId =
    RuntimeCallId::from_manifest_key(GENERATOR_FROM_THUNK_KEY);

/// Builds a failed test result from display strings produced by the selected Debug implementation.
pub const ASSERTION_MISMATCH_KEY: &str = "internal.testing.assertion_mismatch";
pub const ASSERTION_MISMATCH: RuntimeCallId =
    RuntimeCallId::from_manifest_key(ASSERTION_MISMATCH_KEY);
pub const ASSERTION_MISMATCH_SYMBOL: &str = "reml_testing_assertion_mismatch_v1";

/// Suspends the source-level generator after producing a value.
pub const GENERATOR_YIELD: EffectOpId = EffectOpId::from_manifest_key("effect.generator.yield.v1");

// 宣言と MIR の検査が共用する正準名。ID 算出の入力は両者で同じにする。
pub const TABLE_INSERT: &str = "std.collections.table.insert";
pub const TABLE_REMOVE: &str = "std.collections.table.remove";
pub const TABLE_GET: &str = "std.collections.table.get";
pub const TABLE_CONTAINS_KEY: &str = "std.collections.table.contains_key";
pub const TABLE_LEN: &str = "std.collections.table.len";
pub const TABLE_UPDATE: &str = "std.collections.table.update";
pub const TABLE_ITER: &str = "std.collections.table.iter";
pub const TABLE_FREEZE: &str = "std.collections.table.freeze";
pub const TABLE_SHARE: &str = "std.collections.table.share";
pub const SLOT_BORROW: &str = "std.collections.slot.borrow";
pub const BUFFER_BORROW_AT: &str = "std.collections.buffer.borrow_at";
pub const READ_VIEW_BORROW_AT: &str = "std.collections.read_view.borrow_at";
pub const C_STR_VIEW_TYPE: &str = "std.interop.c.string.CStrView";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domains_derive_distinct_ids_from_the_same_key() {
        let key = "std.parse.char_lit";
        assert_ne!(
            StdApiId::from_canonical_path(key).0,
            EffectOpId::from_manifest_key(key).0
        );
        assert_ne!(
            StdApiId::from_canonical_path(key).0,
            RuntimeCallId::from_manifest_key(key).0
        );
    }

    #[test]
    fn std_api_id_is_deterministic() {
        assert_eq!(
            StdApiId::from_canonical_path("std.parse.char_lit"),
            StdApiId::from_canonical_path("std.parse.char_lit")
        );
        assert_ne!(
            StdApiId::from_canonical_path("std.parse.char_lit"),
            StdApiId::from_canonical_path("std.parse.string_lit")
        );
    }
}
