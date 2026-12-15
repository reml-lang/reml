//! Extracts input spans and derives IDs from names. The canonical parent types retain ownership and provide read-only inputs.
use super::{Hash, Hasher, ParserId, TextString};

pub(super) fn slice(source: &str, start_offset: usize, end_offset: usize) -> Option<TextString> {
    if start_offset > end_offset {
        return None;
    }
    source.get(start_offset..end_offset).map(TextString::from)
}

pub(super) fn named_id(name: &str) -> ParserId {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    name.hash(&mut hasher);
    let raw = hasher.finish() as u32;
    // Add one to avoid zero.
    ParserId::from_raw(raw.wrapping_add(1))
}

#[cfg(test)]
mod tests;
