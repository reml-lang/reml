use super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

fn reference_advance(input: &Input, bytes: usize) -> Input {
    let available = input.source.len().saturating_sub(input.byte_offset);
    let step = bytes.min(available);
    let start = input.byte_offset;
    let end = input.byte_offset + step;
    debug_assert!(
        input.source.is_char_boundary(start),
        "Input.byte_offset が UTF-8 境界ではありません: {start}"
    );
    debug_assert!(
        input.source.is_char_boundary(end),
        "Input.advance(bytes={bytes}) により UTF-8 境界でない位置へ進もうとしました: {end}"
    );
    let slice = input
        .source
        .get(start..end)
        .expect("Input.advance の範囲が UTF-8 境界ではありません（advance(bytes) の誤用の可能性）");
    let mut line = input.line;
    let mut column = input.column;

    let mut preceding_cr = start > 0 && input.source.as_bytes()[start - 1] == b'\r';
    for scalar in slice.chars() {
        if scalar == '\r' || (scalar == '\n' && !preceding_cr) {
            line += 1;
            column = 1;
        } else if scalar != '\n' {
            column += 1;
        }
        preceding_cr = scalar == '\r';
    }

    Input {
        source: Arc::clone(&input.source),
        byte_offset: input.byte_offset + step,
        line,
        column,
    }
}

fn outcome(input: &Input, bytes: usize, before: bool) -> Result<(Input, usize), String> {
    catch_unwind(AssertUnwindSafe(|| {
        let next = if before {
            reference_advance(input, bytes)
        } else {
            input.advance(bytes)
        };
        let owners = Arc::strong_count(&input.source);
        (next, owners)
    }))
    .map_err(|error| {
        if let Some(s) = error.downcast_ref::<String>() {
            s.clone()
        } else if let Some(s) = error.downcast_ref::<&str>() {
            (*s).to_owned()
        } else {
            "non-string panic".to_owned()
        }
    })
}

#[test]
fn input_advance_tracks_scalar_coordinates_and_preserves_boundaries_and_ownership() {
    let texts = [
        "",
        "x",
        "abc",
        "\n",
        "\r\n",
        "a\n\nb",
        "\r",
        "β",
        "aβx",
        "e\u{301}",
        "👩‍💻",
        "🇯🇵",
        "β\nx",
        "a\nβ",
        "β\r\n😀x",
        "\0\t x",
        "\u{2028}x",
    ];
    let mut cases = 0;
    for text in texts {
        let source: Arc<str> = Arc::from(text);
        for offset in 0..=text.len() + 1 {
            for bytes in [0, 1, 2, 3, 4, text.len(), text.len() + 1, usize::MAX] {
                for (line, column) in [(1, 1), (5, 7), (0, 0), (usize::MAX, 1), (1, usize::MAX)] {
                    let input = Input {
                        source: Arc::clone(&source),
                        byte_offset: offset,
                        line,
                        column,
                    };
                    let snapshot = input.clone();
                    let owners = Arc::strong_count(&source);
                    let before = outcome(&input, bytes, true);
                    let current = outcome(&input, bytes, false);
                    assert_eq!(
                        before.as_ref().map(|(i, c)| (i, *c)),
                        current.as_ref().map(|(i, c)| (i, c - 1)),
                        "text={text:?}/offset={offset}/bytes={bytes}/line={line}/column={column}"
                    );
                    if let Ok((next, _)) = &current {
                        assert!(Arc::ptr_eq(&source, &next.source));
                        assert_eq!(next.remaining_checked(), text.get(next.byte_offset..));
                        assert_eq!(next.is_empty(), next.byte_offset >= text.len());
                    }
                    assert_eq!(input, snapshot);
                    drop(before);
                    drop(current);
                    assert_eq!(owners, Arc::strong_count(&source));
                    cases += 1;
                }
            }
        }
    }
    eprintln!("Input.advance original/current cases={cases}");
}
