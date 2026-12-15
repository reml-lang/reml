use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

use reml_parse_plan::incremental::{CanonicalEdit, EditLimits};
use reml_parse_plan::relative_green::{
    RelativeGreenElement, RelativeGreenNode, RelativeGreenTree, RelativeRedSession,
};
use reml_parse_plan::ByteSpan;
use serde_json::json;

const DEFAULT_LINES: usize = 5_000;
const DEFAULT_EDITS: usize = 500;

fn main() {
    let mut arguments = std::env::args().skip(1);
    let lines = arguments
        .next()
        .map_or(DEFAULT_LINES, |value| value.parse().expect("lines"));
    let edits = arguments
        .next()
        .map_or(DEFAULT_EDITS, |value| value.parse().expect("edits"));
    assert!(lines > 0 && edits > 0);
    let source = (0..lines)
        .map(|index| format!("fn item_{index:04}() = \"value😀\"; // stable\n"))
        .collect::<String>();
    let session = RelativeRedSession::from_lossless_lines("ph4-editor", Arc::from(source));
    let mut incremental_nanos = Vec::with_capacity(edits);
    let mut full_nanos = Vec::with_capacity(edits);
    let mut reused_bytes = Vec::with_capacity(edits);
    let mut reparsed_bytes = Vec::with_capacity(edits);
    let mut differential = 0usize;

    // Exclude warm-up runs from the aggregates.
    for iteration in 0..20 {
        apply_one(&session, iteration, lines, false);
    }

    for iteration in 0..edits {
        let edit = next_edit(&session.source(), iteration + 20, lines);
        let started = Instant::now();
        let outcome = session
            .apply_line_edit(&edit, EditLimits::default(), false)
            .expect("representative edit must use incremental line route");
        incremental_nanos.push(started.elapsed().as_nanos() as u64);
        reused_bytes.push(outcome.reused_bytes as u64);
        reparsed_bytes.push(outcome.reparsed_bytes as u64);

        let current = session.source();
        let started = Instant::now();
        let oracle = RelativeGreenTree::from_lossless_lines("ph4-editor", Arc::clone(&current));
        black_box(&oracle.root.identity);
        full_nanos.push(started.elapsed().as_nanos() as u64);
        let snapshot = session.tree_snapshot();
        if snapshot.root.as_ref() != oracle.root.as_ref()
            || snapshot.render_lossless().ok().as_deref() != Some(current.as_ref())
        {
            differential += 1;
        }
    }

    incremental_nanos.sort_unstable();
    full_nanos.sort_unstable();
    reused_bytes.sort_unstable();
    reparsed_bytes.sort_unstable();
    let snapshot = session.tree_snapshot();
    let node_count = count_nodes(&snapshot.root);
    let max_child_strong_count = snapshot
        .root
        .children
        .iter()
        .filter_map(|child| match child {
            RelativeGreenElement::Node(node) => Some(Arc::strong_count(node)),
            RelativeGreenElement::Token(_) => None,
        })
        .max()
        .unwrap_or(0);
    let p95_incremental = percentile(&incremental_nanos, 95);
    let p99_incremental = percentile(&incremental_nanos, 99);
    let p95_full = percentile(&full_nanos, 95);
    let p99_full = percentile(&full_nanos, 99);

    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "schema": "reml.std.parse.incremental-closeout-sample/1",
            "lines": lines,
            "edits": edits,
            "incremental_routes": edits,
            "fallback_routes": 0,
            "unknown_fallbacks": 0,
            "adoption_ratio": 1.0,
            "observable_differential": differential,
            "incremental_nanos": {
                "median": percentile(&incremental_nanos, 50),
                "p95": p95_incremental,
                "p99": p99_incremental
            },
            "full_nanos": {
                "median": percentile(&full_nanos, 50),
                "p95": p95_full,
                "p99": p99_full
            },
            "ratios": {
                "p95": p95_incremental as f64 / p95_full.max(1) as f64,
                "p99": p99_incremental as f64 / p99_full.max(1) as f64
            },
            "reuse": {
                "median_bytes": percentile(&reused_bytes, 50),
                "minimum_bytes": reused_bytes.first().copied().unwrap_or(0),
                "maximum_reparsed_bytes": reparsed_bytes.last().copied().unwrap_or(0)
            },
            "final": {
                "source_bytes": snapshot.source.len(),
                "node_count": node_count,
                "generation": session.generation(),
                "max_child_strong_count": max_child_strong_count
            },
            "result": if differential == 0 { "pass" } else { "fail" }
        }))
        .unwrap()
    );
}

fn apply_one(session: &RelativeRedSession, iteration: usize, lines: usize, debug: bool) {
    let edit = next_edit(&session.source(), iteration, lines);
    session
        .apply_line_edit(&edit, EditLimits::default(), debug)
        .expect("warm-up edit");
}

fn next_edit(source: &str, iteration: usize, lines: usize) -> CanonicalEdit {
    let item = (iteration.wrapping_mul(7919)) % lines;
    let marker = format!("item_{item:04}");
    let line = source.find(&marker).expect("stable item marker");
    let line_end = source[line..]
        .find('\n')
        .map_or(source.len(), |offset| line + offset);
    let value_tail = source[line..line_end]
        .find("alue")
        .map(|offset| line + offset)
        .expect("stable value marker");
    let value = value_tail - 1;
    match iteration % 10 {
        0..=5 => CanonicalEdit {
            range: ByteSpan {
                start: value,
                end: value + 1,
            },
            replacement: if source.as_bytes()[value] == b'v' {
                "V"
            } else {
                "v"
            }
            .into(),
        },
        6 => CanonicalEdit {
            range: ByteSpan {
                start: line_end,
                end: line_end,
            },
            replacement: "x".into(),
        },
        7 => {
            if let Some(space) = source[line..line_end]
                .find(" //")
                .map(|offset| line + offset)
            {
                CanonicalEdit {
                    range: ByteSpan {
                        start: space,
                        end: space + 1,
                    },
                    replacement: String::new(),
                }
            } else {
                let comment = source[line..]
                    .find("//")
                    .map(|offset| line + offset)
                    .expect("stable comment");
                CanonicalEdit {
                    range: ByteSpan {
                        start: comment,
                        end: comment,
                    },
                    replacement: " ".into(),
                }
            }
        }
        8 => {
            if let Some(emoji) = source[line..line_end]
                .find('😀')
                .map(|offset| line + offset)
            {
                CanonicalEdit {
                    range: ByteSpan {
                        start: emoji,
                        end: emoji + '😀'.len_utf8(),
                    },
                    replacement: "日本".into(),
                }
            } else {
                let japanese = source[line..line_end]
                    .find("日本")
                    .map(|offset| line + offset)
                    .expect("stable unicode payload");
                CanonicalEdit {
                    range: ByteSpan {
                        start: japanese,
                        end: japanese + "日本".len(),
                    },
                    replacement: "😀".into(),
                }
            }
        }
        _ => {
            let comment = source[line..]
                .find("//")
                .map(|offset| line + offset)
                .expect("stable comment");
            if comment > 0 && source.as_bytes()[comment - 1] == b'\n' {
                CanonicalEdit {
                    range: ByteSpan {
                        start: comment - 1,
                        end: comment,
                    },
                    replacement: " ".into(),
                }
            } else {
                CanonicalEdit {
                    range: ByteSpan {
                        start: comment,
                        end: comment,
                    },
                    replacement: "\n".into(),
                }
            }
        }
    }
}

fn percentile(values: &[u64], percentile: usize) -> u64 {
    let index = ((values.len() - 1) * percentile) / 100;
    values[index]
}

fn count_nodes(node: &RelativeGreenNode) -> usize {
    1 + node
        .children
        .iter()
        .filter_map(|child| match child {
            RelativeGreenElement::Node(node) => Some(count_nodes(node)),
            RelativeGreenElement::Token(_) => None,
        })
        .sum::<usize>()
}
