//! Test cases and matchers for the `std.test` DSL.
//!
//! Supports expectations for ASTs, errors, and golden snapshots,
//! and validates parser output with [`test_parser`](crate::test::dsl::test_parser).

use std::fmt::Debug;
use std::path::{Path, PathBuf};

use crate::parse::{run_with_default, ParseResult, Parser};
use crate::prelude::ensure::{DiagnosticSeverity, GuardDiagnostic};
use reml_runtime_core::golden_reference::{self, Root, ROOT_ENV};

use super::{
    record_test_outcome, SnapshotMode, SnapshotPolicy, TestError, TestErrorKind, TestResult,
};

/// Single test case in the DSL.
///
/// # Examples
///
/// ```
/// use reml_runtime::test::dsl::{AstMatcher, DslCase, DslExpectation};
///
/// let case: DslCase<String> = DslCase {
///     name: Some("basic".into()),
///     source: "let x = 1;".into(),
///     expect: DslExpectation::Ast(AstMatcher::Any),
/// };
/// let _ = case;
/// ```
#[derive(Clone, Debug)]
pub struct DslCase<T> {
    /// Case name. If absent, assigns a sequential name.
    pub name: Option<String>,
    /// Input source passed to the parser.
    pub source: String,
    /// Expected AST, error, or golden snapshot.
    pub expect: DslExpectation<T>,
}

/// Kind of expectation supported by the DSL.
///
/// # Examples
///
/// ```
/// use reml_runtime::test::dsl::{AstMatcher, DslExpectation};
///
/// let expect = DslExpectation::Ast(AstMatcher::Exact(1u32));
/// let _ = expect;
/// ```
#[derive(Clone, Debug)]
pub enum DslExpectation<T> {
    /// Checks that the AST matches.
    Ast(AstMatcher<T>),
    /// Checks the AST and remaining input.
    AstRest(AstMatcher<T>, String),
    /// Checks the AST and byte range of the consumed span.
    AstSpan(AstMatcher<T>, usize, usize),
    /// Checks the AST and whether recovery occurred.
    Recovered(AstMatcher<T>, bool),
    /// Checks the AST and minimum recovery count in the profile.
    Metrics(AstMatcher<T>, u64),
    /// Checks the error contents.
    Error(ErrorExpectation),
    /// Verifies a golden snapshot.
    Golden(GoldenCase),
}

/// Matcher for an AST expectation.
///
/// # Examples
///
/// ```
/// use reml_runtime::test::dsl::{pattern, AstMatcher};
///
/// let exact = AstMatcher::Exact(1u32);
/// let wildcard: AstMatcher<u32> = AstMatcher::Any;
/// let pat: AstMatcher<String> = pattern("Node { ... }");
/// let _ = (exact, wildcard, pat);
/// ```
#[derive(Clone, Debug)]
pub enum AstMatcher<T> {
    /// Matches the expected value exactly.
    Exact(T),
    /// Matches any value.
    Any,
    /// Matches a pattern against the debug representation.
    Pattern(String),
    /// Matches an array by applying a matcher to each element.
    List(Vec<AstMatcher<T>>),
    /// Partially matches a record by applying matchers to selected keys.
    Record(Vec<(String, AstMatcher<T>)>),
}

impl<T: PartialEq + Debug> AstMatcher<T> {
    /// Checks whether the matcher accepts the actual value.
    fn matches(&self, actual: &T) -> bool {
        match self {
            AstMatcher::Exact(expected) => expected == actual,
            AstMatcher::Any => true,
            _ => {
                let actual = normalize_debug(&format!("{actual:#?}"));
                let pattern = matcher_to_pattern_string(self);
                matches_pattern(&actual, &pattern)
            }
        }
    }
}

/// Creates a pattern matcher for the debug representation.
///
/// # Examples
///
/// ```
/// use reml_runtime::test::dsl::{pattern, AstMatcher};
///
/// let matcher: AstMatcher<String> = pattern("Node { ... }");
/// let _ = matcher;
/// ```
pub fn pattern<T>(pattern: impl Into<String>) -> AstMatcher<T> {
    AstMatcher::Pattern(pattern.into())
}

/// Creates a matcher for array elements.
///
/// # Examples
///
/// ```
/// use reml_runtime::test::dsl::{list, AstMatcher};
///
/// let matcher: AstMatcher<u32> = list(vec![AstMatcher::Exact(1), AstMatcher::Any]);
/// let _ = matcher;
/// ```
pub fn list<T>(items: Vec<AstMatcher<T>>) -> AstMatcher<T> {
    AstMatcher::List(items)
}

/// Creates a matcher for a subset of record fields.
///
/// # Examples
///
/// ```
/// use reml_runtime::test::dsl::{record, AstMatcher};
///
/// let matcher: AstMatcher<String> = record(vec![("name".to_string(), AstMatcher::Any)]);
/// let _ = matcher;
/// ```
pub fn record<T>(fields: Vec<(String, AstMatcher<T>)>) -> AstMatcher<T> {
    AstMatcher::Record(fields)
}

/// Fields used to describe an expected error.
///
/// # Examples
///
/// ```
/// use reml_runtime::test::dsl::{AtSpec, ErrorExpectation};
///
/// let expect = ErrorExpectation {
///     code: "parser.syntax.expected_tokens".into(),
///     at: Some(AtSpec::LineCol { line: 1, col: 1 }),
///     message: None,
/// };
/// let _ = expect;
/// ```
#[derive(Clone, Debug)]
pub struct ErrorExpectation {
    /// Expected diagnostic code.
    pub code: String,
    /// Expected source location.
    pub at: Option<AtSpec>,
    /// Expected message fragment.
    pub message: Option<String>,
}

/// Representation of an expected error location.
///
/// # Examples
///
/// ```
/// use reml_runtime::test::dsl::AtSpec;
///
/// let by_offset = AtSpec::Offset(3);
/// let by_line_col = AtSpec::LineCol { line: 2, col: 5 };
/// let _ = (by_offset, by_line_col);
/// ```
#[derive(Clone, Debug)]
pub enum AtSpec {
    /// Location specified by byte offset.
    Offset(usize),
    /// Location specified by line and column.
    LineCol { line: usize, col: usize },
}

/// Test case using golden snapshots.
///
/// # Examples
///
/// ```
/// use reml_runtime::test::dsl::GoldenCase;
///
/// let case = GoldenCase::new("case-1", "input.reml", "case-1.ast", "case-1.error");
/// let _ = case;
/// ```
#[derive(Clone, Debug)]
pub struct GoldenCase {
    /// Case ID.
    pub case_id: String,
    /// Input file path.
    pub input_path: PathBuf,
    /// AST snapshot path.
    pub expected_ast_path: PathBuf,
    /// Error JSON snapshot path.
    pub expected_error_path: PathBuf,
    /// Snapshot policy.
    pub policy: SnapshotPolicy,
}

impl GoldenCase {
    /// Creates a golden case from explicit paths.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::test::dsl::GoldenCase;
    ///
    /// let case = GoldenCase::new("case-1", "input.reml", "case-1.ast", "case-1.error");
    /// let _ = case;
    /// ```
    pub fn new(
        case_id: impl Into<String>,
        input_path: impl Into<PathBuf>,
        expected_ast_path: impl Into<PathBuf>,
        expected_error_path: impl Into<PathBuf>,
    ) -> Self {
        Self {
            case_id: case_id.into(),
            input_path: input_path.into(),
            expected_ast_path: expected_ast_path.into(),
            expected_error_path: expected_error_path.into(),
            policy: SnapshotPolicy::verify(),
        }
    }

    /// Creates a golden case using default paths derived from the case ID.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::test::dsl::GoldenCase;
    ///
    /// let case = GoldenCase::from_case_id("case-1", "inputs", "expectations");
    /// let _ = case;
    /// ```
    pub fn from_case_id(
        case_id: impl Into<String>,
        input_root: impl Into<PathBuf>,
        expected_root: impl Into<PathBuf>,
    ) -> Self {
        let case_id = case_id.into();
        let input_path = input_root.into().join(format!("{case_id}.input"));
        let expected_root = expected_root.into();
        let expected_ast_path = expected_root.join(format!("{case_id}.ast"));
        let expected_error_path = expected_root.join(format!("{case_id}.error"));
        Self {
            case_id,
            input_path,
            expected_ast_path,
            expected_error_path,
            policy: SnapshotPolicy::verify(),
        }
    }
}

/// Checks parser behavior against a sequence of DSL cases.
///
/// # Examples
///
/// ```
/// use reml_runtime::parse::{Parser, Reply, Span};
/// use reml_runtime::test::dsl::{AstMatcher, DslCase, DslExpectation, test_parser};
///
/// let parser = Parser::new(|state| {
///     let input = state.input().clone();
///     let span = Span::new(input.position(), input.position());
///     Reply::Ok {
///         value: 1u32,
///         span,
///         consumed: false,
///         committed: false,
///         rest: input,
///     }
/// });
///
/// let cases = [DslCase {
///     name: Some("ok".into()),
///     source: "".into(),
///     expect: DslExpectation::Ast(AstMatcher::Exact(1)),
/// }];
///
/// test_parser(parser, &cases).expect("parser should match");
/// ```
///
/// # Errors
///
/// Returns [`TestError`] if a result fails its case expectation.
pub fn test_parser<T>(parser: Parser<T>, cases: &[DslCase<T>]) -> TestResult
where
    T: Clone + PartialEq + Debug + Send + Sync + 'static,
{
    for (index, case) in cases.iter().enumerate() {
        let case_name = case.name.clone().unwrap_or_else(|| format!("case_{index}"));
        let outcome = match &case.expect {
            DslExpectation::Ast(matcher) => {
                let result = run_with_default(&parser, &case.source);
                match_ast(&result, matcher, &case.source)
            }
            DslExpectation::AstRest(matcher, expected_rest) => {
                let result = run_with_default(&parser, &case.source);
                match_ast(&result, matcher, &case.source).and_then(|()| {
                    let rest = result
                        .span
                        .as_ref()
                        .and_then(|span| case.source.get(span.end.byte..))
                        .unwrap_or(&case.source);
                    if rest == expected_rest {
                        Ok(())
                    } else {
                        Err(
                            TestError::new(TestErrorKind::AssertionFailed, "parser rest mismatch")
                                .with_context("actual", rest)
                                .with_context("expected", expected_rest),
                        )
                    }
                })
            }
            DslExpectation::AstSpan(matcher, start, end) => {
                let result = run_with_default(&parser, &case.source);
                match_ast(&result, matcher, &case.source).and_then(|()| {
                    let actual = result
                        .span
                        .as_ref()
                        .map(|span| (span.start.byte, span.end.byte));
                    if actual == Some((*start, *end)) {
                        Ok(())
                    } else {
                        Err(
                            TestError::new(TestErrorKind::AssertionFailed, "parser span mismatch")
                                .with_context("actual", format!("{actual:?}"))
                                .with_context("expected", format!("({start}, {end})"))
                                .with_context("span", format!("{actual:?}")),
                        )
                    }
                })
            }
            DslExpectation::Recovered(matcher, expected) => {
                let result = run_with_default(&parser, &case.source);
                match_ast(&result, matcher, &case.source).and_then(|()| {
                    if result.recovered == *expected {
                        Ok(())
                    } else {
                        Err(TestError::new(
                            TestErrorKind::AssertionFailed,
                            "parser recovery mismatch",
                        )
                        .with_context("actual", result.recovered.to_string())
                        .with_context("expected", expected.to_string()))
                    }
                })
            }
            DslExpectation::Metrics(matcher, min_recoveries) => {
                let result = run_with_default(&parser, &case.source);
                match_ast(&result, matcher, &case.source).and_then(|()| {
                    let actual = result.profile.as_ref().map(|profile| profile.recoveries);
                    if actual.map_or(*min_recoveries == 0, |value| value >= *min_recoveries) {
                        Ok(())
                    } else {
                        Err(TestError::new(
                            TestErrorKind::AssertionFailed,
                            "parser metrics mismatch",
                        )
                        .with_context("actual", format!("{actual:?}"))
                        .with_context("expected", format!("recoveries>={min_recoveries}")))
                    }
                })
            }
            DslExpectation::Error(expectation) => {
                let result = run_with_default(&parser, &case.source);
                match_error(&result, expectation, &case.source)
            }
            DslExpectation::Golden(golden) => match_golden(&parser, golden),
        };
        record_test_outcome(case_name, outcome)?;
    }
    Ok(())
}

/// Checks that the parser result matches the expected AST.
fn match_ast<T>(result: &ParseResult<T>, matcher: &AstMatcher<T>, source: &str) -> TestResult
where
    T: Clone + PartialEq + Debug + Send + Sync + 'static,
{
    if !result.diagnostics.is_empty() {
        return Err(TestError::new(
            TestErrorKind::AssertionFailed,
            "expected AST but diagnostics were emitted",
        )
        .with_context("source", source));
    }
    match result.value.as_ref() {
        Some(value) if matcher.matches(value) => Ok(()),
        Some(value) => {
            let actual = normalize_debug(&format!("{value:#?}"));
            let pattern = matcher_to_pattern_string(matcher);
            if std::env::var_os("REML_TEST_DSL_DEBUG").is_some() {
                eprintln!("test_parser.debug actual={actual}");
                eprintln!("test_parser.debug pattern={pattern}");
            }
            Err(TestError::new(
                TestErrorKind::AssertionFailed,
                format!("AST mismatch: actual={value:?}"),
            )
            .with_context("source", source))
        }
        None => Err(TestError::new(
            TestErrorKind::AssertionFailed,
            "expected AST but parser returned no value",
        )
        .with_context("source", source)),
    }
}

/// Checks that the parser result matches the expected error.
fn match_error<T>(
    result: &ParseResult<T>,
    expectation: &ErrorExpectation,
    source: &str,
) -> TestResult
where
    T: Clone + PartialEq + Debug + Send + Sync + 'static,
{
    let diagnostics: Vec<GuardDiagnostic> = result
        .guard_diagnostics()
        .into_iter()
        .filter(|diag| diag.severity == DiagnosticSeverity::Error)
        .collect();
    if diagnostics.is_empty() {
        return Err(TestError::new(
            TestErrorKind::AssertionFailed,
            "expected error but diagnostics were empty",
        )
        .with_context("source", source));
    }

    let source_len = source.len();
    let candidates = select_preferred_diagnostics(&diagnostics);
    if candidates.iter().any(|diag| {
        matches_error_code(&expectation.code, diag, source_len)
            && matches_error_position(expectation.at.as_ref(), diag)
            && matches_error_message(expectation.message.as_ref(), diag)
    }) {
        Ok(())
    } else {
        let codes = candidates
            .iter()
            .map(|diag| diag.code)
            .collect::<Vec<_>>()
            .join(", ");
        Err(TestError::new(
            TestErrorKind::AssertionFailed,
            format!("error expectation mismatch: expected={}", expectation.code),
        )
        .with_context("actual_codes", codes)
        .with_context("source", source))
    }
}

/// Verifies the parser result against existing golden files.
fn match_golden<T>(parser: &Parser<T>, golden: &GoldenCase) -> TestResult
where
    T: Clone + PartialEq + Debug + Send + Sync + 'static,
{
    if golden.policy.mode != SnapshotMode::Verify {
        return Err(TestError::new(
            TestErrorKind::HarnessFailure,
            "source-level GoldenCase supports verify mode only",
        ));
    }
    let path = std::env::var_os(ROOT_ENV);
    let root = Root::open(path.as_deref().map(Path::new)).map_err(golden_error)?;
    let input = root.read(&golden.input_path).map_err(golden_error)?;
    let result = run_with_default(parser, &input);
    let diagnostics = result.guard_diagnostics();
    if diagnostics.is_empty() {
        let Some(value) = result.value.as_ref() else {
            return Err(TestError::new(
                TestErrorKind::AssertionFailed,
                "golden case expected value but parser returned none",
            ));
        };
        root.verify(
            &golden.expected_ast_path,
            &format!("{value:#?}"),
            golden.policy.normalize,
        )
        .map_err(golden_error)?;
    }
    let error_json = golden_reference::diagnostics_json(
        &golden.input_path,
        diagnostics
            .into_iter()
            .map(GuardDiagnostic::into_json)
            .collect(),
    );
    root.verify(
        &golden.expected_error_path,
        &error_json,
        golden.policy.normalize,
    )
    .map_err(golden_error)
}

fn golden_error(error: reml_runtime_core::snapshot_review::Error) -> TestError {
    let kind = match error.code {
        "golden.missing" => TestErrorKind::SnapshotMissing,
        "golden.mismatch" => TestErrorKind::SnapshotMismatch,
        _ => TestErrorKind::HarnessFailure,
    };
    TestError::new(kind, error.to_string())
}

/// Checks whether the diagnostic code matches the expectation.
fn matches_error_code(expected: &str, diag: &GuardDiagnostic, source_len: usize) -> bool {
    if diagnostic_codes(diag).iter().any(|code| code == expected) {
        return true;
    }
    if expected == "parser.unexpected_eof" && diag.code == "parser.syntax.expected_tokens" {
        return extract_position(diag)
            .map(|(byte, _, _)| byte == source_len)
            .unwrap_or(false);
    }
    false
}

/// Checks whether the diagnostic location matches the expectation.
fn matches_error_position(expect: Option<&AtSpec>, diag: &GuardDiagnostic) -> bool {
    let Some(expect) = expect else { return true };
    let Some((byte, line, col)) = extract_position(diag) else {
        return false;
    };
    match expect {
        AtSpec::Offset(offset) => byte == *offset,
        AtSpec::LineCol {
            line: exp_line,
            col: exp_col,
        } => line == *exp_line && col == *exp_col,
    }
}

/// Checks whether the diagnostic message contains the expected text.
fn matches_error_message(expect: Option<&String>, diag: &GuardDiagnostic) -> bool {
    let Some(expect) = expect else { return true };
    diag.message.contains(expect)
}

/// Extracts location information from diagnostic extensions.
fn extract_position(diag: &GuardDiagnostic) -> Option<(usize, usize, usize)> {
    let position = diag.extensions.get("parser.position")?.as_object()?;
    let byte = position.get("byte")?.as_u64()? as usize;
    let line = position.get("line")?.as_u64()? as usize;
    let column = position.get("column")?.as_u64()? as usize;
    Some((byte, line, column))
}

/// Returns normalized diagnostic code candidates.
fn diagnostic_codes(diag: &GuardDiagnostic) -> Vec<String> {
    let mut codes = vec![diag.code.to_string()];
    for key in ["codes", "diagnostic.codes"] {
        if let Some(value) = diag.extensions.get(key) {
            if let Some(items) = value.as_array() {
                for item in items {
                    if let Some(code) = item.as_str() {
                        codes.push(code.to_string());
                    }
                }
            }
        }
    }
    codes.sort();
    codes.dedup();
    codes
}

/// Gives priority to diagnostics nearest the end of the input.
fn select_preferred_diagnostics(diags: &[GuardDiagnostic]) -> Vec<&GuardDiagnostic> {
    let mut max_byte: Option<usize> = None;
    for diag in diags {
        if let Some((byte, _, _)) = extract_position(diag) {
            max_byte = Some(max_byte.map_or(byte, |current| current.max(byte)));
        }
    }
    if let Some(max_byte) = max_byte {
        diags
            .iter()
            .filter(|diag| {
                extract_position(diag)
                    .map(|(byte, _, _)| byte == max_byte)
                    .unwrap_or(false)
            })
            .collect()
    } else {
        diags.iter().collect()
    }
}

/// Normalizes whitespace in the debug representation.
fn normalize_debug(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Matches patterns that use `...` as a wildcard.
fn matches_pattern(actual: &str, pattern: &str) -> bool {
    if pattern == "..." {
        return true;
    }
    if !pattern.contains("...") {
        return actual == pattern;
    }
    let parts: Vec<&str> = pattern.split("...").collect();
    let mut index = 0usize;
    let mut start = 0usize;

    if !pattern.starts_with("...") {
        if let Some(first) = parts.first() {
            if !actual.starts_with(first) {
                return false;
            }
            index = first.len();
            start = 1;
        }
    }

    let end_anchor = !pattern.ends_with("...");
    let last_index = if end_anchor && parts.len() > start {
        parts.len() - 1
    } else {
        parts.len()
    };

    for part in &parts[start..last_index] {
        if part.is_empty() {
            continue;
        }
        if let Some(found) = actual[index..].find(part) {
            index += found + part.len();
        } else {
            return false;
        }
    }

    if end_anchor {
        if let Some(last) = parts.last() {
            return actual[index..].ends_with(last);
        }
    }
    true
}

/// Converts a matcher to a pattern string.
fn matcher_to_pattern_string<T: Debug>(matcher: &AstMatcher<T>) -> String {
    match matcher {
        AstMatcher::Exact(value) => normalize_debug(&format!("{value:#?}")),
        AstMatcher::Any => "...".to_string(),
        AstMatcher::Pattern(pattern) => normalize_debug(pattern),
        AstMatcher::List(items) => {
            let rendered = items
                .iter()
                .map(matcher_to_pattern_string)
                .collect::<Vec<_>>()
                .join(", ");
            normalize_debug(&format!("[{rendered}]"))
        }
        AstMatcher::Record(fields) => {
            let rendered = fields
                .iter()
                .map(|(key, value)| format!("{key}: {}", matcher_to_pattern_string(value)))
                .collect::<Vec<_>>()
                .join(", ");
            normalize_debug(&format!("...{{...{rendered}...}}..."))
        }
    }
}
