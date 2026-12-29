//! Serializes a map whose keys are not strings as a list of entries in a stable order.
use serde::{de::DeserializeOwned, Deserialize, Deserializer, Serialize, Serializer};
use std::{collections::HashMap, hash::Hash};

pub(crate) fn serialize<K: Serialize, V: Serialize, S: Serializer>(
    map: &HashMap<K, V>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let mut entries = map
        .iter()
        .map(|entry| Ok((serde_json::to_string(entry.0)?, entry)))
        .collect::<Result<Vec<_>, serde_json::Error>>()
        .map_err(serde::ser::Error::custom)?;
    entries.sort_unstable_by(|left, right| left.0.cmp(&right.0));
    serializer.collect_seq(entries.into_iter().map(|(_, entry)| entry))
}

pub(crate) fn deserialize<'de, K, V, D>(deserializer: D) -> Result<HashMap<K, V>, D::Error>
where
    K: DeserializeOwned + Eq + Hash,
    V: DeserializeOwned,
    D: Deserializer<'de>,
{
    Ok(Vec::<(K, V)>::deserialize(deserializer)?
        .into_iter()
        .collect())
}
