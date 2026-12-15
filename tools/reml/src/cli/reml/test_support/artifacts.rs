//! Optional file hash reads once and retains original read-failure None.
use sha2::{Digest, Sha256};
use std::fs;

pub(in super::super) fn sha256_file_optional(path: &std::path::Path) -> Option<String> {
    fs::read(path)
        .ok()
        .map(|bytes| format!("{:x}", Sha256::digest(bytes)))
}
