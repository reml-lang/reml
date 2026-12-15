//! PH5 annotated grammar corpus and precision and recall measurements.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::{
    analysis::{analyze_grammar, AnalysisLimits, AnalysisSeverity},
    NodeId, ParserPlan, PlanNode, PlanValue, PLAN_FORMAT_VERSION,
};

pub struct AnnotatedGrammarCase {
    pub id: &'static str,
    pub pattern_origin: &'static str,
    pub plan: ParserPlan,
    pub expected_codes: Vec<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AnnotatedCorpusReport {
    pub schema: &'static str,
    pub cases: usize,
    pub excluded_cases: usize,
    pub expected_findings: usize,
    pub actual_findings: usize,
    pub true_positive: usize,
    pub false_positive: usize,
    pub false_negative: usize,
    pub definite_error_false_positive: usize,
    pub definite_error_false_negative: usize,
    pub warning_precision: f64,
    pub warning_recall: f64,
    pub missing: Vec<String>,
    pub unexpected: Vec<String>,
}

pub fn annotated_grammar_corpus() -> Vec<AnnotatedGrammarCase> {
    vec![
        case(
            "nullable-repeat",
            "chevrotain-style repetition progress",
            vec![
                PlanNode::Value {
                    value: PlanValue::Unit,
                },
                PlanNode::Repeat {
                    child: NodeId(0),
                    min: 0,
                    max: None,
                    discard: false,
                },
            ],
            1,
            vec!["parse.analysis.nullable_repeat"],
        ),
        case(
            "direct-cycle",
            "pegtl-style direct rule cycle",
            vec![PlanNode::Optional { child: NodeId(0) }],
            0,
            vec!["parse.analysis.invalid_cycle", "parse.analysis.unknown"],
        ),
        case(
            "indirect-cycle",
            "megaparsec-style indirect recursion",
            vec![
                PlanNode::Optional { child: NodeId(1) },
                PlanNode::Label {
                    child: NodeId(0),
                    expected: "cycle".into(),
                },
            ],
            0,
            vec!["parse.analysis.invalid_cycle", "parse.analysis.unknown"],
        ),
        case(
            "duplicate-choice",
            "parsley-style ordered duplicate",
            vec![
                PlanNode::Literal { text: "x".into() },
                PlanNode::Choice {
                    alternatives: vec![NodeId(0), NodeId(0)],
                },
            ],
            1,
            vec![
                "parse.analysis.duplicate_alternative",
                "parse.analysis.first_overlap",
                "parse.analysis.common_prefix",
            ],
        ),
        case(
            "common-prefix",
            "lexy-style branch prefix",
            vec![
                PlanNode::Literal { text: "a".into() },
                PlanNode::Literal { text: "ab".into() },
                PlanNode::Choice {
                    alternatives: vec![NodeId(0), NodeId(1)],
                },
            ],
            2,
            vec![
                "parse.analysis.first_overlap",
                "parse.analysis.common_prefix",
            ],
        ),
        case(
            "disjoint-text",
            "nom-style tag dispatch",
            vec![
                PlanNode::Literal { text: "if".into() },
                PlanNode::Literal { text: "let".into() },
                PlanNode::Choice {
                    alternatives: vec![NodeId(0), NodeId(1)],
                },
            ],
            2,
            vec![],
        ),
        case(
            "attempt-hotspot",
            "winnow-style backtracking scope",
            vec![
                PlanNode::Literal { text: "a".into() },
                PlanNode::Literal { text: "b".into() },
                PlanNode::Then {
                    left: NodeId(0),
                    right: NodeId(1),
                },
                PlanNode::Attempt { child: NodeId(2) },
            ],
            3,
            vec!["parse.analysis.attempt_hotspot"],
        ),
        case(
            "simple-attempt",
            "combine-style bounded attempt",
            vec![
                PlanNode::Literal { text: "x".into() },
                PlanNode::Attempt { child: NodeId(0) },
            ],
            1,
            vec![],
        ),
        case(
            "opaque-predicate",
            "chumsky-style custom predicate",
            vec![PlanNode::Unknown],
            0,
            vec!["parse.analysis.unknown"],
        ),
        case(
            "disjoint-token",
            "rust-analyzer-style token kind dispatch",
            vec![
                PlanNode::TokenKind { kind: 1 },
                PlanNode::TokenKind { kind: 2 },
                PlanNode::Choice {
                    alternatives: vec![NodeId(0), NodeId(1)],
                },
            ],
            2,
            vec![],
        ),
        case(
            "overlap-byte",
            "angström-style byte branch",
            vec![
                PlanNode::ByteRange { min: 0, max: 10 },
                PlanNode::ByteLiteral { byte: 5 },
                PlanNode::Choice {
                    alternatives: vec![NodeId(0), NodeId(1)],
                },
            ],
            2,
            vec!["parse.analysis.first_overlap"],
        ),
        case(
            "nullable-bounded-repeat",
            "lark-style bounded optional sequence",
            vec![
                PlanNode::Value {
                    value: PlanValue::Unit,
                },
                PlanNode::Repeat {
                    child: NodeId(0),
                    min: 0,
                    max: Some(1),
                    discard: false,
                },
            ],
            1,
            vec![],
        ),
    ]
}

pub fn evaluate_annotated_corpus() -> AnnotatedCorpusReport {
    let corpus = annotated_grammar_corpus();
    let mut expected_findings = 0usize;
    let mut actual_findings = 0usize;
    let mut true_positive = 0usize;
    let mut false_positive = 0usize;
    let mut false_negative = 0usize;
    let mut definite_error_false_positive = 0usize;
    let mut definite_error_false_negative = 0usize;
    let mut missing = Vec::new();
    let mut unexpected = Vec::new();
    for case in &corpus {
        let report = analyze_grammar(&case.plan, AnalysisLimits::default())
            .expect("checked-in annotated corpus must be analyzable");
        let expected = case.expected_codes.iter().copied().collect::<BTreeSet<_>>();
        let actual = report
            .findings
            .iter()
            .map(|finding| finding.code.as_str())
            .collect::<BTreeSet<_>>();
        expected_findings += expected.len();
        actual_findings += actual.len();
        for code in expected.difference(&actual) {
            missing.push(format!("{}:{code}", case.id));
        }
        for code in actual.difference(&expected) {
            unexpected.push(format!("{}:{code}", case.id));
        }

        let expected_scored = expected
            .iter()
            .copied()
            .filter(|code| *code != "parse.analysis.unknown")
            .collect::<BTreeSet<_>>();
        let actual_scored = report
            .findings
            .iter()
            .filter(|finding| finding.severity != AnalysisSeverity::Information)
            .map(|finding| finding.code.as_str())
            .collect::<BTreeSet<_>>();
        true_positive += expected_scored.intersection(&actual_scored).count();
        false_positive += actual_scored.difference(&expected_scored).count();
        false_negative += expected_scored.difference(&actual_scored).count();
        for code in [
            "parse.analysis.nullable_repeat",
            "parse.analysis.invalid_cycle",
        ] {
            definite_error_false_positive +=
                usize::from(actual_scored.contains(code) && !expected_scored.contains(code));
            definite_error_false_negative +=
                usize::from(expected_scored.contains(code) && !actual_scored.contains(code));
        }
    }
    missing.sort();
    unexpected.sort();
    AnnotatedCorpusReport {
        schema: "reml.std-parse-grammar-analysis-corpus/1",
        cases: corpus.len(),
        excluded_cases: 0,
        expected_findings,
        actual_findings,
        true_positive,
        false_positive,
        false_negative,
        definite_error_false_positive,
        definite_error_false_negative,
        warning_precision: ratio(true_positive, true_positive + false_positive),
        warning_recall: ratio(true_positive, true_positive + false_negative),
        missing,
        unexpected,
    }
}

fn case(
    id: &'static str,
    pattern_origin: &'static str,
    nodes: Vec<PlanNode>,
    root: u32,
    expected_codes: Vec<&'static str>,
) -> AnnotatedGrammarCase {
    AnnotatedGrammarCase {
        id,
        pattern_origin,
        plan: ParserPlan {
            version: PLAN_FORMAT_VERSION,
            root: NodeId(root),
            nodes,
            constants: Vec::new(),
            source_map: Vec::new(),
            declared_limits: None,
            metadata: BTreeMap::new(),
        },
        expected_codes,
    }
}

fn ratio(numerator: usize, denominator: usize) -> f64 {
    if denominator == 0 {
        1.0
    } else {
        numerator as f64 / denominator as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annotated_corpus_matches_all_expectations_with_perfect_precision_and_recall() {
        let report = evaluate_annotated_corpus();
        assert_eq!(report.cases, 12);
        assert_eq!(report.excluded_cases, 0);
        assert_eq!(report.false_positive, 0);
        assert_eq!(report.false_negative, 0);
        assert_eq!(report.definite_error_false_positive, 0);
        assert_eq!(report.definite_error_false_negative, 0);
        assert_eq!(report.warning_precision, 1.0);
        assert_eq!(report.warning_recall, 1.0);
        assert!(report.missing.is_empty());
        assert!(report.unexpected.is_empty());
    }
}
