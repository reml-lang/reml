use crate::MAX_TEXT_BYTES;

pub const PHASE: &str = "std.text.join";
pub const INVALID_ITER: &str = "join expects Iter<Text>";
pub const INVALID_PART: &str = "join iterator contains a non-text value";
pub const LIMIT_MESSAGE: &str = "joined text exceeds the portable byte limit";

pub enum JoinLimit {
    Overflow,
    ByteLimit,
}

impl JoinLimit {
    pub fn offset(self) -> Option<usize> {
        match self {
            Self::Overflow => None,
            Self::ByteLimit => Some(MAX_TEXT_BYTES),
        }
    }
}

pub fn append_part(rendered: &mut String, separator: &str, part: &str) -> Result<(), JoinLimit> {
    let next_len = rendered
        .len()
        .checked_add(separator.len())
        .and_then(|length| length.checked_add(part.len()))
        .ok_or(JoinLimit::Overflow)?;
    if next_len > MAX_TEXT_BYTES {
        return Err(JoinLimit::ByteLimit);
    }
    rendered.push_str(separator);
    rendered.push_str(part);
    Ok(())
}
