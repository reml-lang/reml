//! Private session and handle ownership with a versioned ABI for streaming v1 and v2.
use super::callback_host::RuntimePlanCallbackHost;
use super::lex_profile::lex_profile_arc_from_ptr;
use super::plan_result_projection::{
    project_runtime_plan_result, runtime_parse_span_option_ptr, runtime_parse_span_option_ptr_at,
    runtime_plan_diagnostic_code,
};
use super::registered_handles::{
    registered_arc_clone, registered_arc_into_ptr, registered_arc_release, registered_arc_retain,
};
use super::result_records::stream_parse_result_record;
use super::{
    compose_binary, dec_ref, inc_ref, parse_error_into_ptr, primitive_runtime_plan,
    register_parse_result_span, reml_adt_new, reml_parse_parser_t, reml_parse_result_release,
    reml_parse_result_retain, reml_parse_result_t, reml_parse_result_v2_t, reml_parse_status_t,
    reml_string_t, runtime_plan_from_ptr, string_from_ptr_checked, string_value_from_str,
    InputPosition, ParseError, PlanNode, RuntimePlanHandle,
};
use crate::{
    reml_box_i64, reml_foreign_owner_new, reml_result_err_payload, reml_result_ok_payload,
    reml_tuple_from,
};
use reml_contracts::stdlib::v3::{StreamAccessErrorTag, StreamStateTag};
use reml_parse_plan::lexer::SourcePosition;
use reml_parse_plan::stream::{
    StreamOutcome as PlanStreamOutcome, StreamSession as PlanStreamSession,
    StreamV2Config as PlanStreamV2Config, StreamV2Metrics as PlanStreamV2Metrics,
    StreamV2Outcome as PlanStreamV2Outcome, StreamV2Session as PlanStreamV2Session,
    StreamingConfig as PlanStreamingConfig,
};
use reml_parse_plan::{ExecutionLimits as PlanExecutionLimits, VerifyLimits as PlanVerifyLimits};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    ffi::c_void,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex, OnceLock,
    },
};

#[derive(Clone, Copy)]
struct RuntimeStreamingConfig {
    config: PlanStreamingConfig,
    ascii_whitespace_only: Option<bool>,
}

#[derive(Clone, Copy)]
struct RuntimeStreamV2Config {
    config: PlanStreamV2Config,
    require_eof: bool,
    ascii_whitespace_only: Option<bool>,
}

#[derive(Clone)]
struct RuntimeStreamFeeder {
    chunk: Vec<u8>,
    finished: bool,
    byte_input: bool,
}

struct RuntimeParseStreamSession {
    session: PlanStreamSession<'static>,
    handle: RuntimePlanHandle,
    byte_input: bool,
}

struct RuntimeParseStreamV2Session {
    session: PlanStreamV2Session<'static>,
    handle: RuntimePlanHandle,
    byte_input: bool,
}

struct RuntimeStreamContinuation {
    id: u64,
}

struct RuntimeStreamV2Continuation {
    id: u64,
}

struct RuntimeStreamOutcome {
    status: &'static str,
    continuation: Mutex<ContinuationClaim>,
    result: Option<reml_parse_result_t>,
    operation_error: Option<StreamAccessFailure>,
}

struct RuntimeStreamV2Outcome {
    status: &'static str,
    continuation: Mutex<ContinuationClaim>,
    result: Option<reml_parse_result_t>,
    rest: Vec<u8>,
    metrics: PlanStreamV2Metrics,
    operation_error: Option<StreamAccessFailure>,
}

#[derive(Clone, Copy)]
enum StreamAccessFailure {
    Reason(StreamAccessErrorTag),
    WrongGeneration { expected: u8, actual: u8 },
}

#[derive(Clone, Copy)]
enum ContinuationClaim {
    Available(u64),
    Taken,
    Unavailable,
}

impl ContinuationClaim {
    fn new(id: Option<u64>) -> Self {
        id.map_or(Self::Unavailable, Self::Available)
    }
}

struct ManagedStreamContinuation {
    address: usize,
    generation: u8,
    id: u64,
}

enum RuntimeStreamConfigHandle {
    V1(RuntimeStreamingConfig),
    V2(RuntimeStreamV2Config),
}

enum RuntimeStreamContinuationHandle {
    V1(RuntimeStreamContinuation),
    V2(RuntimeStreamV2Continuation),
}

enum RuntimeStreamOutcomeHandle {
    V1(RuntimeStreamOutcome),
    V2(RuntimeStreamV2Outcome),
}

impl RuntimeStreamOutcomeHandle {
    fn generation(&self) -> u8 {
        match self {
            Self::V1(_) => 1,
            Self::V2(_) => 2,
        }
    }

    fn take_continuation(&self) -> Result<u64, StreamAccessFailure> {
        let (continuation, operation_error) = match self {
            Self::V1(outcome) => (&outcome.continuation, outcome.operation_error),
            Self::V2(outcome) => (&outcome.continuation, outcome.operation_error),
        };
        if let Some(reason) = operation_error {
            return Err(reason);
        }
        let mut claim = continuation
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match *claim {
            ContinuationClaim::Available(id) => {
                *claim = ContinuationClaim::Taken;
                Ok(id)
            }
            ContinuationClaim::Taken => Err(StreamAccessFailure::Reason(
                StreamAccessErrorTag::ContinuationAlreadyTaken,
            )),
            ContinuationClaim::Unavailable => Err(StreamAccessFailure::Reason(
                StreamAccessErrorTag::ContinuationUnavailable,
            )),
        }
    }
}

impl RuntimeStreamOutcomeHandle {
    fn release_payload(&mut self) -> (u8, ContinuationClaim) {
        let (version, continuation) = match self {
            Self::V1(outcome) => {
                if let Some(result) = outcome.result.take() {
                    reml_parse_result_release(result);
                }
                (
                    1,
                    *outcome
                        .continuation
                        .get_mut()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()),
                )
            }
            Self::V2(outcome) => {
                if let Some(result) = outcome.result.take() {
                    reml_parse_result_release(result);
                }
                (
                    2,
                    *outcome
                        .continuation
                        .get_mut()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()),
                )
            }
        };
        (version, continuation)
    }
}

fn release_stream_session(version: u8, id: u64) {
    if version == 1 {
        let session = parse_streams()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&id);
        drop(session);
    } else {
        let session = parse_streams_v2()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&id);
        drop(session);
    }
}

impl Drop for RuntimeStreamOutcomeHandle {
    fn drop(&mut self) {
        let (version, continuation) = self.release_payload();
        if let ContinuationClaim::Available(id) = continuation {
            release_stream_session(version, id);
        }
    }
}

static STREAM_CONFIG_HANDLES: OnceLock<Mutex<HashSet<usize>>> = OnceLock::new();
static STREAM_FEEDER_HANDLES: OnceLock<Mutex<HashSet<usize>>> = OnceLock::new();
static STREAM_OUTCOME_HANDLES: OnceLock<Mutex<HashSet<usize>>> = OnceLock::new();
static STREAM_CONTINUATION_HANDLES: OnceLock<Mutex<HashMap<usize, (u8, u64)>>> = OnceLock::new();
static MANAGED_STREAM_CONTINUATIONS: OnceLock<Mutex<HashMap<usize, (u8, u64)>>> = OnceLock::new();

fn managed_stream_continuations() -> &'static Mutex<HashMap<usize, (u8, u64)>> {
    MANAGED_STREAM_CONTINUATIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

extern "C" fn drop_managed_stream_continuation(payload: *mut c_void) {
    let continuation = unsafe { Box::from_raw(payload.cast::<ManagedStreamContinuation>()) };
    let removed = managed_stream_continuations()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(&continuation.address);
    if removed.is_some() {
        release_stream_session(continuation.generation, continuation.id);
    }
}

fn managed_stream_continuation(generation: u8, id: u64) -> *mut c_void {
    let payload = Box::into_raw(Box::new(ManagedStreamContinuation {
        address: 0,
        generation,
        id,
    }));
    let handle = unsafe {
        reml_foreign_owner_new(
            payload.cast(),
            drop_managed_stream_continuation as *mut c_void,
        )
    };
    unsafe { (*payload).address = handle as usize };
    managed_stream_continuations()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(handle as usize, (generation, id));
    handle
}

unsafe fn runtime_stream_config_v1(ptr: *const c_void) -> Option<RuntimeStreamingConfig> {
    let handle =
        unsafe { registered_arc_clone::<RuntimeStreamConfigHandle>(ptr, &STREAM_CONFIG_HANDLES) }?;
    match &*handle {
        RuntimeStreamConfigHandle::V1(config) => Some(*config),
        RuntimeStreamConfigHandle::V2(_) => None,
    }
}

unsafe fn runtime_stream_config_v2(ptr: *const c_void) -> Option<RuntimeStreamV2Config> {
    let handle =
        unsafe { registered_arc_clone::<RuntimeStreamConfigHandle>(ptr, &STREAM_CONFIG_HANDLES) }?;
    match &*handle {
        RuntimeStreamConfigHandle::V1(_) => None,
        RuntimeStreamConfigHandle::V2(config) => Some(*config),
    }
}

unsafe fn runtime_stream_feeder_from_ptr(ptr: *const c_void) -> Option<RuntimeStreamFeeder> {
    unsafe { registered_arc_clone::<RuntimeStreamFeeder>(ptr, &STREAM_FEEDER_HANDLES) }
        .map(|handle| (*handle).clone())
}

#[cfg(test)]
fn runtime_stream_continuation_into_ptr(value: RuntimeStreamContinuationHandle) -> *mut c_void {
    let identity = match &value {
        RuntimeStreamContinuationHandle::V1(value) => (1, value.id),
        RuntimeStreamContinuationHandle::V2(value) => (2, value.id),
    };
    let mut handles = STREAM_CONTINUATION_HANDLES
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if handles.values().any(|candidate| *candidate == identity) {
        return std::ptr::null_mut();
    }
    let handle = Box::into_raw(Box::new(value)).cast::<c_void>();
    handles.insert(handle as usize, identity);
    handle
}

unsafe fn runtime_stream_outcome_handle(
    ptr: *const c_void,
) -> Option<Arc<RuntimeStreamOutcomeHandle>> {
    unsafe { registered_arc_clone::<RuntimeStreamOutcomeHandle>(ptr, &STREAM_OUTCOME_HANDLES) }
}

// The outcome belongs to the caller, so we never share its raw pointers through global state.
static PARSE_STREAMS: OnceLock<Mutex<HashMap<u64, RuntimeParseStreamSession>>> = OnceLock::new();
static PARSE_STREAMS_V2: OnceLock<Mutex<HashMap<u64, RuntimeParseStreamV2Session>>> =
    OnceLock::new();
static PARSE_STREAM_IDENTITY: AtomicU64 = AtomicU64::new(1);

fn parse_streams() -> &'static Mutex<HashMap<u64, RuntimeParseStreamSession>> {
    PARSE_STREAMS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn parse_streams_v2() -> &'static Mutex<HashMap<u64, RuntimeParseStreamV2Session>> {
    PARSE_STREAMS_V2.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Builds the result when the experimental streaming runtime capability is unavailable.
fn runtime_stream_limits(
    handle: &RuntimePlanHandle,
    options: RuntimeStreamingConfig,
) -> (PlanVerifyLimits, PlanExecutionLimits) {
    let config = options.config;
    let mut capabilities = BTreeSet::new();
    if !handle.callbacks().is_empty() {
        capabilities.insert("parse.callback.opaque".into());
    }
    if !handle.values().is_empty() {
        capabilities.insert("parse.value.opaque".into());
    }
    (
        PlanVerifyLimits {
            capabilities,
            ..PlanVerifyLimits::default()
        },
        PlanExecutionLimits {
            max_input_bytes: config.max_retained_bytes,
            max_steps: PlanExecutionLimits::default().max_steps,
            max_call_depth: PlanExecutionLimits::default().max_call_depth,
            max_diagnostics: config.max_diagnostics,
            max_repeat_items: PlanExecutionLimits::default().max_repeat_items,
            max_expected_items: PlanExecutionLimits::default().max_expected_items,
            max_context_depth: PlanExecutionLimits::default().max_context_depth,
            max_recovery_scan: config.max_backtrack_bytes,
            recovery_enabled: true,
            ascii_whitespace_only: options.ascii_whitespace_only.unwrap_or_default(),
            ..Default::default()
        },
    )
}

fn runtime_stream_outcome(
    outcome: PlanStreamOutcome,
    continuation: Option<u64>,
    handle: &RuntimePlanHandle,
    source: Option<&str>,
) -> *mut c_void {
    let (status, result) = match outcome {
        PlanStreamOutcome::NeedMore { .. } => ("need_more", None),
        PlanStreamOutcome::Complete { result, .. } => {
            let offset = result.offset;
            let projected =
                project_runtime_plan_result(result, handle.values(), source.unwrap_or_default());
            if !projected.value.is_null() {
                let span = match source {
                    Some(source) => runtime_parse_span_option_ptr_at(
                        SourcePosition::at(source, offset),
                        handle.values(),
                    ),
                    None => runtime_parse_span_option_ptr(offset, handle.values()),
                };
                register_parse_result_span(projected.value, span);
            }
            ("complete", Some(projected))
        }
        PlanStreamOutcome::Failed { result, .. } => (
            "failed",
            Some(project_runtime_plan_result(
                result,
                handle.values(),
                source.unwrap_or_default(),
            )),
        ),
        PlanStreamOutcome::Cancelled { .. } => ("cancelled", None),
    };
    registered_arc_into_ptr(
        RuntimeStreamOutcomeHandle::V1(RuntimeStreamOutcome {
            status,
            continuation: Mutex::new(ContinuationClaim::new(continuation)),
            result,
            operation_error: None,
        }),
        &STREAM_OUTCOME_HANDLES,
    )
}

fn runtime_stream_error(code: &str) -> *mut c_void {
    runtime_stream_error_with_reason(
        code,
        StreamAccessFailure::Reason(StreamAccessErrorTag::from_operation_code(code)),
    )
}

fn runtime_stream_error_with_reason(code: &str, reason: StreamAccessFailure) -> *mut c_void {
    let diagnostics = parse_error_into_ptr(
        ParseError::new(
            code,
            InputPosition {
                byte: 0,
                line: 1,
                column: 1,
            },
        )
        .with_code(runtime_plan_diagnostic_code(code)),
    ) as *mut c_void;
    registered_arc_into_ptr(
        RuntimeStreamOutcomeHandle::V1(RuntimeStreamOutcome {
            status: "failed",
            continuation: Mutex::new(ContinuationClaim::Unavailable),
            result: Some(reml_parse_result_t {
                value: std::ptr::null_mut(),
                diagnostics,
            }),
            operation_error: Some(reason),
        }),
        &STREAM_OUTCOME_HANDLES,
    )
}

#[export_name = "reml_std_parse_stream_config"]
pub extern "C" fn reml_parse_stream_config(
    max_retained_bytes: i64,
    max_chunk_bytes: i64,
    max_backtrack_bytes: i64,
    max_token_bytes: i64,
    max_diagnostics: i64,
) -> *mut c_void {
    let positive = |value: i64| usize::try_from(value).ok().filter(|value| *value > 0);
    let Some(config) = positive(max_retained_bytes).and_then(|max_retained_bytes| {
        Some(PlanStreamingConfig {
            max_retained_bytes,
            max_chunk_bytes: positive(max_chunk_bytes)?,
            max_backtrack_bytes: positive(max_backtrack_bytes)?,
            max_token_bytes: positive(max_token_bytes)?,
            max_diagnostics: positive(max_diagnostics)?,
        })
    }) else {
        return std::ptr::null_mut();
    };
    if config.validate().is_err() {
        return std::ptr::null_mut();
    }
    registered_arc_into_ptr(
        RuntimeStreamConfigHandle::V1(RuntimeStreamingConfig {
            config,
            ascii_whitespace_only: None,
        }),
        &STREAM_CONFIG_HANDLES,
    )
}

#[export_name = "reml_std_parse_stream_with_lex"]
pub extern "C" fn reml_parse_stream_with_lex(
    config: *const c_void,
    profile: *const c_void,
) -> *mut c_void {
    let (Some(config), Some(profile)) = (
        unsafe {
            registered_arc_clone::<RuntimeStreamConfigHandle>(config, &STREAM_CONFIG_HANDLES)
        },
        unsafe { lex_profile_arc_from_ptr(profile) },
    ) else {
        return std::ptr::null_mut();
    };
    let ascii_whitespace_only = Some(profile.identifier_name() == "ascii-compat");
    let configured = match *config {
        RuntimeStreamConfigHandle::V1(config) => {
            RuntimeStreamConfigHandle::V1(RuntimeStreamingConfig {
                ascii_whitespace_only,
                ..config
            })
        }
        RuntimeStreamConfigHandle::V2(config) => {
            RuntimeStreamConfigHandle::V2(RuntimeStreamV2Config {
                ascii_whitespace_only,
                ..config
            })
        }
    };
    registered_arc_into_ptr(configured, &STREAM_CONFIG_HANDLES)
}

#[export_name = "reml_std_parse_stream_feeder"]
pub extern "C" fn reml_parse_stream_feeder(chunk: reml_string_t, finished: bool) -> *mut c_void {
    let Ok(chunk) = string_from_ptr_checked(&chunk) else {
        return std::ptr::null_mut();
    };
    registered_arc_into_ptr(
        RuntimeStreamFeeder {
            chunk: chunk.into_bytes(),
            finished,
            byte_input: false,
        },
        &STREAM_FEEDER_HANDLES,
    )
}

#[export_name = "reml_std_parse_stream_feeder_bytes"]
pub extern "C" fn reml_parse_stream_feeder_bytes(
    chunk: *mut c_void,
    finished: bool,
) -> *mut c_void {
    if chunk.is_null() {
        return std::ptr::null_mut();
    }
    let Ok(chunk) = (unsafe { crate::net_bytes_from_value(chunk) }) else {
        return std::ptr::null_mut();
    };
    registered_arc_into_ptr(
        RuntimeStreamFeeder {
            chunk,
            finished,
            byte_input: true,
        },
        &STREAM_FEEDER_HANDLES,
    )
}

#[export_name = "reml_std_parse_stream_run"]
pub extern "C" fn reml_parse_stream_run(
    parser: *mut reml_parse_parser_t,
    feeder: *const c_void,
    config: *const c_void,
) -> *mut c_void {
    crate::callback::propagating(|| {
        let (Some(handle), Some(feeder), Some(config)) = (
            runtime_plan_from_ptr(parser),
            unsafe { runtime_stream_feeder_from_ptr(feeder) },
            unsafe { runtime_stream_config_v1(config) },
        ) else {
            return runtime_stream_error("parse.stream.argument_invalid");
        };
        start_stream_v1(handle, feeder, config)
    })
}

fn start_stream_v1(
    mut handle: RuntimePlanHandle,
    feeder: RuntimeStreamFeeder,
    config: RuntimeStreamingConfig,
) -> *mut c_void {
    let plan = compose_binary(
        handle.plan().clone(),
        primitive_runtime_plan(PlanNode::Eof).into_plan(),
        |left, right| PlanNode::SkipRight { left, right },
    );
    let (verify_limits, execution_limits) = runtime_stream_limits(&handle, config);
    let session = if feeder.byte_input {
        PlanStreamSession::new_owned_bytes(plan, verify_limits, execution_limits, config.config)
    } else {
        PlanStreamSession::new_owned(plan, verify_limits, execution_limits, config.config)
    };
    let Ok(mut session) = session else {
        return runtime_stream_error("parse.stream.config_invalid");
    };
    let Ok(outcome) = session.feed(&feeder.chunk) else {
        return runtime_stream_error("parse.stream.state_invalid");
    };
    let source = String::from_utf8_lossy(session.retained_input()).into_owned();
    if matches!(outcome, PlanStreamOutcome::Failed { .. }) {
        return runtime_stream_outcome(
            outcome,
            None,
            &handle,
            (!feeder.byte_input).then_some(&source),
        );
    }
    if feeder.finished {
        let Ok(outcome) = session.finish(&mut RuntimePlanCallbackHost::from_handle(&mut handle))
        else {
            return runtime_stream_error("parse.stream.state_invalid");
        };
        if crate::callback::panicked() {
            return std::ptr::null_mut();
        }
        return runtime_stream_outcome(
            outcome,
            None,
            &handle,
            (!feeder.byte_input).then_some(&source),
        );
    }
    register_start_stream_v1(session, handle, feeder.byte_input, outcome)
}

fn register_start_stream_v1(
    session: PlanStreamSession<'static>,
    handle: RuntimePlanHandle,
    byte_input: bool,
    outcome: PlanStreamOutcome,
) -> *mut c_void {
    let id = PARSE_STREAM_IDENTITY.fetch_add(1, Ordering::Relaxed);
    parse_streams()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .insert(
            id,
            RuntimeParseStreamSession {
                session,
                handle,
                byte_input,
            },
        );
    runtime_stream_outcome(
        outcome,
        Some(id),
        &primitive_runtime_plan(PlanNode::Eof),
        None,
    )
}

#[cfg(test)]
pub extern "C" fn reml_parse_stream_continuation(outcome: *const c_void) -> *mut c_void {
    let Ok(outcome) = checked_stream_outcome(outcome, 1) else {
        return std::ptr::null_mut();
    };
    outcome
        .take_continuation()
        .map(|id| {
            runtime_stream_continuation_into_ptr(RuntimeStreamContinuationHandle::V1(
                RuntimeStreamContinuation { id },
            ))
        })
        .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_std_parse_stream_take_continuation_v1"]
pub extern "C" fn reml_parse_stream_take_continuation(outcome: *const c_void) -> *mut c_void {
    take_stream_continuation(outcome, 1)
}

#[export_name = "reml_std_parse_stream_take_continuation_v2"]
pub extern "C" fn reml_parse_stream_take_continuation_v2(outcome: *const c_void) -> *mut c_void {
    take_stream_continuation(outcome, 2)
}

fn take_stream_continuation(outcome: *const c_void, generation: u8) -> *mut c_void {
    let claimed =
        checked_stream_outcome(outcome, generation).and_then(|owner| owner.take_continuation());
    match claimed {
        Ok(id) => unsafe { reml_result_ok_payload(managed_stream_continuation(generation, id)) },
        Err(reason) => stream_access_error(reason),
    }
}

#[cfg(test)]
pub(super) fn runtime_stream_id(continuation: *const c_void) -> Option<u64> {
    checked_stream_id(continuation, 1).ok()
}

fn checked_stream_id(
    continuation: *const c_void,
    expected: u8,
) -> Result<u64, StreamAccessFailure> {
    let raw = STREAM_CONTINUATION_HANDLES
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&(continuation as usize))
        .copied();
    let Some((actual, id)) = raw.or_else(|| {
        managed_stream_continuations()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&(continuation as usize))
            .copied()
    }) else {
        return Err(StreamAccessFailure::Reason(
            StreamAccessErrorTag::InvalidHandle,
        ));
    };
    if actual != expected {
        return Err(StreamAccessFailure::WrongGeneration { expected, actual });
    }
    Ok(id)
}

#[export_name = "reml_std_parse_stream_resume"]
pub extern "C" fn reml_parse_stream_resume(
    continuation: *const c_void,
    more: reml_string_t,
) -> *mut c_void {
    let id = match checked_stream_id(continuation, 1) {
        Ok(id) => id,
        Err(reason) => {
            return runtime_stream_error_with_reason("parse.stream.argument_invalid", reason)
        }
    };
    let Ok(more) = string_from_ptr_checked(&more) else {
        return runtime_stream_error("parse.stream.argument_invalid");
    };
    runtime_parse_stream_resume_chunk(id, more.as_bytes(), false)
}

#[export_name = "reml_std_parse_stream_resume_bytes"]
pub extern "C" fn reml_parse_stream_resume_bytes(
    continuation: *const c_void,
    more: *mut c_void,
) -> *mut c_void {
    let id = match checked_stream_id(continuation, 1) {
        Ok(id) => id,
        Err(reason) => {
            return runtime_stream_error_with_reason("parse.stream.argument_invalid", reason)
        }
    };
    if more.is_null() {
        return runtime_stream_error("parse.stream.argument_invalid");
    }
    let Ok(more) = (unsafe { crate::net_bytes_from_value(more) }) else {
        return runtime_stream_error("parse.binary.input_invalid");
    };
    runtime_parse_stream_resume_chunk(id, &more, true)
}

fn runtime_parse_stream_resume_chunk(id: u64, more: &[u8], byte_input: bool) -> *mut c_void {
    let Some(mut state) = parse_streams()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .remove(&id)
    else {
        return runtime_stream_error("parse.stream.stale_continuation");
    };
    if state.byte_input != byte_input {
        parse_streams()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(id, state);
        return runtime_stream_error("parse.stream.input_mode_mismatch");
    }
    let Ok(outcome) = state.session.feed(more) else {
        return runtime_stream_error("parse.stream.state_invalid");
    };
    let source = String::from_utf8_lossy(state.session.retained_input()).into_owned();
    if matches!(outcome, PlanStreamOutcome::NeedMore { .. }) {
        let placeholder = state.handle.clone();
        parse_streams()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(id, state);
        runtime_stream_outcome(outcome, None, &placeholder, None)
    } else {
        runtime_stream_outcome(
            outcome,
            None,
            &state.handle,
            (!byte_input).then_some(&source),
        )
    }
}

#[export_name = "reml_std_parse_stream_finish"]
pub extern "C" fn reml_parse_stream_finish(continuation: *const c_void) -> *mut c_void {
    crate::callback::propagating(|| {
        let id = match checked_stream_id(continuation, 1) {
            Ok(id) => id,
            Err(reason) => {
                return runtime_stream_error_with_reason("parse.stream.argument_invalid", reason)
            }
        };
        let Some(mut state) = parse_streams()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .remove(&id)
        else {
            return runtime_stream_error("parse.stream.stale_continuation");
        };
        let source = String::from_utf8_lossy(state.session.retained_input()).into_owned();
        let Ok(outcome) = state
            .session
            .finish(&mut RuntimePlanCallbackHost::from_handle(&mut state.handle))
        else {
            return runtime_stream_error("parse.stream.state_invalid");
        };
        if crate::callback::panicked() {
            return std::ptr::null_mut();
        }
        runtime_stream_outcome(
            outcome,
            None,
            &state.handle,
            (!state.byte_input).then_some(&source),
        )
    })
}

#[export_name = "reml_std_parse_stream_cancel"]
pub extern "C" fn reml_parse_stream_cancel(continuation: *const c_void) -> *mut c_void {
    let id = match checked_stream_id(continuation, 1) {
        Ok(id) => id,
        Err(reason) => {
            return runtime_stream_error_with_reason("parse.stream.argument_invalid", reason)
        }
    };
    runtime_parse_stream_cancel_id(id)
}

pub(super) fn runtime_parse_stream_cancel_id(id: u64) -> *mut c_void {
    let Some(mut state) = parse_streams()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .remove(&id)
    else {
        return runtime_stream_error("parse.stream.stale_continuation");
    };
    let Ok(outcome) = state.session.cancel() else {
        return runtime_stream_error("parse.stream.state_invalid");
    };
    runtime_stream_outcome(outcome, None, &state.handle, None)
}

/// Builds the default stream demand hint (`More`).
#[export_name = "reml_std_parse_stream_demand_hint"]
pub extern "C" fn reml_parse_stream_demand_hint() -> *mut c_void {
    unsafe { reml_adt_new(0, std::ptr::null_mut()) }
}

/// Creates a synthetic stream outcome that is already complete.
#[export_name = "reml_std_parse_stream_outcome"]
pub extern "C" fn reml_parse_stream_outcome(value: *mut c_void) -> *mut c_void {
    unsafe { inc_ref(value) };
    registered_arc_into_ptr(
        RuntimeStreamOutcomeHandle::V1(RuntimeStreamOutcome {
            status: "complete",
            continuation: Mutex::new(ContinuationClaim::Unavailable),
            result: Some(reml_parse_result_t {
                value,
                diagnostics: std::ptr::null_mut(),
            }),
            operation_error: None,
        }),
        &STREAM_OUTCOME_HANDLES,
    )
}

#[export_name = "reml_std_parse_stream_status"]
pub extern "C" fn reml_parse_stream_status(outcome: *const c_void) -> reml_string_t {
    let Some(outcome) = (unsafe { runtime_stream_outcome_handle(outcome) }) else {
        return string_value_from_str("failed");
    };
    match &*outcome {
        RuntimeStreamOutcomeHandle::V1(outcome) => string_value_from_str(outcome.status),
        RuntimeStreamOutcomeHandle::V2(_) => string_value_from_str("failed"),
    }
}

#[export_name = "reml_std_parse_stream_state_v1"]
pub extern "C" fn reml_parse_stream_state(outcome: *const c_void) -> *mut c_void {
    runtime_stream_state(outcome, 1)
}

#[export_name = "reml_std_parse_stream_state_v2"]
pub extern "C" fn reml_parse_stream_state_v2(outcome: *const c_void) -> *mut c_void {
    runtime_stream_state(outcome, 2)
}

fn runtime_stream_state(outcome: *const c_void, expected: u8) -> *mut c_void {
    let outcome = match checked_stream_outcome(outcome, expected) {
        Ok(outcome) => outcome,
        Err(reason) => return stream_access_error(reason),
    };
    let (status, result, rest, reason) = match &*outcome {
        RuntimeStreamOutcomeHandle::V1(outcome) => (
            outcome.status,
            outcome.result,
            &[][..],
            outcome.operation_error,
        ),
        RuntimeStreamOutcomeHandle::V2(outcome) => (
            outcome.status,
            outcome.result,
            outcome.rest.as_slice(),
            outcome.operation_error,
        ),
    };
    if let Some(reason) = reason {
        return stream_access_error(reason);
    }
    let (tag, payload) = match (status, result) {
        ("need_more", _) => (StreamStateTag::NeedMore, std::ptr::null_mut()),
        ("backpressure", _) => (StreamStateTag::Backpressure, std::ptr::null_mut()),
        ("cancelled", _) => (StreamStateTag::Cancelled, std::ptr::null_mut()),
        ("complete", Some(result)) if !result.value.is_null() => {
            let result = stream_parse_result_record(result);
            let rest = unsafe { crate::net_box_bytes(rest) };
            let payload = unsafe { reml_tuple_from(2, [result, rest].as_mut_ptr()) };
            unsafe {
                dec_ref(result);
                dec_ref(rest);
            }
            (StreamStateTag::Complete, payload)
        }
        ("complete" | "failed", Some(result)) => {
            (StreamStateTag::Failed, stream_parse_result_record(result))
        }
        _ => {
            return stream_access_error(StreamAccessFailure::Reason(
                StreamAccessErrorTag::InvalidState,
            ))
        }
    };
    unsafe {
        let state = reml_adt_new(tag as i32, payload);
        dec_ref(payload);
        reml_result_ok_payload(state)
    }
}

fn checked_stream_outcome(
    outcome: *const c_void,
    expected: u8,
) -> Result<Arc<RuntimeStreamOutcomeHandle>, StreamAccessFailure> {
    let outcome = unsafe { runtime_stream_outcome_handle(outcome) }.ok_or(
        StreamAccessFailure::Reason(StreamAccessErrorTag::InvalidHandle),
    )?;
    let actual = outcome.generation();
    if actual != expected {
        return Err(StreamAccessFailure::WrongGeneration { expected, actual });
    }
    Ok(outcome)
}

fn stream_access_error(reason: StreamAccessFailure) -> *mut c_void {
    let (tag, payload) = match reason {
        StreamAccessFailure::Reason(tag) => (tag, std::ptr::null_mut()),
        StreamAccessFailure::WrongGeneration { expected, actual } => unsafe {
            let expected = reml_box_i64(i64::from(expected));
            let actual = reml_box_i64(i64::from(actual));
            let payload = reml_tuple_from(2, [expected, actual].as_mut_ptr());
            dec_ref(expected);
            dec_ref(actual);
            (StreamAccessErrorTag::WrongGeneration, payload)
        },
    };
    unsafe {
        let reason = reml_adt_new(tag as i32, payload);
        dec_ref(payload);
        reml_result_err_payload(reason)
    }
}

#[export_name = "reml_std_parse_stream_to_result"]
pub extern "C" fn reml_parse_stream_to_result(outcome: *const c_void) -> reml_parse_result_t {
    let Some(outcome) = (unsafe { runtime_stream_outcome_handle(outcome) }) else {
        return reml_parse_result_t {
            value: std::ptr::null_mut(),
            diagnostics: std::ptr::null_mut(),
        };
    };
    let RuntimeStreamOutcomeHandle::V1(outcome) = &*outcome else {
        return reml_parse_result_t {
            value: std::ptr::null_mut(),
            diagnostics: std::ptr::null_mut(),
        };
    };
    let result = outcome
        .result
        .as_ref()
        .map(|result| reml_parse_result_t {
            value: result.value,
            diagnostics: result.diagnostics,
        })
        .unwrap_or(reml_parse_result_t {
            value: std::ptr::null_mut(),
            diagnostics: std::ptr::null_mut(),
        });
    reml_parse_result_retain(result);
    result
}

#[export_name = "reml_std_parse_stream_outcome_release_v1"]
pub extern "C" fn reml_parse_stream_outcome_release(outcome: *mut c_void) -> bool {
    unsafe {
        registered_arc_release::<RuntimeStreamOutcomeHandle>(outcome, &STREAM_OUTCOME_HANDLES)
    }
}

fn runtime_stream_continuation_release_any(continuation: *mut c_void) -> bool {
    if continuation.is_null() {
        return false;
    }
    let managed = managed_stream_continuations()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(&(continuation as usize));
    if let Some((version, id)) = managed {
        release_stream_session(version, id);
        unsafe { dec_ref(continuation) };
        return true;
    }
    let Some((version, id)) = STREAM_CONTINUATION_HANDLES
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(&(continuation as usize))
    else {
        return false;
    };
    let handle = unsafe { Box::from_raw(continuation as *mut RuntimeStreamContinuationHandle) };
    let matches_identity = match &*handle {
        RuntimeStreamContinuationHandle::V1(value) => (1, value.id) == (version, id),
        RuntimeStreamContinuationHandle::V2(value) => (2, value.id) == (version, id),
    };
    release_stream_session(version, id);
    drop(handle);
    matches_identity
}

fn terminate_owned_continuation(
    continuation: *mut c_void,
    terminate: extern "C" fn(*const c_void) -> *mut c_void,
) -> *mut c_void {
    let result = terminate(continuation);
    runtime_stream_continuation_release_any(continuation);
    result
}

#[export_name = "reml_std_parse_stream_finish_owned_v3"]
pub extern "C" fn reml_parse_stream_finish_owned(continuation: *mut c_void) -> *mut c_void {
    crate::callback::propagating(|| {
        terminate_owned_continuation(continuation, reml_parse_stream_finish)
    })
}

#[export_name = "reml_std_parse_stream_cancel_owned_v3"]
pub extern "C" fn reml_parse_stream_cancel_owned(continuation: *mut c_void) -> *mut c_void {
    terminate_owned_continuation(continuation, reml_parse_stream_cancel)
}

#[export_name = "reml_std_parse_stream_finish_v2_owned_v3"]
pub extern "C" fn reml_parse_stream_finish_v2_owned(continuation: *mut c_void) -> *mut c_void {
    crate::callback::propagating(|| {
        terminate_owned_continuation(continuation, reml_parse_stream_finish_v2)
    })
}

#[export_name = "reml_std_parse_stream_cancel_v2_owned_v3"]
pub extern "C" fn reml_parse_stream_cancel_v2_owned(continuation: *mut c_void) -> *mut c_void {
    terminate_owned_continuation(continuation, reml_parse_stream_cancel_v2)
}

#[export_name = "reml_std_parse_stream_feeder_error_v2_owned_v3"]
pub extern "C" fn reml_parse_stream_feeder_error_v2_owned(
    continuation: *mut c_void,
) -> *mut c_void {
    terminate_owned_continuation(continuation, reml_parse_stream_feeder_error_v2)
}

#[export_name = "reml_std_parse_stream_continuation_release_v1"]
pub extern "C" fn reml_parse_stream_continuation_release(continuation: *mut c_void) -> bool {
    runtime_stream_continuation_release_any(continuation)
}

#[export_name = "reml_std_parse_stream_config_release_v1"]
pub extern "C" fn reml_parse_stream_config_release(config: *mut c_void) -> bool {
    unsafe { registered_arc_release::<RuntimeStreamConfigHandle>(config, &STREAM_CONFIG_HANDLES) }
}

#[export_name = "reml_std_parse_stream_feeder_release_v1"]
pub extern "C" fn reml_parse_stream_feeder_release(feeder: *mut c_void) -> bool {
    unsafe { registered_arc_release::<RuntimeStreamFeeder>(feeder, &STREAM_FEEDER_HANDLES) }
}

#[export_name = "reml_std_parse_stream_config_retain_v1"]
/// Retains one shared ownership reference to the stream configuration.
///
/// # Safety
///
/// `config` must be a live stream configuration handle from this runtime or null.
pub unsafe extern "C" fn reml_parse_stream_config_retain(config: *mut c_void) {
    let _ = unsafe {
        registered_arc_retain::<RuntimeStreamConfigHandle>(config, &STREAM_CONFIG_HANDLES)
    };
}

#[export_name = "reml_std_parse_stream_config_drop_v1"]
pub extern "C" fn reml_parse_stream_config_drop(config: *mut c_void) {
    let _ = reml_parse_stream_config_release(config);
}

#[export_name = "reml_std_parse_stream_feeder_retain_v1"]
/// Retains one shared ownership reference to the stream feeder.
///
/// # Safety
///
/// `feeder` must be a live stream feeder handle from this runtime or null.
pub unsafe extern "C" fn reml_parse_stream_feeder_retain(feeder: *mut c_void) {
    let _ = unsafe { registered_arc_retain::<RuntimeStreamFeeder>(feeder, &STREAM_FEEDER_HANDLES) };
}

#[export_name = "reml_std_parse_stream_feeder_drop_v1"]
pub extern "C" fn reml_parse_stream_feeder_drop(feeder: *mut c_void) {
    let _ = reml_parse_stream_feeder_release(feeder);
}

#[export_name = "reml_std_parse_stream_outcome_retain_v1"]
/// Retains one shared ownership reference to the stream outcome.
///
/// # Safety
///
/// `outcome` must be a live stream outcome handle from this runtime or null.
pub unsafe extern "C" fn reml_parse_stream_outcome_retain(outcome: *mut c_void) {
    let _ = unsafe {
        registered_arc_retain::<RuntimeStreamOutcomeHandle>(outcome, &STREAM_OUTCOME_HANDLES)
    };
}

#[export_name = "reml_std_parse_stream_outcome_drop_v1"]
pub extern "C" fn reml_parse_stream_outcome_drop(outcome: *mut c_void) {
    let _ = reml_parse_stream_outcome_release(outcome);
}

#[export_name = "reml_std_parse_stream_continuation_drop_v1"]
pub extern "C" fn reml_parse_stream_continuation_drop(continuation: *mut c_void) {
    let _ = runtime_stream_continuation_release_any(continuation);
}

fn runtime_stream_v2_limits(
    handle: &RuntimePlanHandle,
    options: RuntimeStreamV2Config,
) -> (PlanVerifyLimits, PlanExecutionLimits) {
    let mut capabilities = BTreeSet::new();
    if !handle.callbacks().is_empty() {
        capabilities.insert("parse.callback.opaque".into());
    }
    if !handle.values().is_empty() {
        capabilities.insert("parse.value.opaque".into());
    }
    (
        PlanVerifyLimits {
            capabilities,
            ..PlanVerifyLimits::default()
        },
        PlanExecutionLimits {
            max_input_bytes: usize::try_from(options.config.max_total_bytes).unwrap_or(usize::MAX),
            ascii_whitespace_only: options.ascii_whitespace_only.unwrap_or_default(),
            ..PlanExecutionLimits::default()
        },
    )
}

fn runtime_stream_v2_outcome(
    outcome: PlanStreamV2Outcome,
    continuation: Option<u64>,
    handle: &RuntimePlanHandle,
) -> *mut c_void {
    let (status, result, rest, metrics) = match outcome {
        PlanStreamV2Outcome::NeedMore { metrics } => ("need_more", None, Vec::new(), metrics),
        PlanStreamV2Outcome::Complete {
            result,
            rest,
            metrics,
        } => {
            let result_offset = result.offset;
            let projected = project_runtime_plan_result(result, handle.values(), "");
            if !projected.value.is_null() {
                let span = match metrics.text_end {
                    Some(position) => runtime_parse_span_option_ptr_at(position, handle.values()),
                    None => runtime_parse_span_option_ptr(result_offset, handle.values()),
                };
                register_parse_result_span(projected.value, span);
            }
            ("complete", Some(projected), rest, metrics)
        }
        PlanStreamV2Outcome::Backpressure { metrics, .. } => {
            ("backpressure", None, Vec::new(), metrics)
        }
        PlanStreamV2Outcome::Failed { result, metrics } => (
            "failed",
            Some(project_runtime_plan_result(result, handle.values(), "")),
            Vec::new(),
            metrics,
        ),
        PlanStreamV2Outcome::Cancelled { metrics } => ("cancelled", None, Vec::new(), metrics),
    };
    registered_arc_into_ptr(
        RuntimeStreamOutcomeHandle::V2(RuntimeStreamV2Outcome {
            status,
            continuation: Mutex::new(ContinuationClaim::new(continuation)),
            result,
            rest,
            metrics,
            operation_error: None,
        }),
        &STREAM_OUTCOME_HANDLES,
    )
}

fn runtime_stream_v2_error(code: &str) -> *mut c_void {
    runtime_stream_v2_error_with_reason(
        code,
        StreamAccessFailure::Reason(StreamAccessErrorTag::from_operation_code(code)),
    )
}

fn runtime_stream_v2_error_with_reason(code: &str, reason: StreamAccessFailure) -> *mut c_void {
    let diagnostics = parse_error_into_ptr(
        ParseError::new(
            code,
            InputPosition {
                byte: 0,
                line: 1,
                column: 1,
            },
        )
        .with_code(runtime_plan_diagnostic_code(code)),
    ) as *mut c_void;
    registered_arc_into_ptr(
        RuntimeStreamOutcomeHandle::V2(RuntimeStreamV2Outcome {
            status: "failed",
            continuation: Mutex::new(ContinuationClaim::Unavailable),
            result: Some(reml_parse_result_t {
                value: std::ptr::null_mut(),
                diagnostics,
            }),
            rest: Vec::new(),
            metrics: PlanStreamV2Metrics::default(),
            operation_error: Some(reason),
        }),
        &STREAM_OUTCOME_HANDLES,
    )
}

#[export_name = "reml_std_parse_stream_config_v2"]
pub extern "C" fn reml_parse_stream_config_v2(
    window_bytes: i64,
    max_pending_chunk_bytes: i64,
    max_diagnostic_excerpt_bytes: i64,
    max_total_bytes: i64,
    require_eof: bool,
) -> *mut c_void {
    let positive_usize = |value: i64| usize::try_from(value).ok().filter(|value| *value > 0);
    let positive_u64 = |value: i64| u64::try_from(value).ok().filter(|value| *value > 0);
    let Some(config) = positive_usize(window_bytes).and_then(|window_bytes| {
        Some(PlanStreamV2Config {
            window_bytes,
            max_pending_chunk_bytes: positive_usize(max_pending_chunk_bytes)?,
            max_diagnostic_excerpt_bytes: usize::try_from(max_diagnostic_excerpt_bytes).ok()?,
            max_total_bytes: positive_u64(max_total_bytes)?,
        })
    }) else {
        return std::ptr::null_mut();
    };
    if config.validate().is_err() {
        return std::ptr::null_mut();
    }
    registered_arc_into_ptr(
        RuntimeStreamConfigHandle::V2(RuntimeStreamV2Config {
            config,
            require_eof,
            ascii_whitespace_only: None,
        }),
        &STREAM_CONFIG_HANDLES,
    )
}

#[export_name = "reml_std_parse_stream_run_v2_session"]
pub extern "C" fn reml_parse_stream_run_v2_session(
    parser: *mut reml_parse_parser_t,
    feeder: *const c_void,
    config: *const c_void,
) -> *mut c_void {
    crate::callback::propagating(|| {
        let (Some(feeder), Some(config)) =
            (unsafe { runtime_stream_feeder_from_ptr(feeder) }, unsafe {
                runtime_stream_config_v2(config)
            })
        else {
            return runtime_stream_v2_error("parse.stream.argument_invalid");
        };
        if parser.is_null() {
            return runtime_stream_v2_error("parse.stream.argument_invalid");
        }
        let Some(handle) = runtime_plan_from_ptr(parser) else {
            // A parser built from host combinators, such as `token`, has no streaming plan.
            // Report it as a non-streamable plan at start, as the MIR engine does.
            return runtime_stream_v2_outcome(
                reml_parse_plan::stream::unsupported_stream_v2_plan(config.ascii_whitespace_only),
                None,
                &primitive_runtime_plan(PlanNode::Eof),
            );
        };
        start_stream_v2(handle, feeder, config)
    })
}

fn start_stream_v2(
    mut handle: RuntimePlanHandle,
    feeder: RuntimeStreamFeeder,
    config: RuntimeStreamV2Config,
) -> *mut c_void {
    let plan = if config.require_eof {
        compose_binary(
            handle.plan().clone(),
            primitive_runtime_plan(PlanNode::Eof).into_plan(),
            |left, right| PlanNode::SkipRight { left, right },
        )
    } else {
        handle.plan().clone()
    };
    let (verify_limits, execution_limits) = runtime_stream_v2_limits(&handle, config);
    let Ok(mut session) =
        PlanStreamV2Session::new_owned(plan, verify_limits, execution_limits, config.config)
    else {
        return runtime_stream_v2_outcome(
            reml_parse_plan::stream::unsupported_stream_v2_plan(config.ascii_whitespace_only),
            None,
            &handle,
        );
    };
    let Ok(outcome) = session.feed(
        &feeder.chunk,
        &mut RuntimePlanCallbackHost::from_handle(&mut handle),
    ) else {
        return runtime_stream_v2_error("parse.stream.state_invalid");
    };
    if crate::callback::panicked() {
        return std::ptr::null_mut();
    }
    match outcome {
        PlanStreamV2Outcome::NeedMore { .. } if feeder.finished => {
            let Ok(finished) =
                session.finish(&mut RuntimePlanCallbackHost::from_handle(&mut handle))
            else {
                return runtime_stream_v2_error("parse.stream.state_invalid");
            };
            if crate::callback::panicked() {
                return std::ptr::null_mut();
            }
            runtime_stream_v2_outcome(finished, None, &handle)
        }
        PlanStreamV2Outcome::NeedMore { .. } | PlanStreamV2Outcome::Backpressure { .. } => {
            register_start_stream_v2(session, handle, feeder.byte_input, outcome)
        }
        _ => runtime_stream_v2_outcome(outcome, None, &handle),
    }
}

fn register_start_stream_v2(
    session: PlanStreamV2Session<'static>,
    handle: RuntimePlanHandle,
    byte_input: bool,
    outcome: PlanStreamV2Outcome,
) -> *mut c_void {
    let id = PARSE_STREAM_IDENTITY.fetch_add(1, Ordering::Relaxed);
    parse_streams_v2()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .insert(
            id,
            RuntimeParseStreamV2Session {
                session,
                handle,
                byte_input,
            },
        );
    runtime_stream_v2_outcome(outcome, Some(id), &primitive_runtime_plan(PlanNode::Eof))
}

#[cfg(test)]
pub extern "C" fn reml_parse_stream_continuation_v2(outcome: *const c_void) -> *mut c_void {
    let Ok(outcome) = checked_stream_outcome(outcome, 2) else {
        return std::ptr::null_mut();
    };
    outcome
        .take_continuation()
        .map(|id| {
            runtime_stream_continuation_into_ptr(RuntimeStreamContinuationHandle::V2(
                RuntimeStreamV2Continuation { id },
            ))
        })
        .unwrap_or(std::ptr::null_mut())
}

fn runtime_parse_stream_v2_resume_chunk(id: u64, more: &[u8], byte_input: bool) -> *mut c_void {
    let Some(mut state) = parse_streams_v2()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .remove(&id)
    else {
        return runtime_stream_v2_error("parse.stream.stale_continuation");
    };
    if state.byte_input != byte_input {
        parse_streams_v2()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(id, state);
        return runtime_stream_v2_error("parse.stream.input_mode_mismatch");
    }
    let Ok(outcome) = state.session.feed(
        more,
        &mut RuntimePlanCallbackHost::from_handle(&mut state.handle),
    ) else {
        return runtime_stream_v2_error("parse.stream.state_invalid");
    };
    if crate::callback::panicked() {
        return std::ptr::null_mut();
    }
    if matches!(
        outcome,
        PlanStreamV2Outcome::NeedMore { .. } | PlanStreamV2Outcome::Backpressure { .. }
    ) {
        let placeholder = state.handle.clone();
        parse_streams_v2()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(id, state);
        runtime_stream_v2_outcome(outcome, None, &placeholder)
    } else {
        runtime_stream_v2_outcome(outcome, None, &state.handle)
    }
}

#[export_name = "reml_std_parse_stream_resume_v2"]
pub extern "C" fn reml_parse_stream_resume_v2(
    continuation: *const c_void,
    more: reml_string_t,
) -> *mut c_void {
    crate::callback::propagating(|| {
        let id = match checked_stream_id(continuation, 2) {
            Ok(id) => id,
            Err(reason) => {
                return runtime_stream_v2_error_with_reason("parse.stream.argument_invalid", reason)
            }
        };
        let Ok(more) = string_from_ptr_checked(&more) else {
            return runtime_stream_v2_error("parse.stream.argument_invalid");
        };
        runtime_parse_stream_v2_resume_chunk(id, more.as_bytes(), false)
    })
}

#[export_name = "reml_std_parse_stream_resume_bytes_v2"]
pub extern "C" fn reml_parse_stream_resume_bytes_v2(
    continuation: *const c_void,
    more: *mut c_void,
) -> *mut c_void {
    crate::callback::propagating(|| {
        let id = match checked_stream_id(continuation, 2) {
            Ok(id) => id,
            Err(reason) => {
                return runtime_stream_v2_error_with_reason("parse.stream.argument_invalid", reason)
            }
        };
        if more.is_null() {
            return runtime_stream_v2_error("parse.stream.argument_invalid");
        }
        let Ok(more) = (unsafe { crate::net_bytes_from_value(more) }) else {
            return runtime_stream_v2_error("parse.binary.input_invalid");
        };
        runtime_parse_stream_v2_resume_chunk(id, &more, true)
    })
}

#[export_name = "reml_std_parse_stream_finish_v2"]
pub extern "C" fn reml_parse_stream_finish_v2(continuation: *const c_void) -> *mut c_void {
    crate::callback::propagating(|| {
        let id = match checked_stream_id(continuation, 2) {
            Ok(id) => id,
            Err(reason) => {
                return runtime_stream_v2_error_with_reason("parse.stream.argument_invalid", reason)
            }
        };
        let Some(mut state) = parse_streams_v2()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .remove(&id)
        else {
            return runtime_stream_v2_error("parse.stream.stale_continuation");
        };
        let Ok(outcome) = state
            .session
            .finish(&mut RuntimePlanCallbackHost::from_handle(&mut state.handle))
        else {
            return runtime_stream_v2_error("parse.stream.state_invalid");
        };
        if crate::callback::panicked() {
            return std::ptr::null_mut();
        }
        runtime_stream_v2_outcome(outcome, None, &state.handle)
    })
}

#[export_name = "reml_std_parse_stream_cancel_v2"]
pub extern "C" fn reml_parse_stream_cancel_v2(continuation: *const c_void) -> *mut c_void {
    let id = match checked_stream_id(continuation, 2) {
        Ok(id) => id,
        Err(reason) => {
            return runtime_stream_v2_error_with_reason("parse.stream.argument_invalid", reason)
        }
    };
    let Some(mut state) = parse_streams_v2()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .remove(&id)
    else {
        return runtime_stream_v2_error("parse.stream.stale_continuation");
    };
    let Ok(outcome) = state.session.cancel() else {
        return runtime_stream_v2_error("parse.stream.state_invalid");
    };
    runtime_stream_v2_outcome(outcome, None, &state.handle)
}

#[export_name = "reml_std_parse_stream_feeder_error_v2"]
pub extern "C" fn reml_parse_stream_feeder_error_v2(continuation: *const c_void) -> *mut c_void {
    let id = match checked_stream_id(continuation, 2) {
        Ok(id) => id,
        Err(reason) => {
            return runtime_stream_v2_error_with_reason("parse.stream.argument_invalid", reason)
        }
    };
    let Some(mut state) = parse_streams_v2()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .remove(&id)
    else {
        return runtime_stream_v2_error("parse.stream.stale_continuation");
    };
    let Ok(outcome) = state.session.feeder_error() else {
        return runtime_stream_v2_error("parse.stream.state_invalid");
    };
    runtime_stream_v2_outcome(outcome, None, &state.handle)
}

#[export_name = "reml_std_parse_stream_status_v2"]
pub extern "C" fn reml_parse_stream_status_v2(outcome: *const c_void) -> reml_string_t {
    let Some(outcome) = (unsafe { runtime_stream_outcome_handle(outcome) }) else {
        return string_value_from_str("failed");
    };
    match &*outcome {
        RuntimeStreamOutcomeHandle::V1(_) => string_value_from_str("failed"),
        RuntimeStreamOutcomeHandle::V2(outcome) => string_value_from_str(outcome.status),
    }
}

#[export_name = "reml_std_parse_stream_to_result_v2"]
pub extern "C" fn reml_parse_stream_to_result_v2(outcome: *const c_void) -> reml_parse_result_t {
    let Some(outcome) = (unsafe { runtime_stream_outcome_handle(outcome) }) else {
        return reml_parse_result_t {
            value: std::ptr::null_mut(),
            diagnostics: std::ptr::null_mut(),
        };
    };
    let RuntimeStreamOutcomeHandle::V2(outcome) = &*outcome else {
        return reml_parse_result_t {
            value: std::ptr::null_mut(),
            diagnostics: std::ptr::null_mut(),
        };
    };
    let result = outcome
        .result
        .as_ref()
        .map(|result| reml_parse_result_t {
            value: result.value,
            diagnostics: result.diagnostics,
        })
        .unwrap_or(reml_parse_result_t {
            value: std::ptr::null_mut(),
            diagnostics: std::ptr::null_mut(),
        });
    reml_parse_result_retain(result);
    result
}

#[export_name = "reml_std_parse_stream_rest_v2"]
pub extern "C" fn reml_parse_stream_rest_v2(outcome: *const c_void) -> *mut c_void {
    let Some(outcome) = (unsafe { runtime_stream_outcome_handle(outcome) }) else {
        return std::ptr::null_mut();
    };
    match &*outcome {
        RuntimeStreamOutcomeHandle::V1(_) => std::ptr::null_mut(),
        RuntimeStreamOutcomeHandle::V2(outcome) => unsafe { crate::net_box_bytes(&outcome.rest) },
    }
}

#[export_name = "reml_std_parse_stream_received_bytes_v2"]
pub extern "C" fn reml_parse_stream_received_bytes_v2(outcome: *const c_void) -> i64 {
    let Some(outcome) = (unsafe { runtime_stream_outcome_handle(outcome) }) else {
        return -1;
    };
    match &*outcome {
        RuntimeStreamOutcomeHandle::V1(_) => -1,
        RuntimeStreamOutcomeHandle::V2(outcome) => {
            i64::try_from(outcome.metrics.received_bytes).unwrap_or(-1)
        }
    }
}

#[export_name = "reml_std_parse_stream_received_bytes_checked_v2"]
pub extern "C" fn reml_parse_stream_received_bytes_checked_v2(
    outcome: *const c_void,
) -> *mut c_void {
    checked_stream_count(outcome, |metrics| metrics.received_bytes)
}

#[export_name = "reml_std_parse_stream_reclaimed_bytes_checked_v2"]
pub extern "C" fn reml_parse_stream_reclaimed_bytes_checked_v2(
    outcome: *const c_void,
) -> *mut c_void {
    checked_stream_count(outcome, |metrics| metrics.reclaimed_bytes)
}

fn checked_stream_count(
    outcome: *const c_void,
    count: impl FnOnce(&PlanStreamV2Metrics) -> u64,
) -> *mut c_void {
    let outcome = match checked_stream_outcome(outcome, 2) {
        Ok(outcome) => outcome,
        Err(reason) => return stream_access_error(reason),
    };
    let RuntimeStreamOutcomeHandle::V2(outcome) = &*outcome else {
        unreachable!("generation 2 has been validated");
    };
    if let Some(reason) = outcome.operation_error {
        return stream_access_error(reason);
    }
    let Ok(bytes) = i64::try_from(count(&outcome.metrics)) else {
        return stream_access_error(StreamAccessFailure::Reason(
            StreamAccessErrorTag::CounterOutOfRange,
        ));
    };
    unsafe { reml_result_ok_payload(reml_box_i64(bytes)) }
}

#[export_name = "reml_std_parse_stream_reclaimed_bytes_v2"]
pub extern "C" fn reml_parse_stream_reclaimed_bytes_v2(outcome: *const c_void) -> i64 {
    let Some(outcome) = (unsafe { runtime_stream_outcome_handle(outcome) }) else {
        return -1;
    };
    match &*outcome {
        RuntimeStreamOutcomeHandle::V1(_) => -1,
        RuntimeStreamOutcomeHandle::V2(outcome) => {
            i64::try_from(outcome.metrics.reclaimed_bytes).unwrap_or(-1)
        }
    }
}

#[export_name = "reml_std_parse_stream_outcome_release_v2"]
pub extern "C" fn reml_parse_stream_outcome_release_v2(outcome: *mut c_void) -> bool {
    unsafe {
        registered_arc_release::<RuntimeStreamOutcomeHandle>(outcome, &STREAM_OUTCOME_HANDLES)
    }
}

#[export_name = "reml_std_parse_stream_continuation_release_v2"]
pub extern "C" fn reml_parse_stream_continuation_release_v2(continuation: *mut c_void) -> bool {
    runtime_stream_continuation_release_any(continuation)
}

#[export_name = "reml_std_parse_stream_config_release_v2"]
pub extern "C" fn reml_parse_stream_config_release_v2(config: *mut c_void) -> bool {
    unsafe { registered_arc_release::<RuntimeStreamConfigHandle>(config, &STREAM_CONFIG_HANDLES) }
}

fn streaming_runtime_unavailable_result(api: &str) -> reml_parse_result_t {
    let message = format!(
        "runtime.capability.unavailable: {api} requires experimental std.parse.stream runtime"
    );
    let diagnostics = parse_error_into_ptr(ParseError::new(
        message,
        InputPosition {
            byte: 0,
            line: 1,
            column: 1,
        },
    )) as *mut c_void;
    reml_parse_result_t {
        value: std::ptr::null_mut(),
        diagnostics,
    }
}

/// Streaming entry point guarded by the experimental capability check.
///
/// # Notes
///
/// - Returns a capability diagnostic when the runtime lacks the Feeder and Continuation ABI.
#[export_name = "reml_std_parse_run_stream"]
pub extern "C" fn reml_parse_run_stream(
    _parser: *mut reml_parse_parser_t,
    _feeder: *mut c_void,
    _streaming_config: *mut c_void,
) -> reml_parse_result_t {
    let _ = (_parser, _feeder, _streaming_config);
    streaming_runtime_unavailable_result("reml_std_parse_run_stream")
}

/// Versioned envelope that represents streaming capability failure in its status.
#[export_name = "reml_std_parse_run_stream_v2"]
pub extern "C" fn reml_parse_run_stream_v2(
    parser: *mut reml_parse_parser_t,
    feeder: *mut c_void,
    streaming_config: *mut c_void,
) -> reml_parse_result_v2_t {
    let result = reml_parse_run_stream(parser, feeder, streaming_config);
    reml_parse_result_v2_t {
        abi_version: 2,
        status: reml_parse_status_t::CapabilityUnavailable,
        value: result.value,
        diagnostics: result.diagnostics,
        diagnostic_count: usize::from(!result.diagnostics.is_null()),
    }
}

/// Streaming resume entry point guarded by the experimental capability check.
///
/// # Notes
///
/// - Returns a capability diagnostic when the runtime lacks the Feeder and Continuation ABI.
#[export_name = "reml_std_parse_resume"]
pub extern "C" fn reml_parse_resume(
    _continuation: *mut c_void,
    _more: *const reml_string_t,
) -> reml_parse_result_t {
    let _ = (_continuation, _more);
    streaming_runtime_unavailable_result("reml_std_parse_resume")
}
#[cfg(test)]
pub(super) struct StreamOutcomeInspection {
    owner: Arc<RuntimeStreamOutcomeHandle>,
}
#[cfg(test)]
impl StreamOutcomeInspection {
    pub(super) fn pending_v1_id(&self) -> Option<u64> {
        let RuntimeStreamOutcomeHandle::V1(outcome) = &*self.owner else {
            return None;
        };
        let claim = *outcome
            .continuation
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match claim {
            ContinuationClaim::Available(id) => Some(id),
            ContinuationClaim::Taken | ContinuationClaim::Unavailable => None,
        }
    }
}
#[cfg(test)]
pub(super) unsafe fn inspect_stream_outcome(ptr: *const c_void) -> Option<StreamOutcomeInspection> {
    unsafe { runtime_stream_outcome_handle(ptr) }.map(|owner| StreamOutcomeInspection { owner })
}
#[cfg(test)]
pub(super) fn stream_v1_is_active(id: u64) -> bool {
    parse_streams()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .contains_key(&id)
}

#[cfg(test)]
#[path = "stream_tests.rs"]
mod tests;
