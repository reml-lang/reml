use crate::*;

fn before_eval_inner<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    node: NodeId,
    start: usize,
    depth: usize,
) -> Reply {
    if let Err(reply) = evaluator.step(start, depth) {
        return reply;
    }
    let Some(index) = node.index() else {
        return evaluator.resource("parse.plan.node_out_of_bounds", start);
    };
    if evaluator.observation_active {
        observe_trace(
            node,
            evaluator.plan.nodes[index].operation_name(),
            start,
            depth,
        );
    }
    match &evaluator.plan.nodes[index] {
        PlanNode::RuleRef { rule } => evaluator.eval_rule_ref(rule, start, depth),
        PlanNode::Literal { text } => evaluator.eval_text_literal(text, start),
        PlanNode::NestedDelimited { open, close } => {
            evaluator.eval_nested_delimited(open, close, start)
        }
        PlanNode::Identifier => evaluator.eval_identifier(start),
        PlanNode::LineComment { prefix } => evaluator.eval_line_comment(prefix, start),
        PlanNode::BlockComment { open, close } => {
            evaluator.eval_block_comment(open, close, start)
        }
        PlanNode::CaseInsensitiveLiteral { text } => {
            evaluator.eval_case_insensitive_literal(text, start)
        }
        PlanNode::ByteAny => evaluator.eval_byte_range(0, u8::MAX, "byte", start),
        PlanNode::ByteLiteral { byte } => {
            evaluator.eval_byte_range(*byte, *byte, format!("byte 0x{byte:02x}"), start)
        }
        PlanNode::ByteRange { min, max } => {
            evaluator.eval_byte_range(*min, *max, format!("byte 0x{min:02x}..0x{max:02x}"), start)
        }
        PlanNode::TakeBytes { length } => evaluator.eval_take_bytes(*length, start),
        PlanNode::Unsigned { width, endian } => evaluator.eval_unsigned(*width, *endian, start),
        PlanNode::Signed { width, endian } => evaluator.eval_signed(*width, *endian, start),
        PlanNode::UnsignedWide { width, endian } => {
            evaluator.eval_unsigned_wide(*width, *endian, start)
        }
        PlanNode::BitFields {
            widths,
            order,
            require_zero_padding,
        } => evaluator.eval_bit_fields(widths, *order, *require_zero_padding, start),
        PlanNode::BitPattern {
            bytes,
            width,
            order,
        } => evaluator.eval_bit_pattern(bytes, *width, *order, start),
        PlanNode::Varint { max_bytes, output } => evaluator.eval_varint(*max_bytes, *output, start),
        PlanNode::ZigZag { max_bytes } => evaluator.eval_zig_zag(*max_bytes, start),
        PlanNode::Magic { bytes } => evaluator.eval_magic(bytes, start),
        PlanNode::Crc32 {
            payload_length,
            endian,
        } => evaluator.eval_crc32(*payload_length, *endian, start),
        PlanNode::RemainingBytes => evaluator.eval_remaining_bytes(start),
        PlanNode::LengthPrefixed {
            prefix_width,
            endian,
            max_length,
            child,
        } => evaluator.eval_length_prefixed(
            *prefix_width,
            *endian,
            *max_length,
            *child,
            start,
            depth,
        ),
        PlanNode::Integer { radix, output } => evaluator.eval_integer(*radix, *output, start),
        PlanNode::Float => evaluator.eval_float(start),
        PlanNode::IntegerAuto => evaluator.eval_integer_auto(start),
        PlanNode::StringLiteral { kind } => evaluator.eval_string_literal(kind, start),
        PlanNode::CharLiteral => evaluator.eval_char_literal(start),
        PlanNode::Item => evaluator.eval_item(start),
        PlanNode::CharSet { chars, negated } => evaluator.eval_char_set(chars, *negated, start),
        PlanNode::Satisfy { callback, expected } => {
            evaluator.eval_satisfy(callback, expected, start)
        }
        PlanNode::TokenAny => evaluator.eval_token_any(start),
        PlanNode::TokenKind { kind } => evaluator.eval_token_kind(*kind, start),
        PlanNode::TokenLexeme { text } => evaluator.eval_token_lexeme(text, start),
        PlanNode::TokenViewAny => evaluator.eval_token_view_any(start),
        PlanNode::TokenViewKind { kind } => evaluator.eval_token_view_kind(*kind, start),
        PlanNode::TokenViewLexeme { text } => evaluator.eval_token_view_lexeme(text, start),
        PlanNode::TokenDecode { child, callback } => {
            evaluator.eval_token_decode(*child, callback, start, depth)
        }
        PlanNode::TokenPosition => evaluator.eval_token_position(start),
        PlanNode::Boundary { kind } => evaluator.eval_text_boundary(*kind, start),
        PlanNode::LineEnding => evaluator.eval_line_ending(start),
        PlanNode::Column => evaluator.eval_column(start),
        PlanNode::Indent { column, relation } => evaluator.eval_indent(*column, *relation, start),
        PlanNode::Layout { profile } => evaluator.configure_layout(profile, start),
        PlanNode::LayoutToken { profile, token } => {
            evaluator.eval_layout_token(profile, token, start)
        }
        PlanNode::Peek => evaluator.eval_peek(start),
        PlanNode::Whitespace { class, min } => evaluator.eval_whitespace(*class, *min, start),
        PlanNode::TakeText { bytes } => evaluator.eval_take_text(*bytes, start),
        PlanNode::TakeCodepoints { count } => evaluator.eval_take_codepoints(*count, start),
        PlanNode::TakeWhile { callback, min } => evaluator.eval_take_while(callback, *min, start),
        PlanNode::Till { end } => evaluator.eval_till(*end, start, depth),
        PlanNode::SyncTo { sync } => evaluator.eval_sync_to(*sync, start, depth),
        PlanNode::Grapheme => evaluator.eval_grapheme(start),
        PlanNode::UnicodeClass { value, ranges, .. } => {
            evaluator.eval_unicode_class(value, ranges, start)
        }
        PlanNode::ForbidBidiControls => evaluator.eval_forbid_bidi_controls(start),
        PlanNode::Position => evaluator.eval_position(start),
        PlanNode::Value { value } => Reply::success(value.clone(), start, start),
        PlanNode::Fail { diagnostic } => Reply::failure(diagnostic.as_ref().clone(), start, start),
        PlanNode::Constant { index } => Reply::success(
            evaluator.plan.constants[*index as usize].clone(),
            start,
            start,
        ),
        PlanNode::Then { left, right } => evaluator.eval_then(*left, *right, start, depth),
        PlanNode::SkipLeft { left, right } => evaluator.eval_skip_left(*left, *right, start, depth),
        PlanNode::SkipRight { left, right } => {
            evaluator.eval_skip_right(*left, *right, start, depth)
        }
        PlanNode::Choice { alternatives } => evaluator.eval_choice(alternatives, start, depth),
        PlanNode::Attempt { child } => evaluator.eval_attempt(*child, start, depth),
        PlanNode::Optional { child } => evaluator.eval_optional(*child, start, depth),
        PlanNode::Lookahead { child } => evaluator.eval_lookahead(*child, start, depth),
        PlanNode::NotFollowedBy { child, expected } => {
            evaluator.eval_not_followed_by(*child, expected, start, depth)
        }
        PlanNode::Commit => backtracking::committed(start),
        PlanNode::Cut { child } => evaluator.eval_cut(*child, start, depth),
        PlanNode::Label { child, expected } => {
            evaluator.eval_label(node, *child, expected, start, depth)
        }
        PlanNode::Context { child, name } => evaluator.eval_context(*child, name, start, depth),
        PlanNode::Map { child, callback } => evaluator.eval_map(*child, callback, start, depth),
        PlanNode::Repeat {
            child,
            min,
            max,
            discard,
        } => evaluator.eval_repeat(*child, *min, *max, *discard, start, depth),
        PlanNode::ManyTill { item, end } => evaluator.eval_many_till(*item, *end, start, depth),
        PlanNode::Chain {
            term,
            operator,
            associativity,
        } => evaluator.eval_chain(*term, *operator, *associativity, start, depth),
        PlanNode::UnaryOperators {
            term,
            prefix,
            postfix,
        } => evaluator.eval_unary_operators(*term, *prefix, *postfix, start, depth),
        PlanNode::TernaryOperators {
            term,
            head,
            branches,
        } => evaluator.eval_ternary_operators(node, *term, *head, branches, start, depth),
        PlanNode::Separated {
            item,
            separator,
            min,
            allow_trailing,
        } => evaluator.eval_separated(*item, *separator, *min, *allow_trailing, start, depth),
        PlanNode::RecoverDefault {
            child,
            until,
            value,
            context,
            strategy,
        } => {
            if evaluator.limits.recovery_enabled {
                evaluator.eval_recover(
                    *child,
                    RecoverySpec {
                        until: *until,
                        value,
                        context,
                        strategy,
                    },
                    start,
                    depth,
                )
            } else {
                evaluator.eval(*child, start, depth + 1)
            }
        }
        PlanNode::RecoverBlock {
            child,
            open,
            close,
            value,
            context,
        } => {
            if evaluator.limits.recovery_enabled {
                evaluator.eval_recover_block(*child, *open, *close, value, context, start, depth)
            } else {
                evaluator.eval(*child, start, depth + 1)
            }
        }
        PlanNode::Eof => evaluator.eval_eof(start),
        PlanNode::Unknown => evaluator.resource("parse.plan.unknown_operation", start),
    }
}
#[derive(Default)]
struct ScanHost {
    calls: Vec<(CallbackRef, PlanValue)>,
    outcome: u8,
}
impl CallbackHost for ScanHost {
    fn invoke(
        &mut self,
        callback: &CallbackRef,
        value: PlanValue,
    ) -> Result<PlanValue, CallbackError> {
        self.calls.push((callback.clone(), value.clone()));
        match self.outcome {
            0 => Ok(PlanValue::Bool(true)),
            1 => Ok(PlanValue::Bool(false)),
            2 => Ok(PlanValue::Int(42)),
            _ => Err(CallbackError {
                code: "fixture.scan".into(),
                message: "走査を拒否".into(),
            }),
        }
    }
}

struct DispatchTrial<'a> {
    nodes: &'a [PlanNode],
    child: NodeId,

    callbacks: u64,
    start: usize,
    mode: u8,
    outcome: u8,
    max_steps: u64,
    max_depth: usize,
    max_items: usize,
    repeated: u64,
    observation: bool,
    recovery: bool,
    rollback: bool,
}

fn run_dispatch(input: &str, trial: &DispatchTrial<'_>, legacy: bool) -> serde_json::Value {
    let start = trial.start;
    let mode = trial.mode;
    use lexer::{
        LexerLimits, LexerPattern, LexerRule, LexerSpec, ModeAction, TokenChannel,
        LEXER_FORMAT_VERSION,
    };
    let lexer = lexer_engine::CompiledLexer::compile(LexerSpec {
        version: LEXER_FORMAT_VERSION,
        initial_mode: "default".into(),
        modes: vec!["default".into()],
        rules: ["a", "雪", "(", ")", "?"]
            .into_iter()
            .enumerate()
            .map(|(kind, text)| LexerRule {
                name: format!("fixture{kind}"),
                token_kind: kind as u32 + 1,
                pattern: LexerPattern::Literal { text: text.into() },
                priority: 1,
                channel: TokenChannel::Main,
                active_modes: vec!["default".into()],
                mode_action: ModeAction::Stay,
            })
            .collect(),
        limits: LexerLimits::default(),
        metadata: Default::default(),
    })
    .unwrap();
    let tokens = lexer.tokenize("文字fixture", input);
    let plan = ParserPlan {
        version: PLAN_FORMAT_VERSION,
        root: NodeId(0),
        nodes: trial.nodes.to_vec(),
        constants: vec![],
        source_map: vec![],
        declared_limits: None,
        metadata: Default::default(),
    };
    let limits = ExecutionLimits {
        max_repeat_items: trial.max_items,
        max_diagnostics: 3,
        max_recovery_scan: 20,
        max_context_depth: 4,
        recovery_enabled: trial.recovery,
        max_steps: trial.max_steps,
        max_call_depth: trial.max_depth,
        ..ExecutionLimits::default()
    };
    let mut host = ScanHost {
        outcome: trial.outcome,
        ..ScanHost::default()
    };
    let mut evaluator = Evaluator {
        plan: &plan,
        rule_plan: None,
        input: match mode {
            0 => ExecutionInput::Text(input),
            1 => ExecutionInput::Bytes(input.as_bytes()),
            _ => ExecutionInput::tokens(&tokens),
        },
        limits: &limits,
        host: &mut host,
        metrics: ExecutionMetrics {
            steps: 0,
            callback_count: trial.callbacks,
            repeat_item_count: trial.repeated,
            ..ExecutionMetrics::default()
        },
        cursor_limit: None,
        layout: LayoutRuntimeState::default(),
        layout_rollback_required: trial.rollback,
        observation_active: trial.observation,
    };
    let previous = ACTIVE_OBSERVATION.with(|cell| {
        cell.replace(if trial.observation {
            Some(ObservationCollector {
                config: ObservationConfig {
                    trace: true,
                    rule_timing: false,
                    max_trace_events: 5,
                },
                trace: Vec::new(),
                dropped_trace_events: 0,
                rule_timings: BTreeMap::new(),
            })
        } else {
            None
        })
    });
    let reply = if legacy {
        before_eval_inner(&mut evaluator, trial.child, start, 0)
    } else {
        evaluator.eval_inner(trial.child, start, 0)
    };
    let observation = ACTIVE_OBSERVATION.with(|cell| {
        let current = cell.replace(previous);
        current.map(|current| (current.trace, current.dropped_trace_events))
    });
    let shared = trial.nodes.iter().find_map(|node| match node {
        PlanNode::Value {
            value: PlanValue::Text(value),
        } => Some(value),
        _ => None,
    });
    let text_sharing = shared.map(|shared| match &reply.value {
        Some(PlanValue::Tuple(values)) => values
            .iter()
            .filter_map(|value| match value {
                PlanValue::Text(value) => Some(Arc::ptr_eq(shared, value)),
                _ => None,
            })
            .collect::<Vec<_>>(),
        Some(PlanValue::Text(value)) => vec![Arc::ptr_eq(shared, value)],
        _ => vec![],
    });
    serde_json::json!([
        reply.value,
        reply.offset,
        reply.consumed,
        reply.committed,
        reply.recovered,
        reply.callback_failed,
        reply.resource_limited,
        reply.diagnostics,
        evaluator.metrics,
        evaluator.host.calls,
        format!("{:?}", evaluator.layout),
        evaluator.layout_rollback_required,
        observation,
        text_sharing
    ])
}

fn append_child(nodes: &mut Vec<PlanNode>, family: u8, shared: &Arc<str>) -> NodeId {
    let id = NodeId(nodes.len() as u32);
    let callback = CallbackRef::Named {
        symbol: "fixture.sequence".into(),
        input: ValueKind::Char,
        output: ValueKind::Bool,
    };
    match family {
        0 => nodes.push(PlanNode::Item),
        1 => nodes.push(PlanNode::Value {
            value: PlanValue::Text(shared.clone()),
        }),
        2 => nodes.push(PlanNode::Literal { text: "a".into() }),
        3 => nodes.push(PlanNode::TokenLexeme { text: "a".into() }),
        4 => nodes.push(PlanNode::ByteLiteral { byte: b'a' }),
        5 => nodes.push(PlanNode::Satisfy {
            callback,
            expected: "predicate".into(),
        }),
        6 => {
            nodes.push(PlanNode::Cut {
                child: NodeId(id.0 + 1),
            });
            nodes.push(PlanNode::Literal { text: "x".into() });
        }
        7 => {
            nodes.push(PlanNode::RecoverDefault {
                child: NodeId(id.0 + 1),
                until: NodeId(id.0 + 2),
                value: PlanValue::Text(shared.clone()),
                context: vec!["sequence recovery".into()],
                strategy: RecoveryStrategy::Delete,
            });
            nodes.push(PlanNode::Literal { text: "x".into() });
            nodes.push(PlanNode::Eof);
        }
        8 => nodes.push(PlanNode::Commit),
        9 => nodes.push(PlanNode::LayoutToken {
            profile: LayoutProfile {
                indent_token: "IN".into(),
                dedent_token: "OUT".into(),
                newline_token: "NL".into(),
                offside: true,
                allow_mixed_tabs: false,
            },
            token: "IN".into(),
        }),
        _ => {
            nodes.push(PlanNode::Then {
                left: NodeId(id.0 + 1),
                right: NodeId(id.0 + 2),
            });
            nodes.push(PlanNode::LayoutToken {
                profile: LayoutProfile {
                    indent_token: "IN".into(),
                    dedent_token: "OUT".into(),
                    newline_token: "NL".into(),
                    offside: true,
                    allow_mixed_tabs: false,
                },
                token: "IN".into(),
            });
            nodes.push(PlanNode::Cut {
                child: NodeId(id.0 + 3),
            });
            nodes.push(PlanNode::Literal { text: "x".into() });
        }
    }
    id
}

#[test]
fn dispatch_preflight_recovery_conditions_state_metrics_and_trace_match_original() {
    let shared: Arc<str> = "共有".into();
    for family in 0..11 {
        let mut nodes = Vec::new();
        let child = append_child(&mut nodes, family, &shared);
        for input in ["", "a", "a?", "雪a", "(a)", "\n  a"] {
            for start in (0..=input.len()).filter(|start| input.is_char_boundary(*start)) {
                for mode in 0..3 {
                    for outcome in 0..4 {
                        for recovery in [false, true] {
                            for (max_steps, max_depth, observation, rollback) in [
                                (200, 100, false, false),
                                (200, 100, true, true),
                                (0, 100, true, true),
                                (200, 0, true, false),
                            ] {
                                let trial = DispatchTrial {
                                    nodes: &nodes,
                                    child,
                                    callbacks: 7,
                                    start,
                                    mode,
                                    outcome,
                                    max_steps,
                                    max_depth,
                                    max_items: 4,
                                    repeated: 0,
                                    observation,
                                    rollback,
                                    recovery,
                                };
                                assert_eq!(run_dispatch(input,&trial,false),run_dispatch(input,&trial,true),"{family}/{input:?}/{start}/{mode}/{outcome}/{recovery}/{max_steps}/{max_depth}/{observation}/{rollback}");
                            }
                        }
                    }
                }
            }
        }
    }
}
#[test]
fn dispatch_real_recovery_enabled_disabled_and_preflight_failures_are_reached() {
    let shared: Arc<str> = "共有".into();
    let mut nodes = Vec::new();
    let child = append_child(&mut nodes, 7, &shared);
    let mut trial = DispatchTrial {
        nodes: &nodes,
        child,
        callbacks: 7,
        start: 0,
        mode: 0,
        outcome: 0,
        max_steps: 200,
        max_depth: 100,
        max_items: 4,
        repeated: 0,
        observation: true,
        rollback: false,
        recovery: true,
    };
    for recovery in [true, false] {
        trial.recovery = recovery;
        let current = run_dispatch("雪", &trial, false);
        assert_eq!(current, run_dispatch("雪", &trial, true));
        assert_eq!(current[4], recovery);
        assert_eq!(current[0].is_null(), !recovery);
    }
    let block = [
        PlanNode::RecoverBlock {
            child: NodeId(1),
            open: NodeId(2),
            close: NodeId(3),
            value: PlanValue::Text(shared),
            context: vec!["block".into()],
        },
        PlanNode::Literal { text: "x".into() },
        PlanNode::Literal { text: "(".into() },
        PlanNode::Literal { text: ")".into() },
    ];
    trial.nodes = &block;
    trial.child = NodeId(0);
    for recovery in [true, false] {
        trial.recovery = recovery;
        let current = run_dispatch("(雪)", &trial, false);
        assert_eq!(current, run_dispatch("(雪)", &trial, true));
        assert_eq!(current[4], recovery);
        assert_eq!(current[0].is_null(), !recovery);
    }
    trial.child = NodeId(u32::MAX);
    trial.observation = false;
    let mut panics = Vec::new();
    for legacy in [false, true] {
        let payload = std::panic::catch_unwind(|| run_dispatch("雪", &trial, legacy))
            .expect_err("64bit private未検証indexは旧同様panic");
        panics.push(
            payload
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                .unwrap(),
        );
    }
    assert_eq!(panics[0], panics[1]);
    assert!(panics[0].contains("index out of bounds"));
    trial.max_steps = 0;
    let current = run_dispatch("雪", &trial, false);
    assert_eq!(current, run_dispatch("雪", &trial, true));
    assert_eq!(current[7][0]["code"], "parse.resource.step_limit");
    assert_eq!(current[8]["steps"], 1);
}
