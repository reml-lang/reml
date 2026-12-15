//! Streaming parser operations. The shared entry point handles events and capability checks.
use super::super::*;
use reml_contracts::stdlib::v3::StreamAccessErrorTag;

const INVALID_STREAM_CONFIG: &str = "InvalidStreamingConfig";

fn stream_wrong_generation(expected: i128, actual: i128) -> MirValue {
    adt(
        StreamAccessErrorTag::WrongGeneration.constructor(),
        vec![MirValue::Int(expected), MirValue::Int(actual)],
    )
}

fn checked_stream_fields(outcome: &MirValue, expected: i128) -> Result<&BTreeMap<String, MirValue>, MirValue> {
    let invalid = || mir_stream_reason(StreamAccessErrorTag::InvalidHandle);
    let MirValue::Record(fields) = outcome else {
        return Err(invalid());
    };
    let Some(MirValue::Int(actual)) = fields.get("generation") else {
        return Err(invalid());
    };
    if *actual != expected {
        return Err(stream_wrong_generation(expected, *actual));
    }
    if let Some(reason) = fields.get("operation_error") {
        return Err(reason.clone());
    }
    Ok(fields)
}

fn take_stream_continuation(outcome: &MirValue, generation: i128) -> Result<MirValue, MirValue> {
    let fields = checked_stream_fields(outcome, generation)?;
    let Some(MirValue::Ref(claim)) = fields.get("continuation") else {
        return Err(mir_stream_reason(StreamAccessErrorTag::ContinuationUnavailable));
    };
    let mut claim = claim.0.borrow_mut();
    if matches!(*claim, MirValue::Unit) {
        return Err(mir_stream_reason(StreamAccessErrorTag::ContinuationAlreadyTaken));
    }
    Ok(std::mem::replace(&mut *claim, MirValue::Unit))
}

fn stream_state(outcome: &MirValue, expected: i128) -> MirValue {
    let fields = match checked_stream_fields(outcome, expected) {
        Ok(fields) => fields,
        Err(reason) => return adt("Err", vec![reason]),
    };
    let invalid = || adt("Err", vec![mir_stream_reason(StreamAccessErrorTag::InvalidState)]);
    let status = match fields.get("status") {
        Some(MirValue::String(status)) => status.as_str(),
        _ => return invalid(),
    };
    let state = match status {
        "need_more" => adt("StreamState::NeedMore", Vec::new()),
        "backpressure" => adt("StreamState::Backpressure", Vec::new()),
        "cancelled" => adt("StreamState::Cancelled", Vec::new()),
        "complete" | "failed" => {
            let Some(MirValue::Constructor { name, args }) = fields.get("result") else {
                return invalid();
            };
            let [result] = args.as_slice() else {
                return invalid();
            };
            if name != "Some" {
                return invalid();
            }
            if status == "complete" {
                let rest = fields
                    .get("rest")
                    .cloned()
                    .unwrap_or_else(|| MirValue::ByteBuffer(Vec::new().into()));
                adt("StreamState::Complete", vec![result.clone(), rest])
            } else {
                adt("StreamState::Failed", vec![result.clone()])
            }
        }
        _ => return invalid(),
    };
    adt("Ok", vec![state])
}

fn stream_chunk(value: &MirValue, byte_input: bool) -> Option<std::sync::Arc<[u8]>> {
    if byte_input {
        mir_bytes_input(value).ok()
    } else {
        Some(value.as_str()?.as_bytes().into())
    }
}

impl Machine<'_> {
    pub(in crate::eval) fn call_parse_stream_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let continuation_generation = match name {
            "std.parse.stream.resume" | "std.parse.stream.resume_bytes"
            | "std.parse.stream.finish" | "std.parse.stream.cancel" => Some(1),
            "std.parse.stream.resume_v2" | "std.parse.stream.resume_bytes_v2"
            | "std.parse.stream.finish_v2" | "std.parse.stream.cancel_v2"
            | "std.parse.stream.feeder_error_v2" => Some(2),
            _ => None,
        };
        if let (Some(expected), Some(MirValue::Constructor { name: tag, args })) =
            (continuation_generation, args.first())
        {
            let actual = match tag.as_str() {
                "Continuation" => Some(1),
                "ContinuationV2" => Some(2),
                _ => None,
            };
            if let Some(actual) = actual.filter(|actual| *actual != expected) {
                if let [MirValue::ParseContinuation(continuation)] = args.as_slice() {
                    if reml_contracts::stdlib::v3::parse_stream_terminal_owns_continuation(name) {
                        let abandoned = continuation.0.borrow_mut().take();
                        drop(abandoned);
                    }
                }
                return self.allocate(mir_stream_operation_error(
                    expected,
                    stream_wrong_generation(expected, actual),
                ));
            }
        }
        let expected_config = match name {
            "std.parse.stream.run_stream" => Some((1, "StreamingConfig")),
            "std.parse.stream.run_stream_v2" => Some((2, "StreamingConfigV2")),
            _ => None,
        };
        if let (Some((generation, expected)), Some(MirValue::Constructor { name, .. })) =
            (expected_config, args.get(2))
        {
            if matches!(name.as_str(), "StreamingConfig" | "StreamingConfigV2" | INVALID_STREAM_CONFIG)
                && name != expected
            {
                return self.allocate(mir_stream_operation_error(
                    generation,
                    mir_stream_reason(StreamAccessErrorTag::InvalidArgument),
                ));
            }
        }
        match name {
            "std.parse.stream.state" | "std.parse.stream.state_v2" => {
                let generation = if name == "std.parse.stream.state" { 1 } else { 2 };
                let state = match args.as_slice() {
                    [outcome] => stream_state(outcome, generation),
                    _ => adt("Err", vec![mir_stream_reason(StreamAccessErrorTag::InvalidHandle)]),
                };
                self.allocate(state)
            }
            "std.parse.stream.config" => match args.as_slice() {
                [MirValue::Int(retained), MirValue::Int(chunk), MirValue::Int(backtrack), MirValue::Int(token), MirValue::Int(diagnostics)] =>
                {
                    let parse_config = || {
                        Some(StreamingConfig {
                            max_retained_bytes: usize::try_from(*retained).ok()?,
                            max_chunk_bytes: usize::try_from(*chunk).ok()?,
                            max_backtrack_bytes: usize::try_from(*backtrack).ok()?,
                            max_token_bytes: usize::try_from(*token).ok()?,
                            max_diagnostics: usize::try_from(*diagnostics).ok()?,
                        })
                    };
                    let Some(config) = parse_config().filter(|config| config.validate().is_ok())
                    else {
                        return self.allocate(adt(INVALID_STREAM_CONFIG, Vec::new()));
                    };
                    self.allocate(MirValue::Constructor {
                        name: "StreamingConfig".into(),
                        args: vec![
                            MirValue::UInt(config.max_retained_bytes as u128),
                            MirValue::UInt(config.max_chunk_bytes as u128),
                            MirValue::UInt(config.max_backtrack_bytes as u128),
                            MirValue::UInt(config.max_token_bytes as u128),
                            MirValue::UInt(config.max_diagnostics as u128),
                        ],
                    })
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "stream.config argument mismatch",
                )),
            },
            "std.parse.stream.config_v2" => match args.as_slice() {
                [MirValue::Int(window), MirValue::Int(chunk), MirValue::Int(excerpt), MirValue::Int(total), MirValue::Bool(require_eof)] =>
                {
                    let parse_config = || {
                        Some(PlanStreamV2Config {
                            window_bytes: usize::try_from(*window).ok()?,
                            max_pending_chunk_bytes: usize::try_from(*chunk).ok()?,
                            max_diagnostic_excerpt_bytes: usize::try_from(*excerpt).ok()?,
                            max_total_bytes: u64::try_from(*total).ok()?,
                        })
                    };
                    let Some(config) = parse_config().filter(|config| config.validate().is_ok())
                    else {
                        return self.allocate(adt(INVALID_STREAM_CONFIG, Vec::new()));
                    };
                    self.allocate(MirValue::Constructor {
                        name: "StreamingConfigV2".into(),
                        args: vec![
                            MirValue::UInt(config.window_bytes as u128),
                            MirValue::UInt(config.max_pending_chunk_bytes as u128),
                            MirValue::UInt(config.max_diagnostic_excerpt_bytes as u128),
                            MirValue::UInt(config.max_total_bytes.into()),
                            MirValue::Bool(*require_eof),
                        ],
                    })
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "stream.config_v2 argument mismatch",
                )),
            },
            "std.parse.stream.with_lex" => match args.as_slice() {
                [config @ MirValue::Constructor { name, .. }, MirValue::Constructor { name: profile, .. }]
                    if name == INVALID_STREAM_CONFIG && profile == "LexProfile" =>
                {
                    self.allocate(config.clone())
                }
                [MirValue::Constructor { name: config_name, args: config }, profile @ MirValue::Constructor { name: profile_name, .. }]
                    if matches!(config_name.as_str(), "StreamingConfig" | "StreamingConfigV2")
                        && profile_name == "LexProfile" && config.len() >= 5 =>
                {
                    let mut fields = config[..5].to_vec();
                    fields.push(profile.clone());
                    self.allocate(MirValue::Constructor {
                        name: config_name.clone(),
                        args: fields,
                    })
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "stream.with_lex argument mismatch",
                )),
            },
            "std.parse.stream.feeder" | "std.parse.stream.feeder_bytes" => {
                let byte_input = name == "std.parse.stream.feeder_bytes";
                let invalid_arguments = if byte_input {
                    "stream.feeder_bytes argument mismatch"
                } else {
                    "stream.feeder argument mismatch"
                };
                let [chunk, MirValue::Bool(finished)] = args.as_slice() else {
                    return Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        invalid_arguments,
                    ));
                };
                let (name, chunk) = if byte_input {
                    let bytes = mir_bytes_input(chunk).map_err(|()| {
                        at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "parse.binary.byte_invalid",
                            "invalid bytes for stream feeder",
                        )
                    })?;
                    ("ByteFeeder", MirValue::ByteBuffer(MirBytes(bytes)))
                } else if chunk.as_str().is_some() {
                    ("Feeder", chunk.clone())
                } else {
                    return Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        invalid_arguments,
                    ));
                };
                self.allocate(MirValue::Constructor {
                    name: name.into(),
                    args: vec![chunk, MirValue::Bool(*finished)],
                })
            }
            "std.parse.stream.run_stream" => match args.as_slice() {
                [MirValue::Parser(parser), MirValue::Constructor {
                    name: feeder_name,
                    args: feeder,
                }, MirValue::Constructor {
                    name: config_name,
                    args: config,
                }] if matches!(feeder_name.as_str(), "Feeder" | "ByteFeeder")
                    && config_name == "StreamingConfig" =>
                {
                    let [chunk, MirValue::Bool(finished)] = feeder.as_slice() else {
                        return Err(at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "invalid Feeder",
                        ));
                    };
                    let byte_input = feeder_name == "ByteFeeder";
                    let bytes = stream_chunk(chunk, byte_input).ok_or_else(|| {
                        at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "invalid feeder payload",
                        )
                    })?;
                    let [MirValue::UInt(retained), MirValue::UInt(chunk_limit), MirValue::UInt(backtrack), MirValue::UInt(token), MirValue::UInt(diagnostics), lex @ ..] =
                        config.as_slice()
                    else {
                        return Err(at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "invalid StreamingConfig",
                        ));
                    };
                    let to_usize = |value: u128| usize::try_from(value).unwrap_or(usize::MAX);
                    let value = self.start_parse_stream(
                        parser,
                        &bytes,
                        *finished,
                        byte_input,
                        StreamingConfig {
                            max_retained_bytes: to_usize(*retained),
                            max_chunk_bytes: to_usize(*chunk_limit),
                            max_backtrack_bytes: to_usize(*backtrack),
                            max_token_bytes: to_usize(*token),
                            max_diagnostics: to_usize(*diagnostics),
                        },
                        decode_parse_whitespace_profile(lex),
                    )?;
                    self.allocate(value)
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "stream.run_stream argument mismatch",
                )),
            },
            "std.parse.stream.run_stream_v2" => match args.as_slice() {
                [MirValue::Parser(parser), MirValue::Constructor {
                    name: feeder_name,
                    args: feeder,
                }, MirValue::Constructor {
                    name: config_name,
                    args: config,
                }] if config_name == "StreamingConfigV2"
                    && (feeder_name == "Feeder" || feeder_name == "ByteFeeder") =>
                {
                    let [MirValue::UInt(window), MirValue::UInt(chunk_limit), MirValue::UInt(excerpt), MirValue::UInt(total), MirValue::Bool(require_eof), lex @ ..] =
                        config.as_slice()
                    else {
                        return Err(at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "invalid StreamingConfigV2",
                        ));
                    };
                    let [chunk, MirValue::Bool(finished)] = feeder.as_slice() else {
                        return Err(at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "invalid v2 feeder",
                        ));
                    };
                    let byte_input = feeder_name == "ByteFeeder";
                    let bytes = stream_chunk(chunk, byte_input).ok_or_else(|| {
                        at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "invalid v2 feeder payload",
                        )
                    })?;
                    let config = PlanStreamV2Config {
                        window_bytes: usize::try_from(*window).unwrap_or(usize::MAX),
                        max_pending_chunk_bytes: usize::try_from(*chunk_limit)
                            .unwrap_or(usize::MAX),
                        max_diagnostic_excerpt_bytes: usize::try_from(*excerpt)
                            .unwrap_or(usize::MAX),
                        max_total_bytes: u64::try_from(*total).unwrap_or(u64::MAX),
                    };
                    let value = self.start_parse_stream_v2(
                        parser,
                        &bytes,
                        *finished,
                        byte_input,
                        *require_eof,
                        config,
                        decode_parse_whitespace_profile(lex),
                    )?;
                    self.allocate(value)
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "stream.run_stream_v2 argument mismatch",
                )),
            },
            "std.parse.stream.resume" | "std.parse.stream.resume_bytes" => match args.as_slice() {
                [MirValue::Constructor {
                    name: continuation_name,
                    args: continuation,
                }, chunk]
                    if continuation_name == "Continuation" =>
                {
                    let [MirValue::ParseContinuation(continuation)] = continuation.as_slice()
                    else {
                        return self.allocate(mir_stream_operation_error(
                            1,
                            mir_stream_reason(StreamAccessErrorTag::InvalidHandle),
                        ));
                    };
                    let byte_input = name == "std.parse.stream.resume_bytes";
                    let bytes = stream_chunk(chunk, byte_input).ok_or_else(|| {
                        at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "invalid resume payload",
                        )
                    })?;
                    let value = self.resume_parse_stream(continuation, &bytes, byte_input)?;
                    self.allocate(value)
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    if name == "std.parse.stream.resume_bytes" {
                        "stream.resume_bytes argument mismatch"
                    } else {
                        "stream.resume argument mismatch"
                    },
                )),
            },
            "std.parse.stream.finish" | "std.parse.stream.cancel" => match args.as_slice() {
                [MirValue::Constructor {
                    name: continuation_name,
                    args: continuation,
                }] if continuation_name == "Continuation" => {
                    let [MirValue::ParseContinuation(continuation)] = continuation.as_slice() else {
                        return self.allocate(mir_stream_operation_error(
                            1,
                            mir_stream_reason(StreamAccessErrorTag::InvalidHandle),
                        ));
                    };
                    let value = if name == "std.parse.stream.finish" {
                        self.finish_parse_stream(continuation)?
                    } else {
                        self.cancel_parse_stream(continuation)?
                    };
                    self.allocate(value)
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "stream terminal operation argument mismatch",
                )),
            },
            "std.parse.stream.take_continuation" | "std.parse.stream.take_continuation_v2" => {
                let generation = if name.ends_with("_v2") { 2 } else { 1 };
                let result = match args.as_slice() {
                    [outcome] => take_stream_continuation(outcome, generation),
                    _ => Err(mir_stream_reason(StreamAccessErrorTag::InvalidHandle)),
                };
                let value = match result {
                    Ok(continuation) => adt("Ok", vec![continuation]),
                    Err(reason) => adt("Err", vec![reason]),
                };
                self.allocate(value)
            }
            "std.parse.stream.to_result" => match args.as_slice() {
                [MirValue::Record(outcome)] => match outcome.get("result") {
                    Some(MirValue::Constructor { name, args })
                        if name == "Some" && args.len() == 1 =>
                    {
                        self.allocate(args[0].clone())
                    }
                    _ => Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "parse.stream.result_unavailable",
                        "outcome is not complete or failed",
                    )),
                },
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "stream.to_result argument mismatch",
                )),
            },
            "std.parse.stream.status" => match args.as_slice() {
                [MirValue::Record(outcome)] => match outcome.get("status") {
                    Some(MirValue::String(status)) => {
                        self.allocate(MirValue::String(status.clone()))
                    }
                    _ => Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "parse.stream.outcome_invalid",
                        "outcome has no status",
                    )),
                },
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "stream.status argument mismatch",
                )),
            },
            "std.parse.stream.resume_v2" | "std.parse.stream.resume_bytes_v2" => {
                match args.as_slice() {
                    [MirValue::Constructor {
                        name: continuation_name,
                        args: continuation,
                    }, chunk]
                        if continuation_name == "ContinuationV2" =>
                    {
                        let [MirValue::ParseContinuation(continuation)] = continuation.as_slice() else {
                            return self.allocate(mir_stream_operation_error(
                                2,
                                mir_stream_reason(StreamAccessErrorTag::InvalidHandle),
                            ));
                        };
                        let byte_input = name == "std.parse.stream.resume_bytes_v2";
                        let bytes = stream_chunk(chunk, byte_input).ok_or_else(|| {
                            at_expr(
                                &self.program.functions[function].wire.name,
                                expr,
                                "execution.mir.type_contract_missing",
                                "invalid v2 resume payload",
                            )
                        })?;
                        let value =
                            self.resume_parse_stream_v2(continuation, &bytes, byte_input)?;
                        self.allocate(value)
                    }
                    _ => Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "stream v2 resume argument mismatch",
                    )),
                }
            }
            "std.parse.stream.finish_v2"
            | "std.parse.stream.cancel_v2"
            | "std.parse.stream.feeder_error_v2" => match args.as_slice() {
                [MirValue::Constructor {
                    name: continuation_name,
                    args: continuation,
                }] if continuation_name == "ContinuationV2" => {
                    let [MirValue::ParseContinuation(continuation)] = continuation.as_slice() else {
                        return self.allocate(mir_stream_operation_error(
                            2,
                            mir_stream_reason(StreamAccessErrorTag::InvalidHandle),
                        ));
                    };
                    let operation = match name {
                        "std.parse.stream.finish_v2" => "finish",
                        "std.parse.stream.cancel_v2" => "cancel",
                        _ => "feeder_error",
                    };
                    let value = self.terminal_parse_stream_v2(
                        continuation,
                        operation,
                    )?;
                    self.allocate(value)
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "stream v2 terminal argument mismatch",
                )),
            },
            "std.parse.stream.to_result_v2" => match args.as_slice() {
                [MirValue::Record(outcome)] => match outcome.get("result") {
                    Some(MirValue::Constructor { name, args })
                        if name == "Some" && args.len() == 1 =>
                    {
                        self.allocate(args[0].clone())
                    }
                    _ => Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "parse.stream.result_unavailable",
                        "v2 outcome is not complete or failed",
                    )),
                },
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "stream.to_result_v2 argument mismatch",
                )),
            },
            "std.parse.stream.status_v2" => match args.as_slice() {
                [MirValue::Record(outcome)] => match outcome.get("status") {
                    Some(MirValue::String(status)) => {
                        self.allocate(MirValue::String(status.clone()))
                    }
                    _ => Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "parse.stream.outcome_invalid",
                        "v2 outcome has no status",
                    )),
                },
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "stream.status_v2 argument mismatch",
                )),
            },
            "std.parse.stream.rest_v2" => match args.as_slice() {
                [MirValue::Record(outcome)] => outcome
                    .get("rest")
                    .cloned()
                    .ok_or_else(|| {
                        at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "parse.stream.outcome_invalid",
                            "v2 outcome has no rest",
                        )
                    })
                    .and_then(|value| self.allocate(value)),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "stream.rest_v2 argument mismatch",
                )),
            },
            "std.parse.stream.received_bytes_v2" | "std.parse.stream.reclaimed_bytes_v2" => {
                match args.as_slice() {
                    [outcome] => {
                        let outcome = match checked_stream_fields(outcome, 2) {
                            Ok(outcome) => outcome,
                            Err(reason) => return self.allocate(adt("Err", vec![reason])),
                        };
                        let field = if name == "std.parse.stream.received_bytes_v2" {
                            "received_bytes"
                        } else {
                            "reclaimed_bytes"
                        };
                        let value = outcome
                            .get("metrics")
                            .and_then(|metrics| match metrics {
                                MirValue::Record(fields) => fields.get(field),
                                _ => None,
                            })
                            .and_then(|value| match value {
                                MirValue::UInt(value) => Some(*value),
                                _ => None,
                            });
                        let result = match value.map(i64::try_from) {
                            Some(Ok(value)) => adt("Ok", vec![MirValue::Int(value.into())]),
                            Some(Err(_)) => adt("Err", vec![mir_stream_reason(StreamAccessErrorTag::CounterOutOfRange)]),
                            None => adt("Err", vec![mir_stream_reason(StreamAccessErrorTag::InvalidState)]),
                        };
                        self.allocate(result)
                    }
                    _ => Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "stream v2 metric argument mismatch",
                    )),
                }
            }
            "std.parse.stream.DemandHint" => match args.as_slice() {
                [] => self.allocate(MirValue::Constructor {
                    name: "DemandHint.More".into(),
                    args: Vec::new(),
                }),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.parse.stream.DemandHint argument mismatch",
                )),
            },
            "std.parse.stream.StreamOutcome" => match args.as_slice() {
                [value] => {
                    let parse_result = MirValue::Record(BTreeMap::from([
                        ("diagnostics".into(), MirValue::Array(Vec::new())),
                        ("legacy_error".into(), none_value()),
                        ("offset".into(), MirValue::Int(0)),
                        ("recovered".into(), MirValue::Bool(false)),
                        ("rest".into(), MirValue::String(String::new())),
                        ("span".into(), none_value()),
                        (
                            "value".into(),
                            MirValue::Constructor {
                                name: "Some".into(),
                                args: vec![value.clone()],
                            },
                        ),
                    ]));
                    self.allocate(MirValue::Record(BTreeMap::from([
                        ("continuation".into(), none_value()),
                        ("generation".into(), MirValue::Int(1)),
                        ("metrics".into(), MirValue::Unit),
                        (
                            "result".into(),
                            MirValue::Constructor {
                                name: "Some".into(),
                                args: vec![parse_result],
                            },
                        ),
                        ("status".into(), MirValue::String("complete".into())),
                    ])))
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.parse.stream.StreamOutcome argument mismatch",
                )),
            },
            _ => Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.operation_unresolved",
                format!("operation is unsupported: {name}"),
            )),
        }
    }
}
