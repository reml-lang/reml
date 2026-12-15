//! Compares Input, Span, and ParserId behavior for UTF-8 rejection, shared ownership, and concurrent IDs with the original.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
impl ParserId {
    fn before_from_raw(value: u32) -> Self {
        Self(value)
    }
    fn before_as_u32(self) -> u32 {
        self.0
    }
}
impl Input {
    fn before_new(source: impl AsRef<str>) -> Self {
        Self::from_arc_str(Arc::<str>::from(source.as_ref()))
    }
    fn before_from_arc_str(source: Arc<str>) -> Self {
        Self {
            source,
            byte_offset: 0,
            line: 1,
            column: 1,
        }
    }
    fn before_remaining_checked(&self) -> Option<&str> {
        self.source.get(self.byte_offset..)
    }
    fn before_remaining(&self) -> &str {
        self.remaining_checked().expect(
            "Input.byte_offset が UTF-8 境界ではありません（Input::advance の誤用の可能性）",
        )
    }
    fn before_is_empty(&self) -> bool {
        self.byte_offset >= self.source.len()
    }
    fn before_position(&self) -> InputPosition {
        InputPosition {
            byte: self.byte_offset,
            line: self.line,
            column: self.column,
        }
    }
    fn before_byte_offset(&self) -> usize {
        self.byte_offset
    }
    fn before_line(&self) -> usize {
        self.line
    }
    fn before_column(&self) -> usize {
        self.column
    }
    fn before_span_to(&self, end: &Input) -> Span {
        Span::new(self.position(), end.position())
    }
}
impl Span {
    fn before_new(start: InputPosition, end: InputPosition) -> Self {
        Self { start, end }
    }
}
fn before_empty_span(input: &Input) -> Span {
    let pos = input.position();
    Span::new(pos, pos)
}
fn before_span_from_inputs(start: &Input, end: &Input) -> Span {
    Span::new(start.position(), end.position())
}
fn before_slice_input_text(start: &Input, end: &Input) -> Option<TextString> {
    if start.byte_offset > end.byte_offset {
        return None;
    }
    start
        .source
        .get(start.byte_offset..end.byte_offset)
        .map(TextString::from)
}
fn before_parser_id_from_name(name: &str) -> ParserId {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    name.hash(&mut hasher);
    let raw = hasher.finish() as u32;
    // Add one to avoid zero.
    ParserId::from_raw(raw.wrapping_add(1))
}
fn outcome<F: FnOnce() -> String>(f: F) -> Result<String, String> {
    catch_unwind(AssertUnwindSafe(f)).map_err(|error| {
        if let Some(s) = error.downcast_ref::<String>() {
            s.clone()
        } else if let Some(s) = error.downcast_ref::<&str>() {
            (*s).into()
        } else {
            "non-string panic".into()
        }
    })
}
fn verify_view(input: &Input) {
    assert_eq!(input.before_remaining_checked(), input.remaining_checked());
    assert_eq!(
        outcome(|| input.before_remaining().to_string()),
        outcome(|| input.remaining().to_string())
    );
    if let Some(rest) = input.remaining_checked() {
        assert_eq!(
            rest.as_ptr(),
            input.source.as_ptr().wrapping_add(input.byte_offset)
        );
    }
    assert_eq!(input.before_is_empty(), input.is_empty());
    assert_eq!(input.before_position(), input.position());
    assert_eq!(input.before_byte_offset(), input.byte_offset());
    assert_eq!(input.before_line(), input.line());
    assert_eq!(input.before_column(), input.column());
    assert_eq!(before_empty_span(input), empty_span(input));
    let position = input.position();
    let value = serde_json::to_value(position).unwrap();
    assert_eq!(
        value,
        json!({"byte":input.byte_offset,"line":input.line,"column":input.column})
    );
    assert_eq!(
        serde_json::from_value::<InputPosition>(value).unwrap(),
        position
    );
}
fn verify_span(start: &Input, end: &Input) {
    let old = start.before_span_to(end);
    let current = start.span_to(end);
    assert_eq!(old, current);
    assert_eq!(
        before_span_from_inputs(start, end),
        span_from_inputs(start, end)
    );
    assert_eq!(
        Span::before_new(start.position(), end.position()),
        Span::new(start.position(), end.position())
    );
    assert_eq!(
        before_slice_input_text(start, end),
        slice_input_text(start, end)
    );
    let value = serde_json::to_value(&current).unwrap();
    assert_eq!(
        value,
        json!({"start":start.position(),"end":end.position()})
    );
    assert_eq!(serde_json::from_value::<Span>(value).unwrap(), current);
}
#[test]
fn input_and_span_preserve_borrows_shared_source_rejection_positions_and_serde() {
    for text in ["", "a", "β", "β\n尾\0", "e\u{301}", "👩‍💻", "\r\n x"] {
        let owned = Input::new(text);
        let old = Input::before_new(text);
        assert_eq!(owned, old);
        assert!(!Arc::ptr_eq(&owned.source, &old.source));
        let shared: Arc<str> = Arc::from(text);
        let old = Input::before_from_arc_str(shared.clone());
        let current = Input::from_arc_str(shared.clone());
        assert_eq!(old, current);
        assert!(Arc::ptr_eq(&shared, &current.source));
        assert_eq!(Arc::strong_count(&shared), 3);
        drop(old);
        drop(current);
        assert_eq!(Arc::strong_count(&shared), 1);
        for start in 0..=text.len() + 1 {
            for end in 0..=text.len() + 1 {
                for (line, column) in [(1, 1), (0, 0), (5, 7), (usize::MAX, usize::MAX)] {
                    for foreign in [false, true] {
                        let begin = Input {
                            source: shared.clone(),
                            byte_offset: start,
                            line,
                            column,
                        };
                        let finish = Input {
                            source: if foreign {
                                Arc::from("unrelated β")
                            } else {
                                shared.clone()
                            },
                            byte_offset: end,
                            line: 17,
                            column: 19,
                        };
                        verify_view(&begin);
                        verify_span(&begin, &finish);
                    }
                }
            }
        }
    }
    let start = Input {
        source: Arc::from("aβx"),
        byte_offset: 1,
        line: 0,
        column: usize::MAX,
    };
    let end = Input {
        source: Arc::from("other"),
        byte_offset: 3,
        line: 5,
        column: 0,
    };
    assert_eq!(slice_input_text(&start, &end), Some(TextString::from("β")));
    assert_eq!(
        start.span_to(&end),
        Span::new(start.position(), end.position())
    );
    let invalid = Input {
        byte_offset: 2,
        ..start.clone()
    };
    assert!(invalid.remaining_checked().is_none());
    assert!(outcome(|| invalid.remaining().into()).is_err());
    assert!(slice_input_text(&invalid, &end).is_none());
    let reverse = Input {
        byte_offset: 0,
        ..end.clone()
    };
    assert!(slice_input_text(&start, &reverse).is_none());
    let past = Input {
        byte_offset: usize::MAX,
        ..end
    };
    assert!(slice_input_text(&start, &past).is_none());
    for (actual, expected) in [
        (
            std::any::type_name::<Input>(),
            "reml_runtime::parse::combinator::Input",
        ),
        (
            std::any::type_name::<InputPosition>(),
            "reml_runtime::parse::combinator::InputPosition",
        ),
        (
            std::any::type_name::<Span>(),
            "reml_runtime::parse::combinator::Span",
        ),
    ] {
        assert_eq!(actual, expected);
    }
}
#[test]
fn parser_id_preserves_raw_values_hash_identity_and_parallel_uniqueness() {
    for raw in [0, 1, 17, u32::MAX - 1, u32::MAX] {
        let old = ParserId::before_from_raw(raw);
        let current = ParserId::from_raw(raw);
        assert_eq!(old, current);
        assert_eq!(old.before_as_u32(), current.as_u32());
        assert_eq!(current.as_u32(), raw);
        assert_eq!(std::mem::size_of_val(&current), std::mem::size_of::<u32>());
        assert_eq!(
            std::mem::align_of_val(&current),
            std::mem::align_of::<u32>()
        );
    }
    for name in ["", "identifier", "space", "β", "\0", "e\u{301}", "é", " a "] {
        assert_eq!(before_parser_id_from_name(name), parser_id_from_name(name));
        assert_eq!(parser_id_from_name(name), parser_id_from_name(name));
    }
    let threads = (0..8)
        .map(|_| {
            std::thread::spawn(|| {
                (0..64)
                    .map(|_| ParserId::fresh().as_u32())
                    .collect::<Vec<_>>()
            })
        })
        .collect::<Vec<_>>();
    let mut ids = threads
        .into_iter()
        .flat_map(|t| t.join().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(ids.len(), 512);
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 512);
    assert_eq!(
        std::any::type_name::<ParserId>(),
        "reml_runtime::parse::combinator::ParserId"
    );
}
