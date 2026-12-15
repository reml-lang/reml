//! Compares Unicode ranges, diagnostics, and owned results with the original callbacks.
use super::super::{
    dec_ref, parser_from_ptr, reml_parse_parser_release, reml_unbox_char, runtime_plan_from_ptr,
};
use super::*;
use crate::run_config::RunConfig;
/// Normalizes a Unicode name for comparison.
fn before_normalize_unicode_name(name: &str) -> String {
    name.chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .flat_map(|ch| ch.to_lowercase())
        .collect()
}

#[derive(Clone, Copy)]
/// Unicode General Category to match.
enum BeforeUnicodeCategoryKind {
    /// Uppercase letter category.
    UppercaseLetter,
    /// Lowercase letter category.
    LowercaseLetter,
    /// Decimal digit category.
    DecimalNumber,
}

impl BeforeUnicodeCategoryKind {
    /// Converts a display name to a category.
    fn from_name(name: &str) -> Option<Self> {
        match before_normalize_unicode_name(name).as_str() {
            "lu" | "upper" | "uppercaseletter" => Some(Self::UppercaseLetter),
            "ll" | "lower" | "lowercaseletter" => Some(Self::LowercaseLetter),
            "nd" | "decimalnumber" => Some(Self::DecimalNumber),
            _ => None,
        }
    }

    /// Returns the canonical property and value for the shared plan.
    fn plan_class(self) -> (&'static str, &'static str) {
        match self {
            BeforeUnicodeCategoryKind::UppercaseLetter => ("general_category", "Lu"),
            BeforeUnicodeCategoryKind::LowercaseLetter => ("general_category", "Ll"),
            BeforeUnicodeCategoryKind::DecimalNumber => ("general_category", "Nd"),
        }
    }
}

#[derive(Clone, Copy)]
/// Unicode Script to match.
enum BeforeUnicodeScriptKind {
    /// Han.
    Han,
    /// Hiragana.
    Hiragana,
    /// Katakana.
    Katakana,
    /// Latin.
    Latin,
    /// Arabic.
    Arabic,
}

impl BeforeUnicodeScriptKind {
    /// Converts a display name to a script.
    fn from_name(name: &str) -> Option<Self> {
        match before_normalize_unicode_name(name).as_str() {
            "han" => Some(Self::Han),
            "hiragana" => Some(Self::Hiragana),
            "katakana" => Some(Self::Katakana),
            "latin" => Some(Self::Latin),
            "arabic" => Some(Self::Arabic),
            _ => None,
        }
    }

    /// Returns the canonical property and value for the shared plan.
    fn plan_class(self) -> (&'static str, &'static str) {
        match self {
            BeforeUnicodeScriptKind::Han => ("script", "Han"),
            BeforeUnicodeScriptKind::Hiragana => ("script", "Hiragana"),
            BeforeUnicodeScriptKind::Katakana => ("script", "Katakana"),
            BeforeUnicodeScriptKind::Latin => ("script", "Latin"),
            BeforeUnicodeScriptKind::Arabic => ("script", "Arabic"),
        }
    }
}

#[derive(Clone, Copy)]
/// Unicode property to match.
enum BeforeUnicodePropertyKind {
    /// Whitespace property.
    WhiteSpace,
}

impl BeforeUnicodePropertyKind {
    /// Converts a display name to a property.
    fn from_name(name: &str) -> Option<Self> {
        match before_normalize_unicode_name(name).as_str() {
            "whitespace" | "space" => Some(Self::WhiteSpace),
            _ => None,
        }
    }

    /// Returns the canonical property and value for the shared plan.
    fn plan_class(self) -> (&'static str, &'static str) {
        match self {
            BeforeUnicodePropertyKind::WhiteSpace => ("binary", "White_Space"),
        }
    }
}

/// Builds a Unicode predicate parser.
fn before_build_unicode_predicate_parser(
    kind: &'static str,
    name: String,
    property: &'static str,
    value: &'static str,
) -> *mut reml_parse_parser_t {
    let ranges = reml_parse_plan::lexer_engine::canonical_unicode_ranges(property, value)
        .expect("known Unicode class must compile");
    let predicate_ranges = ranges.clone();
    let missing_message = format!("{kind}: 入力がありません");
    let mismatch_message = format!("{kind}: 条件に一致しません ({name})");
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let mut chars = start_input.remaining().char_indices();
        let Some((_, ch)) = chars.next() else {
            return Reply::Err {
                error: ParseError::new(missing_message.clone(), start_input.position()),
                consumed: false,
                committed: false,
            };
        };
        let scalar = ch as u32;
        let matched = predicate_ranges
            .binary_search_by(|range| {
                if range.end < scalar {
                    std::cmp::Ordering::Less
                } else if range.start > scalar {
                    std::cmp::Ordering::Greater
                } else {
                    std::cmp::Ordering::Equal
                }
            })
            .is_ok();
        if matched {
            let rest = start_input.advance(ch.len_utf8());
            let span = start_input.span_to(&rest);
            state.set_input(rest.clone());
            Reply::Ok {
                value: ParseValue(unsafe { reml_box_char(ch as u32) }),
                span,
                consumed: true,
                committed: false,
                rest,
            }
        } else {
            Reply::Err {
                error: ParseError::new(mismatch_message.clone(), start_input.position()),
                consumed: false,
                committed: false,
            }
        }
    });
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::UnicodeClass {
            property: property.into(),
            value: value.into(),
            ranges,
        }),
    )
}

/// Builds a failing parser for an unknown Unicode name.
fn before_build_unknown_unicode_parser(
    kind: &'static str,
    name: String,
) -> *mut reml_parse_parser_t {
    let message = format!("{kind}: 未知の名前: {name}");
    let plan_message = message.clone();
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        Reply::Err {
            error: ParseError::new(message.clone(), start_input.position()),
            consumed: false,
            committed: false,
        }
    });
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::Fail {
            diagnostic: Box::new(PlanDiagnostic {
                code: Cow::Owned(format!("parse.{kind}.unknown_name")),
                message: Some(plan_message),
                severity: DiagnosticSeverity::Error,
                cause: DiagnosticCause::Lexical,
                unexpected: Some(name),
                expected: Default::default(),
                context: Default::default(),
                secondary_spans: Vec::new(),
                primary_span: None,
                action: None,
                stage: Some("parser".into()),
                notes: Vec::new(),
                extensions: BTreeMap::new(),
                fix: None,
            }),
        }),
    )
}

/// Consumes one character matching the named Unicode General Category.
///
/// # Notes
///
/// - Returns a failing parser if `_name` is unknown.
extern "C" fn before_reml_std_parse_unicode_category_v1(
    _name: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let name = string_from_ptr(_name);
    match BeforeUnicodeCategoryKind::from_name(&name) {
        Some(kind) => {
            let (property, value) = kind.plan_class();
            before_build_unicode_predicate_parser("unicode_category", name, property, value)
        }
        None => before_build_unknown_unicode_parser("unicode_category", name),
    }
}

/// Consumes one character matching the named Unicode Script.
///
/// # Notes
///
/// - Returns a failing parser if `_name` is unknown.
extern "C" fn before_reml_std_parse_unicode_script_v1(
    _name: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let name = string_from_ptr(_name);
    match BeforeUnicodeScriptKind::from_name(&name) {
        Some(kind) => {
            let (property, value) = kind.plan_class();
            before_build_unicode_predicate_parser("unicode_script", name, property, value)
        }
        None => before_build_unknown_unicode_parser("unicode_script", name),
    }
}

/// Consumes one character matching the named Unicode property.
///
/// # Notes
///
/// - Returns a failing parser if `_name` is unknown.
extern "C" fn before_reml_std_parse_unicode_property_v1(
    _name: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let name = string_from_ptr(_name);
    match BeforeUnicodePropertyKind::from_name(&name) {
        Some(kind) => {
            let (property, value) = kind.plan_class();
            before_build_unicode_predicate_parser("unicode_property", name, property, value)
        }
        None => before_build_unknown_unicode_parser("unicode_property", name),
    }
}

fn string_arg(text: &str) -> reml_string_t {
    reml_string_t {
        data: text.as_ptr().cast(),
        length: text.len() as i64,
    }
}
fn pair(face: usize, name: &str) -> (*mut reml_parse_parser_t, *mut reml_parse_parser_t) {
    let owned = name.to_owned();
    let argument = string_arg(&owned);
    let (old, new) = match face {
        0 => (
            before_reml_std_parse_unicode_category_v1(&argument),
            reml_std_parse_unicode_category_v1(&argument),
        ),
        1 => (
            before_reml_std_parse_unicode_script_v1(&argument),
            reml_std_parse_unicode_script_v1(&argument),
        ),
        _ => (
            before_reml_std_parse_unicode_property_v1(&argument),
            reml_std_parse_unicode_property_v1(&argument),
        ),
    };
    let old_plan = runtime_plan_from_ptr(old).unwrap();
    let new_plan = runtime_plan_from_ptr(new).unwrap();
    assert_eq!(
        format!("{:?}", old_plan.plan()),
        format!("{:?}", new_plan.plan()),
        "name={name}"
    );
    (old, new)
}
fn config(mode: usize) -> RunConfig {
    let mut cfg = RunConfig {
        packrat: mode & 1 != 0,
        ..RunConfig::default()
    };
    if mode & 6 != 0 {
        let mut limits = serde_json::Map::new();
        if mode & 2 != 0 {
            limits.insert("max_depth".into(), serde_json::json!(0));
        }
        if mode & 4 != 0 {
            limits.insert("max_ast_nodes".into(), serde_json::json!(0));
        }
        cfg.extensions.insert("limits".into(), limits);
    }
    cfg
}
fn observe(pointer: *mut reml_parse_parser_t, text: &str, offset: usize, cfg: RunConfig) -> String {
    let parser = parser_from_ptr(pointer).unwrap();
    let mut state = ParseState::new(text, cfg);
    let initial = state.input().advance(offset);
    state.set_input(initial);
    let shown = match parser.parse(&mut state) {
        Reply::Ok {
            value,
            span,
            rest,
            consumed,
            committed,
        } => {
            let scalar = unsafe { reml_unbox_char(value.ptr()) };
            unsafe { dec_ref(value.ptr()) };
            format!(
                "ok:{scalar}:{span:?}:{:?}:{consumed}:{committed}",
                rest.position()
            )
        }
        Reply::Err {
            error,
            consumed,
            committed,
        } => format!("err:{error:?}:{consumed}:{committed}"),
    };
    let diagnostics = state.take_diagnostics();
    format!(
        "{shown}|{:?}|{:?}|{diagnostics:?}",
        state.input().position(),
        state.input().remaining()
    )
}
#[test]
fn unicode_classes_match_legacy_name_normalization_closed_kinds_diagnostics_and_offsets() {
    for (face, names) in [
        (
            0,
            vec![
                "Lu",
                "upper",
                "UppercaseLetter",
                "uppercase-letter",
                "LL",
                "lower",
                "LowercaseLetter",
                "Nd",
                "decimal number",
                "",
                "unknown",
                "あ",
                "Luあ",
                "l u",
                "UPPER_case.LETTER",
            ],
        ),
        (
            1,
            vec![
                "Han",
                "Hiragana",
                "KATA_kana",
                "latin",
                "Arabic",
                "",
                "unknown-script",
                "Latinあ",
            ],
        ),
        (
            2,
            vec![
                "White_Space",
                "white space",
                "Space",
                "WHITE-space",
                "",
                "Unknown",
                "spaceあ",
            ],
        ),
    ] {
        for name in names {
            let (old, new) = pair(face, name);
            for mode in 0..8 {
                for text in [
                    "", "A", "a", "0", "あ", "漢", "ア", "ع", "😀", "　", "\u{00a0}", "\u{2003}",
                    "\n", "\r\nあA", "😀あx",
                ] {
                    for offset in text
                        .char_indices()
                        .map(|(i, _)| i)
                        .chain(std::iter::once(text.len()))
                    {
                        assert_eq!(
                            observe(old, text, offset, config(mode)),
                            observe(new, text, offset, config(mode)),
                            "face={face},name={name},text={text:?},offset={offset},mode={mode}"
                        );
                    }
                }
            }
            reml_parse_parser_release(old);
            reml_parse_parser_release(new);
        }
    }
    for (old, new) in [
        (
            before_reml_std_parse_unicode_category_v1(std::ptr::null()),
            reml_std_parse_unicode_category_v1(std::ptr::null()),
        ),
        (
            before_reml_std_parse_unicode_script_v1(std::ptr::null()),
            reml_std_parse_unicode_script_v1(std::ptr::null()),
        ),
        (
            before_reml_std_parse_unicode_property_v1(std::ptr::null()),
            reml_std_parse_unicode_property_v1(std::ptr::null()),
        ),
    ] {
        assert_eq!(
            observe(old, "A", 0, RunConfig::default()),
            observe(new, "A", 0, RunConfig::default())
        );
        reml_parse_parser_release(old);
        reml_parse_parser_release(new);
    }
}
#[test]
fn unicode_range_search_matches_legacy_at_every_boundary_and_adjacent_scalar() {
    for (face, name) in [
        (0, "Lu"),
        (0, "Ll"),
        (0, "Nd"),
        (1, "Han"),
        (1, "Hiragana"),
        (1, "Katakana"),
        (1, "Latin"),
        (1, "Arabic"),
        (2, "Space"),
    ] {
        let (old, new) = pair(face, name);
        let plan = runtime_plan_from_ptr(old).unwrap();
        let ranges = plan
            .plan()
            .nodes
            .iter()
            .find_map(|node| {
                if let PlanNode::UnicodeClass { ranges, .. } = node {
                    Some(ranges)
                } else {
                    None
                }
            })
            .unwrap();
        let mut scalars = std::collections::BTreeSet::new();
        for range in ranges {
            for edge in [range.start, range.end] {
                for scalar in [edge.saturating_sub(1), edge, edge.saturating_add(1)] {
                    if let Some(ch) = char::from_u32(scalar) {
                        scalars.insert(ch);
                    }
                }
            }
        }
        for ch in scalars {
            let input = format!("{ch}あ");
            assert_eq!(
                observe(old, &input, 0, RunConfig::default()),
                observe(new, &input, 0, RunConfig::default()),
                "face={face},name={name},scalar={ch:?}"
            );
        }
        reml_parse_parser_release(old);
        reml_parse_parser_release(new);
    }
}
#[test]
fn unicode_results_and_diagnostics_outlive_parser_and_input_on_small_stack() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for (face, name, ch) in [(0, "Lu", 'A'), (1, "Han", '漢'), (2, "Space", '　')] {
                let (old, new) = pair(face, name);
                let mut held = Vec::new();
                for pointer in [old, new] {
                    let input = format!("{ch}") + &"あ😀".repeat(65536);
                    let parser = parser_from_ptr(pointer).unwrap();
                    let mut state = ParseState::new(&input, RunConfig::default());
                    let Reply::Ok { value, .. } = parser.parse(&mut state) else {
                        panic!("既知classが成功しない")
                    };
                    held.push(value.ptr());
                    drop(state);
                    drop(parser);
                    drop(input);
                    reml_parse_parser_release(pointer);
                }
                for value in held {
                    assert_eq!(unsafe { reml_unbox_char(value) }, ch as u32);
                    unsafe { dec_ref(value) };
                }
            }
            let (old, new) = pair(1, "unknown-script");
            let mut diagnostics = Vec::new();
            for pointer in [old, new] {
                let parser = parser_from_ptr(pointer).unwrap();
                let mut state = ParseState::new("A", RunConfig::default());
                let Reply::Err { error, .. } = parser.parse(&mut state) else {
                    panic!("未知classが拒否されない")
                };
                diagnostics.push(error);
                drop(state);
                drop(parser);
                reml_parse_parser_release(pointer);
            }
            assert_eq!(
                format!("{:?}", diagnostics[0]),
                format!("{:?}", diagnostics[1])
            );
            assert!(diagnostics[0].message.contains("unknown-script"));
        })
        .unwrap()
        .join()
        .unwrap();
}
#[test]
fn unicode_class_timing_comparison_preserves_legacy_matches_and_rejections() {
    use std::{hint::black_box, time::Instant};
    for (face, name, text) in [
        (0, "Lu", "Aあ"),
        (1, "Hiragana", "あx"),
        (2, "Space", "　x"),
        (1, "unknown", "A"),
    ] {
        let (old, new) = pair(face, name);
        let parsers = [parser_from_ptr(old).unwrap(), parser_from_ptr(new).unwrap()];
        for round in 0..5 {
            let mut elapsed = [0u128; 2];
            let mut sums = [0u64; 2];
            for index in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                let start = Instant::now();
                for _ in 0..2000 {
                    let mut state = ParseState::new(black_box(text), RunConfig::default());
                    if let Reply::Ok { value, .. } = parsers[index].parse(&mut state) {
                        sums[index] += unsafe { reml_unbox_char(value.ptr()) } as u64;
                        unsafe { dec_ref(value.ptr()) };
                    }
                }
                elapsed[index] = start.elapsed().as_nanos();
            }
            assert_eq!(sums[0], sums[1]);
            println!(
                "CMR_UNICODE_PERF name={name} round={round} before_ns={} current_ns={} sum={}",
                elapsed[0], elapsed[1], sums[0]
            );
        }
        drop(parsers);
        reml_parse_parser_release(old);
        reml_parse_parser_release(new);
    }
}
