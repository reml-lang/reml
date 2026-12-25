use crate::*;

#[test]
fn pure_window_bounds_preserve_conversion_limit_and_offset_refusal_priority() {
    assert_eq!(
        super::bounded_body_end(-1, 0, usize::MAX),
        Err("parse.binary.length_overflow")
    );
    assert_eq!(
        super::bounded_body_end(1, 0, usize::MAX),
        Err("parse.binary.length_limit_exceeded")
    );
    assert_eq!(
        super::bounded_body_end(1, 1, usize::MAX),
        Err("parse.binary.offset_overflow")
    );
    assert_eq!(super::bounded_body_end(0, 0, usize::MAX), Ok(usize::MAX));
}
