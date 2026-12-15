#![no_main]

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
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

const MAX_INPUT_BYTES: usize = 4096;

#[derive(Default)]
struct Host;

impl CallbackHost for Host {
    fn invoke(
        &mut self,
        _callback: &CallbackRef,
        _value: PlanValue,
    ) -> Result<PlanValue, CallbackError> {
        unreachable!("callback-free fuzz target")
    }
}

fn plan(nodes: Vec<PlanNode>) -> ParserPlan {
    ParserPlan {
        version: PLAN_FORMAT_VERSION,
        root: NodeId(0),
        nodes,
        constants: Vec::new(),
        source_map: Vec::new(),
        declared_limits: None,
        metadata: BTreeMap::new(),
    }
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

fn execution_limits() -> ExecutionLimits {
    ExecutionLimits {
        max_input_bytes: MAX_INPUT_BYTES,
        max_steps: 100_000,
        max_call_depth: 128,
        max_diagnostics: 16,
        max_repeat_items: MAX_INPUT_BYTES,
        max_expected_items: 32,
        max_context_depth: 16,
        max_recovery_scan: MAX_INPUT_BYTES,
        recovery_enabled: true,
        ascii_whitespace_only: false,
        ..Default::default()
    }
}

fn target_name() -> &'static str {
    static TARGET: OnceLock<String> = OnceLock::new();
    TARGET
        .get_or_init(|| std::env::var("REML_FUZZ_TARGET").unwrap_or_default())
        .as_str()
}

fn run_target(data: &[u8]) {
    if data.len() > MAX_INPUT_BYTES {
        return;
    }
    let verify_limits = VerifyLimits::default();
    let limits = execution_limits();
    match target_name() {
        "lexer_spec" => {
            if let Ok(text) = std::str::from_utf8(data) {
                if let Ok(spec) = decode_lexer_spec(text) {
                    let _ = verify_lexer_spec(&spec);
                }
            }
        }
        "plan_wire_decoder_verifier" => {
            if let Ok(candidate) = serde_json::from_slice::<ParserPlan>(data) {
                let _ = verify(&candidate, &verify_limits);
            }
        }
        "text_input" => {
            let text = String::from_utf8_lossy(data);
            let parser = plan(vec![PlanNode::Literal { text: "abc".into() }]);
            let result = execute(&parser, &text, &verify_limits, &limits, &mut Host);
            assert!(result.diagnostics.len() <= limits.max_diagnostics);
        }
        "token_input" => {
            let compiled = CompiledLexer::compile(lexer_spec()).expect("valid lexer seed");
            let output = compiled.tokenize("fuzz", &String::from_utf8_lossy(data));
            let parser = plan(vec![PlanNode::TokenKind { kind: 1 }]);
            let result = execute_tokens(&parser, &output, &verify_limits, &limits, &mut Host);
            assert!(result.diagnostics.len() <= limits.max_diagnostics + 1);
        }
        "stream_lifecycle" => {
            let parser = plan(vec![PlanNode::Literal { text: "abc".into() }]);
            let config = StreamingConfig {
                max_retained_bytes: 128,
                max_chunk_bytes: 64,
                max_backtrack_bytes: 128,
                max_token_bytes: 128,
                max_diagnostics: 16,
            };
            let mut session =
                StreamSession::new(&parser, &verify_limits, &limits, config).expect("valid stream");
            let split = data.first().copied().unwrap_or(0) as usize;
            let payload = data.get(1..).unwrap_or_default();
            let split = split.min(payload.len()).min(64);
            let _ = session.feed(&payload[..split]);
            let remaining = &payload[split..payload.len().min(split + 64)];
            if !remaining.is_empty() {
                let _ = session.feed(remaining);
            }
            if data.get(1).copied().unwrap_or(0) & 1 == 0 {
                let _ = session.cancel();
            } else {
                let _ = session.finish(&mut Host);
            }
        }
        "green_cst_events" => {
            let source: Arc<str> = Arc::from(String::from_utf8_lossy(data).into_owned());
            let start = data.first().copied().unwrap_or(0) as usize;
            let end = data.get(1).copied().unwrap_or(0) as usize;
            let events = [
                GreenEvent::Start {
                    kind: SyntaxKind::ROOT,
                    start,
                    synthetic: false,
                    error: false,
                },
                GreenEvent::Token(GreenToken {
                    kind: SyntaxKind::SOURCE,
                    text: GreenTokenText::Source(ByteSpan { start, end }),
                    span: ByteSpan { start, end },
                    trivia: false,
                    synthetic: false,
                    error: false,
                }),
                GreenEvent::Finish { end },
            ];
            let _ = build_green_tree("fuzz", source, &events, GreenLimits::default());
        }
        other => panic!("unknown REML_FUZZ_TARGET: {other}"),
    }
}

#[no_mangle]
pub extern "C" fn LLVMFuzzerTestOneInput(data: *const u8, size: usize) -> i32 {
    if data.is_null() && size != 0 {
        return 0;
    }
    let bytes = if size == 0 {
        &[]
    } else {
        // SAFETY: libFuzzer guarantees that `data` points to `size` readable bytes
        // for the duration of this callback.
        unsafe { std::slice::from_raw_parts(data, size) }
    };
    run_target(bytes);
    0
}
