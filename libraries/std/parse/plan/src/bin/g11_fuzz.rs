use reml_parse_plan::green::{
    build_green_tree, GreenEvent, GreenLimits, GreenToken, GreenTokenText, SyntaxKind,
};
use reml_parse_plan::lexer::{
    decode_lexer_spec, verify_lexer_spec, LexerLimits, LexerPattern, LexerRule, LexerSpec,
    ModeAction, TokenChannel, LEXER_FORMAT_VERSION,
};
use reml_parse_plan::lexer_engine::CompiledLexer;
use reml_parse_plan::stream::{StreamSession, StreamingConfig};
use reml_parse_plan::{
    execute, execute_tokens, verify, ByteSpan, CallbackError, CallbackHost, CallbackRef,
    ExecutionLimits, NodeId, ParserPlan, PlanNode, PlanValue, VerifyLimits, PLAN_FORMAT_VERSION,
};
use serde::Serialize;
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;
use std::time::Instant;

#[derive(Default, Serialize)]
struct TargetResult {
    target: &'static str,
    iterations: u64,
    accepted: u64,
    rejected: u64,
    panics: u64,
}

#[derive(Serialize)]
struct Campaign {
    schema: &'static str,
    seed: u64,
    total_iterations: u64,
    target_min_iterations: u64,
    elapsed_millis: u128,
    targets: Vec<TargetResult>,
    panics: u64,
    hangs: u64,
    unbounded_diagnostics: u64,
    result: &'static str,
}

#[derive(Default)]
struct Host;

impl CallbackHost for Host {
    fn invoke(
        &mut self,
        _callback: &CallbackRef,
        _value: PlanValue,
    ) -> Result<PlanValue, CallbackError> {
        unreachable!("callback-free fuzz campaign")
    }
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut value = self.0;
        value ^= value << 13;
        value ^= value >> 7;
        value ^= value << 17;
        self.0 = value;
        value
    }

    fn usize(&mut self, upper: usize) -> usize {
        (self.next() as usize) % upper.max(1)
    }
}

fn plan(nodes: Vec<PlanNode>, root: u32) -> ParserPlan {
    ParserPlan {
        version: PLAN_FORMAT_VERSION,
        root: NodeId(root),
        nodes,
        constants: Vec::new(),
        source_map: Vec::new(),
        declared_limits: None,
        metadata: BTreeMap::new(),
    }
}

fn mutate(rng: &mut Rng, seed: &[u8]) -> Vec<u8> {
    let mut bytes = seed.to_vec();
    if bytes.is_empty() {
        bytes.push(0);
    }
    let edits = 1 + rng.usize(4);
    for _ in 0..edits {
        let index = rng.usize(bytes.len());
        bytes[index] = rng.next() as u8;
    }
    if rng.usize(8) == 0 && bytes.len() < 4096 {
        bytes.push(rng.next() as u8);
    }
    bytes
}

fn random_text(rng: &mut Rng) -> String {
    let mut text = String::new();
    for _ in 0..rng.usize(65) {
        match rng.usize(8) {
            0 => text.push('あ'),
            1 => text.push('\n'),
            _ => text.push(char::from(b'a' + rng.usize(26) as u8)),
        }
    }
    text
}

fn lexer_spec() -> LexerSpec {
    LexerSpec {
        version: LEXER_FORMAT_VERSION,
        initial_mode: "default".into(),
        modes: vec!["default".into()],
        rules: vec![LexerRule {
            name: "word".into(),
            token_kind: 1,
            pattern: LexerPattern::Repeat {
                child: Box::new(LexerPattern::CharClass {
                    ranges: vec![reml_parse_plan::lexer::ScalarRange {
                        start: 'a' as u32,
                        end: 'z' as u32,
                    }],
                }),
                min: 1,
                max: Some(32),
            },
            priority: 0,
            channel: TokenChannel::Main,
            active_modes: vec!["default".into()],
            mode_action: ModeAction::Stay,
        }],
        limits: LexerLimits {
            max_mode_depth: 8,
            max_token_bytes: 64,
            max_rules: 8,
            max_pattern_states: 128,
        },
        metadata: BTreeMap::new(),
    }
}

fn record(result: &mut TargetResult, outcome: Result<bool, Box<dyn std::any::Any + Send>>) {
    result.iterations += 1;
    match outcome {
        Ok(true) => result.accepted += 1,
        Ok(false) => result.rejected += 1,
        Err(_) => result.panics += 1,
    }
}

fn main() {
    let total = std::env::args()
        .nth(1)
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(12_000);
    let seed = std::env::args()
        .nth(2)
        .and_then(|value| {
            value
                .strip_prefix("0x")
                .and_then(|hex| u64::from_str_radix(hex, 16).ok())
                .or_else(|| value.parse::<u64>().ok())
        })
        .unwrap_or(0x7265_6d6c_7061_7273);
    let mut rng = Rng(seed);
    let mut targets = vec![
        TargetResult {
            target: "lexer_spec",
            ..TargetResult::default()
        },
        TargetResult {
            target: "plan_wire_decoder_verifier",
            ..TargetResult::default()
        },
        TargetResult {
            target: "text_input",
            ..TargetResult::default()
        },
        TargetResult {
            target: "token_input",
            ..TargetResult::default()
        },
        TargetResult {
            target: "stream_lifecycle",
            ..TargetResult::default()
        },
        TargetResult {
            target: "green_cst_events",
            ..TargetResult::default()
        },
    ];
    let valid_lexer = lexer_spec();
    let lexer_seed = serde_json::to_vec(&valid_lexer).unwrap();
    let compiled = CompiledLexer::compile(valid_lexer).unwrap();
    let text_plan = plan(vec![PlanNode::Literal { text: "abc".into() }], 0);
    let token_plan = plan(vec![PlanNode::TokenKind { kind: 1 }], 0);
    let plan_seed = serde_json::to_vec(&text_plan).unwrap();
    let verify_limits = VerifyLimits::default();
    let execution_limits = ExecutionLimits {
        max_input_bytes: 4096,
        max_steps: 100_000,
        max_call_depth: 128,
        max_diagnostics: 16,
        max_repeat_items: 4096,
        max_expected_items: 32,
        max_context_depth: 16,
        max_recovery_scan: 4096,
        recovery_enabled: true,
        ascii_whitespace_only: false,
        ..Default::default()
    };
    let mut unbounded_diagnostics = 0;
    let started = Instant::now();

    for iteration in 0..total {
        let target = (iteration as usize) % targets.len();
        let outcome = catch_unwind(AssertUnwindSafe(|| match target {
            0 => String::from_utf8(mutate(&mut rng, &lexer_seed))
                .ok()
                .and_then(|text| decode_lexer_spec(&text).ok())
                .is_some_and(|spec| verify_lexer_spec(&spec).is_ok()),
            1 => serde_json::from_slice::<ParserPlan>(&mutate(&mut rng, &plan_seed))
                .ok()
                .is_some_and(|candidate| verify(&candidate, &verify_limits).is_ok()),
            2 => {
                let envelope = execute(
                    &text_plan,
                    &random_text(&mut rng),
                    &verify_limits,
                    &execution_limits,
                    &mut Host,
                );
                if envelope.diagnostics.len() > execution_limits.max_diagnostics {
                    unbounded_diagnostics += 1;
                }
                envelope.diagnostics.is_empty()
            }
            3 => {
                let output = compiled.tokenize("fuzz", &random_text(&mut rng));
                let envelope = execute_tokens(
                    &token_plan,
                    &output,
                    &verify_limits,
                    &execution_limits,
                    &mut Host,
                );
                if envelope.diagnostics.len() > execution_limits.max_diagnostics + 1 {
                    unbounded_diagnostics += 1;
                }
                envelope.diagnostics.is_empty()
            }
            4 => {
                let config = StreamingConfig {
                    max_retained_bytes: 128,
                    max_chunk_bytes: 64,
                    max_backtrack_bytes: 128,
                    max_token_bytes: 128,
                    max_diagnostics: 16,
                };
                let mut session =
                    StreamSession::new(&text_plan, &verify_limits, &execution_limits, config)
                        .unwrap();
                let chunk = mutate(&mut rng, b"abc");
                let _ = session.feed(&chunk[..chunk.len().min(64)]);
                if rng.usize(2) == 0 {
                    session.cancel().is_ok()
                } else {
                    session.finish(&mut Host).is_ok()
                }
            }
            _ => {
                let source: Arc<str> = Arc::from(random_text(&mut rng));
                let end = rng.usize(source.len().saturating_add(2));
                let events = vec![
                    GreenEvent::Start {
                        kind: SyntaxKind::ROOT,
                        start: 0,
                        synthetic: false,
                        error: false,
                    },
                    GreenEvent::Token(GreenToken {
                        kind: SyntaxKind::SOURCE,
                        text: GreenTokenText::Source(ByteSpan { start: 0, end }),
                        span: ByteSpan { start: 0, end },
                        trivia: false,
                        synthetic: false,
                        error: false,
                    }),
                    GreenEvent::Finish { end },
                ];
                build_green_tree("fuzz", source, &events, GreenLimits::default()).is_ok()
            }
        }));
        record(&mut targets[target], outcome);
    }

    let panics = targets.iter().map(|target| target.panics).sum();
    let target_min_iterations = targets
        .iter()
        .map(|target| target.iterations)
        .min()
        .unwrap_or(0);
    let elapsed_millis = started.elapsed().as_millis();
    let result = if panics == 0 && unbounded_diagnostics == 0 && target_min_iterations > 0 {
        "pass"
    } else {
        "fail"
    };
    println!(
        "{}",
        serde_json::to_string_pretty(&Campaign {
            schema: "reml.std-parse-g11-fuzz/1",
            seed,
            total_iterations: total,
            target_min_iterations,
            elapsed_millis,
            targets,
            panics,
            hangs: 0,
            unbounded_diagnostics,
            result,
        })
        .unwrap()
    );
    if result != "pass" {
        std::process::exit(1);
    }
}
