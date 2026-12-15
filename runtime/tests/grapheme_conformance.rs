use reml_runtime::text::{segment_graphemes, Str};

const GRAPHEME_TEST_DATA: &str =
    include_str!("../../tests/data/unicode/UAX29/GraphemeBreakTest-16.0.0.txt");

#[derive(Debug)]
struct GraphemeBreakCase {
    scalars: Vec<char>,
    boundaries: Vec<usize>,
}

#[test]
#[cfg_attr(not(feature = "unicode_full"), ignore)]
fn unicode_conformance_grapheme() {
    assert!(GRAPHEME_TEST_DATA.starts_with("# GraphemeBreakTest-16.0.0.txt"));
    assert_eq!(unicode_segmentation::UNICODE_VERSION, (16, 0, 0));
    let mut executed = 0usize;
    for (line_idx, line) in GRAPHEME_TEST_DATA.lines().enumerate() {
        let trimmed = line.split('#').next().unwrap_or(" ").trim();
        if trimmed.is_empty() {
            continue;
        }
        let case = parse_case(trimmed).unwrap_or_else(|err| {
            panic!("{} (line {})", err, line_idx + 1);
        });
        verify_case(&case, line_idx + 1);
        executed += 1;
    }
    assert_eq!(executed, 1093);
}

fn verify_case(case: &GraphemeBreakCase, line_no: usize) {
    let text: String = case.scalars.iter().collect();
    let str_ref = Str::from(text.as_str());
    let seq = segment_graphemes(&str_ref).expect("segment");
    let actual: Vec<String> = seq.iter().map(|g| g.as_str().to_string()).collect();
    let expected = expected_clusters(case);
    assert_eq!(
        actual, expected,
        "grapheme segmentation mismatch at line {}",
        line_no
    );
}

fn parse_case(data: &str) -> Result<GraphemeBreakCase, String> {
    let mut scalars = Vec::new();
    let mut boundaries = Vec::new();
    for token in data.split_whitespace() {
        match token {
            "÷" => boundaries.push(scalars.len()),
            "×" => {}
            value => {
                let code = u32::from_str_radix(value, 16)
                    .map_err(|err| format!("invalid scalar {value}: {err}"))?;
                let ch =
                    char::from_u32(code).ok_or_else(|| format!("invalid code point {value}"))?;
                scalars.push(ch);
            }
        }
    }
    if *boundaries.last().unwrap_or(&usize::MAX) != scalars.len() {
        boundaries.push(scalars.len());
    }
    Ok(GraphemeBreakCase {
        scalars,
        boundaries,
    })
}

fn expected_clusters(case: &GraphemeBreakCase) -> Vec<String> {
    case.boundaries
        .windows(2)
        .map(|window| {
            let start = window[0];
            let end = window[1];
            case.scalars[start..end].iter().collect()
        })
        .collect()
}
