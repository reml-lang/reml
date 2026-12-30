use crate::operations::adt_payload;
use super::*;
use crate::value::channel::ChannelDirection;
use crate::value::storage::StorageError;
use reml_api_ids::{ASSERTION_MISMATCH, ASSERTION_MISMATCH_KEY};
use reml_mir::MirLoopAction;

mod iteration;
pub(crate) mod named_operations;
mod resource;
pub(crate) mod scheduler;
pub(crate) mod scoped_io;

pub(crate) struct FallbackParserBudget {
    limits: PlanExecutionLimits,
    invocations: u64,
    depth: usize,
    backtracks: u64,
    recovered: u64,
    failure: Option<PlanEnvelope>,
}

impl FallbackParserBudget {
    fn enter(&mut self, offset: usize) -> Result<(), MirDiagnostic> {
        self.invocations = self.invocations.saturating_add(1);
        let depth = self.depth.saturating_add(1);
        if self.invocations > self.limits.max_steps {
            return Err(self.exceeded(
                "parse.resource.step_limit",
                "max_steps",
                self.invocations,
                offset,
            ));
        }
        if depth > self.limits.max_call_depth {
            return Err(self.exceeded(
                "parse.resource.depth_limit",
                "max_depth",
                depth as u64,
                offset,
            ));
        }
        if self.invocations > self.limits.max_ast_nodes {
            return Err(self.exceeded(
                "parser.budget.ast_nodes",
                "max_ast_nodes",
                self.invocations,
                offset,
            ));
        }
        self.depth = depth;
        Ok(())
    }

    fn exceeded(
        &mut self,
        code: &'static str,
        key: &str,
        used: u64,
        offset: usize,
    ) -> MirDiagnostic {
        let failure = self.limits.execution_failure(code, key, used, offset);
        let message = render_diagnostics_human(&failure.diagnostics);
        self.failure = Some(failure);
        MirDiagnostic::new(code, message)
    }
}

#[derive(Clone, Copy)]
struct CallSite {
    function: usize,
    expression: usize,
    callee: usize,
}

#[derive(Clone, Copy)]
enum LoopHead {
    Always,
    Boolean(usize),
    MatchTarget(usize),
}

fn borrow_storage_argument(value: &mut MirValue, ty: &str) -> Result<(), StorageError> {
    if !ty.starts_with('&') {
        return Ok(());
    }
    let write = ty.starts_with("&write ");
    match value {
        MirValue::Slot(slot) => *slot = slot.borrow_for_call(write)?,
        MirValue::Buffer(buffer) => *buffer = buffer.borrow_for_call(write)?,
        MirValue::Queue(queue) => *queue = queue.borrow_for_call(write)?,
        MirValue::ReadView(view) => *view = view.borrow_for_call(false)?,
        MirValue::Table(table) => *table = table.borrow_for_call(write)?,
        _ => {}
    }
    Ok(())
}

enum ScopeJoin {
    Complete,
    TimedOut,
    Failed(MirValue),
}

enum FrameCompletion {
    Function(Option<String>),
    Handler,
}

fn test_result_failure(value: &MirValue) -> Option<MirDiagnostic> {
    let MirValue::Constructor { name, args } = value else {
        return None;
    };
    if constructor_leaf(name) != "Err" {
        return None;
    }
    if let [MirValue::Record(fields)] = args.as_slice() {
        if let (Some(MirValue::String(code)), Some(MirValue::String(message))) =
            (fields.get("code"), fields.get("message"))
        {
            return Some(MirDiagnostic::new(code.clone(), message.clone()));
        }
    }
    Some(MirDiagnostic::new(
        "test.execution.invalid_failure_value",
        "テストから返された TestFailure の形式が不正です",
    ))
}

#[derive(Clone, Debug)]
pub(super) struct HostIoFailure {
    pub(super) kind: &'static str,
    pub(super) message: String,
}

impl HostIoFailure {
    fn new(kind: &'static str, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    fn from_io(error: std::io::Error) -> Self {
        let kind = match error.kind() {
            std::io::ErrorKind::NotFound => "NotFound",
            std::io::ErrorKind::PermissionDenied => "PermissionDenied",
            std::io::ErrorKind::ConnectionRefused => "ConnectionRefused",
            std::io::ErrorKind::InvalidInput | std::io::ErrorKind::InvalidData => "InvalidInput",
            std::io::ErrorKind::TimedOut => "TimedOut",
            std::io::ErrorKind::WriteZero => "WriteZero",
            std::io::ErrorKind::BrokenPipe => "BrokenPipe",
            std::io::ErrorKind::Interrupted => "Interrupted",
            std::io::ErrorKind::UnexpectedEof => "UnexpectedEof",
            std::io::ErrorKind::OutOfMemory => "OutOfMemory",
            std::io::ErrorKind::Unsupported => "UnsupportedPlatform",
            _ => "InvalidInput",
        };
        Self::new(kind, error.to_string())
    }
}

pub(super) fn decode_mir_text(
    bytes: Vec<u8>,
    max_input_bytes: u64,
    options: MirTextDecodeOptions,
) -> Result<String, HostIoFailure> {
    use scoped_io::{decode_reader, DecodeReaderError};
    use std::io::Read as _;

    check_read_text_input_size(bytes.len() as u64, max_input_bytes)?;
    let mut input = bytes.as_slice();
    let chunk_size = options.buffer_size.max(256) as usize;
    let output_limit = options
        .max_output_bytes
        .unwrap_or(usize::MAX as u128)
        .min(usize::MAX as u128) as usize;
    decode_reader(
        |buffer| input.read(buffer).map_err(HostIoFailure::from_io),
        options,
        chunk_size,
        output_limit,
    )
    .map_err(|error| match error {
        DecodeReaderError::Read(error) => error,
        DecodeReaderError::MissingBom => {
            HostIoFailure::new("InvalidInput", "read_text requires a UTF-8 BOM")
        }
        DecodeReaderError::InvalidUtf8(offset) => HostIoFailure::new(
            "InvalidInput",
            format!("read_text found invalid UTF-8 at byte {offset}"),
        ),
        DecodeReaderError::Limit => HostIoFailure::new(
            "LimitExceeded",
            "read_text decoded output exceeds max_output_bytes",
        ),
    })
}

fn check_read_text_input_size(length: u64, max_input_bytes: u64) -> Result<(), HostIoFailure> {
    if length > max_input_bytes {
        return Err(HostIoFailure::new(
            "LimitExceeded",
            "read_text input exceeds max_input_bytes",
        ));
    }
    Ok(())
}

fn captured_output(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes)
        .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned())
}

fn mir_stream_operation_error(generation: i128, reason: MirValue) -> MirValue {
    MirValue::Record(BTreeMap::from([
        ("generation".into(), MirValue::Int(generation)),
        ("operation_error".into(), reason),
        ("status".into(), MirValue::String("failed".into())),
    ]))
}

fn mir_stream_reason(tag: reml_contracts::stdlib::v3::StreamAccessErrorTag) -> MirValue {
    adt(tag.constructor(), Vec::new())
}

fn mir_stream_continuation(state: MirParseStream) -> MirValue {
    let constructor = match state {
        MirParseStream::V1(_) => "Continuation",
        MirParseStream::V2(_) => "ContinuationV2",
    };
    let continuation =
        MirValue::ParseContinuation(MirParseContinuation(Rc::new(RefCell::new(Some(state)))));
    MirValue::Ref(MirRef(Rc::new(RefCell::new(adt(
        constructor,
        vec![continuation],
    )))))
}

impl Machine<'_> {
    fn execute_shared_parse_plan(
        &mut self,
        plan_json: &str,
        input: &str,
    ) -> Result<String, MirDiagnostic> {
        let plan = serde_json::from_str::<ParserPlan>(plan_json).map_err(|error| {
            MirDiagnostic::new(
                "execution.mir.parse_plan_decode_failed",
                format!("cannot decode parser plan: {error}"),
            )
        })?;
        let verify_limits = PlanVerifyLimits {
            capabilities: self.options.capabilities.clone(),
            ..PlanVerifyLimits::default()
        };
        let execution_limits = PlanExecutionLimits {
            max_input_bytes: usize::try_from(self.options.budget.max_allocation_bytes)
                .unwrap_or(usize::MAX),
            max_steps: self
                .options
                .budget
                .max_steps
                .saturating_sub(self.usage.steps),
            max_call_depth: self.options.budget.max_call_depth,
            max_diagnostics: 1_024,
            max_repeat_items: 1_000_000,
            max_expected_items: 128,
            max_context_depth: 64,
            max_recovery_scan: 1024 * 1024,
            recovery_enabled: true,
            ascii_whitespace_only: false,
            ..Default::default()
        };
        let mut host = MirPlanCallbackHost {
            machine: self,
            closures: BTreeMap::new(),
        };
        let result = execute_parse_plan(&plan, input, &verify_limits, &execution_limits, &mut host);
        serde_json::to_string(&result).map_err(|error| {
            MirDiagnostic::new(
                "execution.mir.parse_plan_encode_failed",
                format!("cannot encode parser result: {error}"),
            )
        })
    }
}

/// `parser.name(args)` を `std.parse.name(parser, args)` として評価するメソッド。
///
/// 対象は LLVM バックエンドの `resolve_inline_parse_method_kind` に合わせる。
/// `map`・`and_then`・`then`・`or`・`skip_l`・`skip_r` は呼び出し側で直接組み立てる。
fn parser_method_operation(method: &str) -> Option<&'static str> {
    Some(match method {
        "cut" => "std.parse.cut",
        "attempt" => "std.parse.attempt",
        "trace" => "std.parse.trace",
        "opt" => "std.parse.opt",
        "many" => "std.parse.many",
        "many1" => "std.parse.many1",
        "repeat" => "std.parse.repeat",
        "sep_by" | "sepBy" => "std.parse.sep_by",
        "sep_by1" | "sepBy1" => "std.parse.sep_by1",
        "many_till" | "manyTill" => "std.parse.many_till",
        "between" => "std.parse.between",
        "preceded" => "std.parse.preceded",
        "terminated" => "std.parse.terminated",
        "delimited" => "std.parse.delimited",
        "recover" => "std.parse.recover",
        "recover_with_default" => "std.parse.recover_with_default",
        "recover_until" => "std.parse.recover_until",
        "recover_with_insert" => "std.parse.recover_with_insert",
        "recover_with_context" => "std.parse.recover_with_context",
        "recover_missing" => "std.parse.recovery.recover_missing",
        "panic_until" => "std.parse.recovery.panic_until",
        "panic_block" => "std.parse.recovery.panic_block",
        "lookahead" => "std.parse.lookahead",
        "not_followed_by" | "notFollowedBy" => "std.parse.not_followed_by",
        "chainl1" => "std.parse.chainl1",
        "chainr1" => "std.parse.chainr1",
        "spanned" => "std.parse.spanned",
        "span" => "std.parse.span",
        _ => return None,
    })
}

fn execution_graph_callable_symbol(callable_id: &str) -> Option<&str> {
    if callable_id.starts_with("std:") || callable_id.starts_with("synthetic:") {
        return None;
    }
    callable_id.rsplit("::").next()
}

pub(super) fn validate_execution_graph_callables(
    graph: &ValidatedExecutionGraph,
    function_indices: &HashMap<String, usize>,
    functions: &[ExecutableFunction],
) -> Result<(), MirDiagnostic> {
    for node in &graph.graph().nodes {
        let symbol = execution_graph_callable_symbol(&node.callable_id).ok_or_else(|| {
            MirDiagnostic::new(
                "execution.graph.callable_unsupported",
                format!(
                    "node `{}` callable is not executable: {}",
                    node.id, node.callable_id
                ),
            )
        })?;
        let function = function_indices.get(symbol).copied().ok_or_else(|| {
            MirDiagnostic::new(
                "execution.graph.callable_unresolved",
                format!(
                    "node `{}` callable is unresolved: {}",
                    node.id, node.callable_id
                ),
            )
        })?;
        let expected = node.input_ports.len();
        let actual = functions[function].wire.params.len();
        if actual != expected {
            return Err(MirDiagnostic::new(
                "execution.graph.callable_arity_mismatch",
                format!(
                    "node `{}` callable expects {actual} arguments but graph has {expected} inputs",
                    node.id
                ),
            ));
        }
    }
    Ok(())
}

fn execution_graph_handle(
    callables: Vec<String>,
    fail_on_error: bool,
    graph_id: Option<String>,
) -> MirValue {
    MirValue::Constructor {
        name: "@ExecutionGraphPlan".into(),
        args: vec![
            MirValue::Array(callables.into_iter().map(MirValue::String).collect()),
            MirValue::Bool(fail_on_error),
            graph_id.map_or_else(
                || MirValue::Constructor {
                    name: "None".into(),
                    args: Vec::new(),
                },
                |graph_id| MirValue::Constructor {
                    name: "Some".into(),
                    args: vec![MirValue::String(graph_id)],
                },
            ),
        ],
    }
}

fn execution_graph_handle_parts(value: &MirValue) -> Option<(Vec<&str>, bool, Option<&str>)> {
    let MirValue::Constructor { name, args } = value else {
        return None;
    };
    let [MirValue::Array(callables), MirValue::Bool(fail_on_error), graph_id] = args.as_slice()
    else {
        return None;
    };
    if name != "@ExecutionGraphPlan" {
        return None;
    }
    let callables = callables
        .iter()
        .map(|value| match value {
            MirValue::String(value) => Some(value.as_str()),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    let graph_id = match graph_id {
        MirValue::Constructor { name, args }
            if constructor_leaf(name) == "None" && args.is_empty() =>
        {
            None
        }
        MirValue::Constructor { name, args } if constructor_leaf(name) == "Some" => {
            match args.as_slice() {
                [MirValue::String(graph_id)] => Some(graph_id.as_str()),
                _ => return None,
            }
        }
        _ => return None,
    };
    Some((callables, *fail_on_error, graph_id))
}

fn execution_graph_callback_symbol(value: &MirValue) -> Option<String> {
    let MirValue::String(value) = value else {
        return None;
    };
    value.strip_prefix("@callable:").map(str::to_owned)
}

fn error_callback_path(id: StdApiId) -> Option<&'static str> {
    const OPTION_AND_THEN: StdApiId = StdApiId::from_canonical_path("std.errors.option.and_then");
    const RESULT_AND_THEN: StdApiId = StdApiId::from_canonical_path("std.errors.result.and_then");
    const MAP_ERROR: StdApiId = StdApiId::from_canonical_path("std.errors.result.map_error");
    match id {
        OPTION_AND_THEN => Some("std.errors.option.and_then"),
        RESULT_AND_THEN => Some("std.errors.result.and_then"),
        MAP_ERROR => Some("std.errors.result.map_error"),
        _ => None,
    }
}

fn collection_update_path(id: StdApiId) -> Option<&'static str> {
    use reml_contracts::stdlib::v3::{MAP_UPDATE, TABLE_UPDATE};
    [MAP_UPDATE, TABLE_UPDATE]
        .into_iter()
        .find(|path| id == StdApiId::from_canonical_path(path))
}

fn plan_builder_value(id: u64) -> MirValue {
    MirValue::Constructor {
        name: "@PlanBuilder".into(),
        args: vec![MirValue::UInt(id.into())],
    }
}

fn plan_builder_id(value: &MirValue) -> Option<u64> {
    match value {
        MirValue::Constructor { name, args } if name == "@PlanBuilder" => match args.as_slice() {
            [MirValue::UInt(id)] => u64::try_from(*id).ok(),
            _ => None,
        },
        _ => None,
    }
}

fn plan_node_value(handle: &ExecutionGraphNodeHandle) -> MirValue {
    MirValue::Constructor {
        name: "@PlanNode".into(),
        args: vec![MirValue::Record(BTreeMap::from([
            ("graph_id".into(), MirValue::String(handle.graph_id.clone())),
            (
                "generation".into(),
                MirValue::UInt(handle.generation.into()),
            ),
            ("node_id".into(), MirValue::String(handle.node_id.clone())),
        ]))],
    }
}

fn plan_node_handle(value: &MirValue) -> Option<ExecutionGraphNodeHandle> {
    let MirValue::Constructor { name, args } = value else {
        return None;
    };
    let [MirValue::Record(fields)] = args.as_slice() else {
        return None;
    };
    if name != "@PlanNode" {
        return None;
    }
    Some(ExecutionGraphNodeHandle {
        graph_id: match fields.get("graph_id")? {
            MirValue::String(value) => value.clone(),
            _ => return None,
        },
        generation: match fields.get("generation")? {
            MirValue::UInt(value) => u64::try_from(*value).ok()?,
            _ => return None,
        },
        node_id: match fields.get("node_id")? {
            MirValue::String(value) => value.clone(),
            _ => return None,
        },
    })
}

fn plan_port_value(handle: &ExecutionGraphPortHandle) -> MirValue {
    MirValue::Constructor {
        name: match handle.direction {
            ExecutionGraphPortDirection::Input => "@InputPort",
            ExecutionGraphPortDirection::Output => "@OutputPort",
        }
        .into(),
        args: vec![MirValue::Record(BTreeMap::from([
            ("graph_id".into(), MirValue::String(handle.graph_id.clone())),
            (
                "generation".into(),
                MirValue::UInt(handle.generation.into()),
            ),
            ("port_id".into(), MirValue::String(handle.port_id.clone())),
            ("type_id".into(), MirValue::String(handle.type_id.clone())),
        ]))],
    }
}

fn plan_port_handle(value: &MirValue) -> Option<ExecutionGraphPortHandle> {
    let MirValue::Constructor { name, args } = value else {
        return None;
    };
    let [MirValue::Record(fields)] = args.as_slice() else {
        return None;
    };
    let direction = match name.as_str() {
        "@InputPort" => ExecutionGraphPortDirection::Input,
        "@OutputPort" => ExecutionGraphPortDirection::Output,
        _ => return None,
    };
    Some(ExecutionGraphPortHandle {
        graph_id: match fields.get("graph_id")? {
            MirValue::String(value) => value.clone(),
            _ => return None,
        },
        generation: match fields.get("generation")? {
            MirValue::UInt(value) => u64::try_from(*value).ok()?,
            _ => return None,
        },
        port_id: match fields.get("port_id")? {
            MirValue::String(value) => value.clone(),
            _ => return None,
        },
        direction,
        type_id: match fields.get("type_id")? {
            MirValue::String(value) => value.clone(),
            _ => return None,
        },
    })
}

fn execution_graph_definition_error(
    errors: &[reml_contracts::execution_graph::ExecutionGraphValidationError],
) -> MirValue {
    let name = match errors.first().map(|error| error.code) {
        Some("plan.handle.foreign_graph") => "ForeignGraph",
        Some("plan.handle.stale") => "StaleHandle",
        Some("plan.capacity.invalid") => "InvalidCapacity",
        Some("plan.topology.unsupported_fan_in") => "UnsupportedFanIn",
        Some("plan.topology.unsupported_fan_out") => "UnsupportedFanOut",
        Some("plan.graph.unconnected_input") => "UnconnectedInput",
        Some("plan.graph.cycle") => "Cycle",
        Some("plan.port.unknown") => "UnknownNode",
        _ => "UnsupportedTopology",
    };
    MirValue::Constructor {
        name: name.into(),
        args: Vec::new(),
    }
}

fn generic_argument(label: &str, constructor: &str) -> Option<String> {
    let start = label.find(&format!("{constructor}<"))? + constructor.len() + 1;
    let mut depth = 0usize;
    for (offset, character) in label[start..].char_indices() {
        match character {
            '<' => depth += 1,
            '>' if depth == 0 => return Some(label[start..start + offset].trim().to_owned()),
            '>' => depth -= 1,
            _ => {}
        }
    }
    None
}

pub(super) fn validate_plan_run_options(
    value: &MirValue,
) -> Result<reml_contracts::resource_limits::ResourceLimitSet, MirDiagnostic> {
    let MirValue::Record(options) = value else {
        return Err(MirDiagnostic::new(
            "execution.graph.setting_unsupported",
            "PlanRunOptions must be a record",
        ));
    };
    let (Some(MirValue::Record(execution)), Some(MirValue::Record(resources))) =
        (options.get("execution"), options.get("resources"))
    else {
        return Err(MirDiagnostic::new(
            "execution.graph.setting_unsupported",
            "PlanRunOptions requires execution and resources",
        ));
    };
    for (field, expected) in [
        ("strategy", "Serial"),
        ("error", "FailFast"),
        ("scheduling", "Auto"),
        ("backpressure", "Block"),
    ] {
        let actual = execution.get(field);
        if !matches!(actual, Some(MirValue::Constructor { name, args }) if args.is_empty() && constructor_leaf(name) == expected)
        {
            let setting = format!("execution.{field}");
            let actual = actual.map(|value| match value {
                MirValue::Constructor { name, .. } => constructor_leaf(name).to_owned(),
                value => value.display(),
            });
            let displayed = actual.as_deref().unwrap_or("未指定");
            return Err(MirDiagnostic::new(
                "execution.graph.setting_unsupported",
                format!("MIRで `{setting}` に指定できる値は `{expected}` です。現在の値は `{displayed}` です。"),
            )
            .with_detail("setting", setting)
            .with_detail("expected", expected)
            .with_detail("actual", serde_json::json!(actual)));
        }
    }
    let (Some(memory), Some(cpu), Some(MirValue::Map(annotations))) = (
        resources.get("memory"),
        resources.get("cpu"),
        resources.get("annotations"),
    ) else {
        return Err(MirDiagnostic::new(
            "execution.graph.setting_unsupported",
            "PlanRunOptions requires memory, CPU, and annotations",
        ));
    };
    if !annotations.is_empty() {
        return Err(MirDiagnostic::new(
            "execution.graph.setting_unsupported",
            "MIR graph execution has no provider for resource annotations",
        )
        .with_detail("setting", "resources.annotations")
        .with_detail("expected_count", 0)
        .with_detail("actual_count", annotations.len()));
    }
    named_operations::concurrency_resource::resource_set(memory, cpu).map_err(|error| {
        MirDiagnostic::new("execution.graph.resource_denied", error.to_string())
            .with_detail("reason", error.name())
    })
}

fn execution_graph_error_value(diagnostic: &MirDiagnostic) -> MirValue {
    let variant = if diagnostic.message.as_ref() == "execution cancelled" {
        "Cancelled"
    } else if diagnostic.code.as_ref() == "execution.mir.budget_exhausted" {
        "BudgetExceeded"
    } else if matches!(
        diagnostic.code.as_ref(),
        "execution.graph.resource_denied"
            | "execution.capability.denied"
            | "execution.capability.stage_insufficient"
    ) {
        "ResourceDenied"
    } else {
        "NodeFailed"
    };
    MirValue::Constructor {
        name: variant.into(),
        args: if variant == "NodeFailed" {
            vec![MirValue::Record(BTreeMap::from([
                (
                    "code".into(),
                    MirValue::String(diagnostic.code.as_ref().to_owned()),
                ),
                (
                    "message".into(),
                    MirValue::String(diagnostic.message.as_ref().to_owned()),
                ),
            ]))]
        } else {
            Vec::new()
        },
    }
}

fn graph_diagnostic(diagnostic: MirDiagnostic, graph_id: &str, stage: &str) -> MirDiagnostic {
    diagnostic
        .with_detail("graph_id", graph_id)
        .with_detail("stage", stage)
}

impl<'a> Machine<'a> {
    fn audit_graph_diagnostic(&mut self, diagnostic: &MirDiagnostic) {
        let Some(graph_id) = diagnostic.details.get("graph_id") else {
            return;
        };
        self.resource_audit.push(serde_json::json!({
            "event": "execution.graph.diagnostic",
            "code": diagnostic.code,
            "stage": diagnostic.details.get("stage"),
            "graph_id": graph_id,
            "details": diagnostic.details,
        }));
    }

    fn require_capability(
        &self,
        id: &str,
        required: CapabilityStage,
        subject: std::fmt::Arguments<'_>,
    ) -> Result<(), MirDiagnostic> {
        match self.options.capability_stage(id) {
            None => Err(MirDiagnostic::new(
                "execution.capability.denied",
                format!("{subject} の実行に必要な権限 `{id}`（要求 Stage `{}`）が付与されていません。", required.as_str()),
            )
            .with_detail("capability", id)
            .with_detail("required_stage", required.as_str())),
            Some(actual) if actual < required => Err(MirDiagnostic::new(
                "execution.capability.stage_insufficient",
                format!("{subject} の実行時権限 `{id}`に必要な Stage は `{}` です。付与された Stage は `{}` です。", required.as_str(), actual.as_str()),
            )
            .with_detail("capability", id)
            .with_detail("required_stage", required.as_str())
            .with_detail("actual_stage", actual.as_str())),
            Some(_) => Ok(()),
        }
    }

    fn check_function_capabilities(
        &self,
        function: &MirFunctionEnvelope<MirWireExpr>,
    ) -> Result<(), MirDiagnostic> {
        for requirement in &function.capability_requirements {
            let id = requirement
                .id
                .as_deref()
                .expect("MIR の読み込み時に権限 ID を検証済み");
            let required = CapabilityStage::parse(&requirement.stage)
                .expect("MIR の読み込み時に要求 Stage を検証済み");
            self.require_capability(id, required, format_args!("関数 `{}`", function.name))?;
        }
        Ok(())
    }

    fn check_graph_capabilities(
        &self,
        graph: &ValidatedExecutionGraph,
    ) -> Result<(), MirDiagnostic> {
        let graph = graph.graph();
        for requirement in &graph.required_capabilities {
            let required = CapabilityStage::parse(&requirement.minimum_stage).ok_or_else(|| {
                MirDiagnostic::new(
                    "execution.graph.capability_stage_invalid",
                    format!(
                        "要求 Stage `{}` を認識できません。",
                        requirement.minimum_stage
                    ),
                )
                .with_detail("capability", requirement.id.as_str())
                .with_detail("minimum_stage", requirement.minimum_stage.as_str())
            })?;
            self.require_capability(
                &requirement.id,
                required,
                format_args!("実行グラフ `{}`", graph.graph_id),
            )?;
        }
        for node in &graph.nodes {
            let symbol = execution_graph_callable_symbol(&node.callable_id)
                .expect("callable validated at MIR load");
            let function = &self.program.functions[self.program.function_indices[symbol]].wire;
            self.check_function_capabilities(function)
                .map_err(|diagnostic| {
                    diagnostic
                        .with_detail("node_id", node.id.as_str())
                        .with_detail("node_span", serde_json::json!(node.span))
                        .with_detail("function", function.name.as_str())
                })?;
        }
        Ok(())
    }

    fn resolve_execution_graph_handle(
        &self,
        value: &MirValue,
    ) -> Result<(String, bool), MirDiagnostic> {
        let (callables, fail_on_error, preferred_graph_id) = execution_graph_handle_parts(value)
            .ok_or_else(|| {
                MirDiagnostic::new(
                    "execution.graph.handle_invalid",
                    "value is not a validated execution graph handle",
                )
            })?;
        let matches_graph = |graph: &&ValidatedExecutionGraph| {
            graph.graph().nodes.len() == callables.len()
                && graph
                    .graph()
                    .nodes
                    .iter()
                    .zip(&callables)
                    .all(|(node, callable)| {
                        execution_graph_callable_symbol(&node.callable_id) == Some(*callable)
                    })
        };
        if let Some(graph_id) = preferred_graph_id {
            let graph = self
                .dynamic_execution_graphs
                .get(graph_id)
                .or_else(|| self.program.execution_graphs.get(graph_id))
                .ok_or_else(|| {
                    MirDiagnostic::new(
                        "execution.graph.unresolved",
                        format!("validated MIR graph is unresolved: {graph_id}"),
                    )
                })?;
            if !matches_graph(&graph) {
                return Err(MirDiagnostic::new(
                    "execution.graph.handle_invalid",
                    "plan handle callables do not match its validated MIR graph",
                ));
            }
            return Ok((graph_id.to_owned(), fail_on_error));
        }
        let mut matches = self
            .program
            .execution_graphs
            .iter()
            .filter(|(_, graph)| matches_graph(graph));
        let Some((graph_id, _)) = matches.next() else {
            return Err(MirDiagnostic::new(
                "execution.graph.unresolved",
                "no validated MIR graph matches the plan handle",
            ));
        };
        if matches.next().is_some() {
            return Err(MirDiagnostic::new(
                "execution.graph.handle_ambiguous",
                "multiple validated MIR graphs match the plan handle",
            ));
        }
        Ok((graph_id.clone(), fail_on_error))
    }

    fn execution_graph_id_at_call_site(
        &self,
        function: usize,
        expr: &MirWireExpr,
    ) -> Option<String> {
        let span = expr.span.as_ref()?;
        let owner = &self.program.functions[function].wire.name;
        let suffix = format!("::{owner}#plan:{}-{}", span.start, span.end);
        let local = format!("{owner}#plan:{}-{}", span.start, span.end);
        self.program
            .execution_graphs
            .keys()
            .find(|graph_id| graph_id.ends_with(&suffix) || graph_id.as_str() == local)
            .cloned()
    }

    pub(super) fn resource_leaks(&mut self) -> ResourceLeakSummary {
        self.close_dropped_io_handles();
        ResourceLeakSummary {
            io_handles: self.active_io_handles.len(),
            pending_tasks: self.pending_task_count(),
            task_scopes: self.task_scopes.len(),
            streams: self.streams.len(),
            channels: self.channels.len()
                + self
                    .channel_owners
                    .iter()
                    .filter(|channel| channel.strong_count() > 0)
                    .count(),
            actor_systems: self.actor_systems.len(),
            actors: self.actors.len(),
        }
    }

    pub(super) fn new(program: &'a ExecutableMirProgram, options: InterpreterOptions) -> Self {
        Self {
            program,
            options,
            profiler: None,
            frames: Vec::new(),
            globals: BTreeMap::new(),
            initializing_module_bindings: HashSet::new(),
            usage: ResourceUsage::default(),
            operation_events: Vec::new(),
            emitted_diagnostics: Vec::new(),
            resource_audit: Vec::new(),
            assertions: Vec::new(),
            advanced_test_events: Vec::new(),
            generated_test_groups: [0; 2],
            report_child_cases: false,
            on_child_test_start: None,
            started: Instant::now(),
            trace: Vec::new(),
            breakpoints: Vec::new(),
            stdout: Vec::new(),
            stderr: Vec::new(),
            stdout_failed: false,
            closure_generation: 0,
            cleanup_mode: false,
            cleanup_started: None,
            cleanup_exhausted: false,
            effect_handlers: Vec::new(),
            next_effect_handler_id: 0,
            source_generator_depth: 0,
            next_diagnostic_builder_id: 0,
            next_parse_do_bind_id: 0,
            parse_do_bind_states: HashMap::new(),
            finished_diagnostic_builders: HashSet::new(),
            next_io_handle_id: 0,
            active_io_handles: HashMap::new(),
            dropped_io_handles: Rc::new(RefCell::new(Vec::new())),
            scoped_effect_io_handles: HashMap::new(),
            next_task_id: 0,
            pending_tasks: HashMap::new(),
            scheduler: scheduler::Scheduler::default(),
            cancelled_tasks: HashMap::new(),
            joined_task_ids: HashSet::new(),
            next_task_scope_id: 0,
            task_scopes: HashMap::new(),
            task_scope_tokens: HashMap::new(),
            next_stream_id: 0,
            streams: HashMap::new(),
            next_channel_id: 0,
            channel_owners: Vec::new(),
            channels: HashMap::new(),
            next_actor_system_id: 0,
            actor_systems: HashSet::new(),
            next_actor_id: 0,
            actors: HashMap::new(),
            next_actor_context_id: 0,
            actor_contexts: HashMap::new(),
            parser_recovery_profile: ParserRecoveryProfile::default(),
            fallback_parser_budget: None,
            next_execution_graph_builder_id: 0,
            execution_graph_builders: HashMap::new(),
            dynamic_execution_graphs: HashMap::new(),
        }
    }

    pub(super) fn run(
        mut self,
        entry: &str,
        args: Vec<MirValue>,
        test_harness: bool,
    ) -> InterpreterOutcome {
        self.scheduler.enabled = true;
        let result = self
            .initialize_module_bindings()
            .and_then(|()| self.invoke_entry(entry, args));
        let result = self.drive_scheduler(result.map(Flow::Continue));
        let result = Self::value_from_flow(result);
        // `main` が `Err` を返した実行は失敗にする。
        let main_error = match &result {
            Ok(value)
                if entry == "main"
                    && self
                        .program
                        .entry_return_type(entry)
                        .is_some_and(|ty| ty.starts_with("Result<")) =>
            {
                adt_payload(value, "Err")
            }
            _ => None,
        };
        if let Some(error) = &main_error {
            let detail = match error {
                Some(MirValue::String(text)) => format!(":\n{text}"),
                _ => String::new(),
            };
            self.stderr
                .extend_from_slice(format!("error: main returned Err{detail}\n").as_bytes());
        }
        // `main` が返した文字列は標準出力へ表示する。
        if entry == "main" && self.program.entry_return_type(entry) == Some("Str") {
            if let Ok(MirValue::String(text)) = &result {
                self.print_stdio("stdout", text.as_bytes(), true);
            }
        }
        // 試験では、回収されていないタスクを `test.execution.resource_leak` として報告する。
        let result = match result {
            Ok(value) if !test_harness => self.finish_spawned_tasks().map(|()| value),
            result => result,
        };
        let (value, lexer_observation, cst_observation, exit_status, diagnostic) = match result {
            Ok(value) => {
                let lexer_observation = lexer_output_observation(&value);
                let cst_observation = cst_output_observation(&value);
                let exit = match value {
                    MirValue::Int(value) => i32::try_from(value).ok(),
                    MirValue::UInt(value) => i32::try_from(value).ok(),
                    MirValue::Unit => Some(0),
                    _ => Some(0),
                };
                let diagnostic = test_harness.then(|| test_result_failure(&value)).flatten();
                (
                    Some(value.display()),
                    lexer_observation,
                    cst_observation,
                    if diagnostic.is_some() || main_error.is_some() {
                        Some(1)
                    } else if self.stdout_failed && exit == Some(0) {
                        Some(1)
                    } else {
                        exit
                    },
                    diagnostic,
                )
            }
            Err(mut diagnostic) => {
                self.attach_stack(&mut diagnostic);
                (None, None, None, None, Some(diagnostic))
            }
        };
        let resource_leaks = self.resource_leaks();
        InterpreterOutcome {
            value,
            lexer_observation,
            cst_observation,
            exit_status,
            stdout: captured_output(self.stdout),
            stderr: captured_output(self.stderr),
            diagnostic,
            usage: self.usage,
            resource_leaks,
            operations: self.operation_events,
            emitted_diagnostics: self.emitted_diagnostics,
            resource_audit: self.resource_audit,
            assertions: self.assertions,
            advanced_test_events: self.advanced_test_events,
            trace: self.trace,
            breakpoints: self.breakpoints,
            profile: self.options.profile,
            interpreter_version: MIR_INTERPRETER_VERSION,
        }
    }

    pub(super) fn evaluate_const(mut self, entry: &str) -> Result<MirValue, MirDiagnostic> {
        self.invoke_entry(entry, Vec::new())
            .map_err(|mut diagnostic| {
                self.attach_stack(&mut diagnostic);
                diagnostic
            })
    }

    fn invoke_entry(
        &mut self,
        entry: &str,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let index = self
            .program
            .function_indices
            .get(entry)
            .copied()
            .ok_or_else(|| {
                MirDiagnostic::new(
                    "execution.mir.function_unresolved",
                    format!("entry function is unresolved: {entry}"),
                )
            })?;
        self.call_function(index, args)
    }

    pub(super) fn run_execution_graph(
        mut self,
        graph_id: &str,
        input: MirValue,
    ) -> InterpreterOutcome {
        let result = self
            .initialize_module_bindings()
            .and_then(|()| self.execute_execution_graph(graph_id, input, false));
        let (value, exit_status, diagnostic) = match result {
            Ok(value) => {
                let exit = match value {
                    MirValue::Int(value) => i32::try_from(value).ok(),
                    MirValue::UInt(value) => i32::try_from(value).ok(),
                    MirValue::Unit => Some(0),
                    _ => Some(0),
                };
                let exit = if self.stdout_failed && exit == Some(0) {
                    Some(1)
                } else {
                    exit
                };
                (Some(value.display()), exit, None)
            }
            Err(mut diagnostic) => {
                self.audit_graph_diagnostic(&diagnostic);
                self.attach_stack(&mut diagnostic);
                (None, None, Some(diagnostic))
            }
        };
        let resource_leaks = self.resource_leaks();
        InterpreterOutcome {
            value,
            lexer_observation: None,
            cst_observation: None,
            exit_status,
            stdout: captured_output(self.stdout),
            stderr: captured_output(self.stderr),
            diagnostic,
            usage: self.usage,
            resource_leaks,
            operations: self.operation_events,
            emitted_diagnostics: self.emitted_diagnostics,
            resource_audit: self.resource_audit,
            assertions: self.assertions,
            advanced_test_events: self.advanced_test_events,
            trace: self.trace,
            breakpoints: self.breakpoints,
            profile: self.options.profile,
            interpreter_version: MIR_INTERPRETER_VERSION,
        }
    }

    pub(super) fn execute_execution_graph(
        &mut self,
        graph_id: &str,
        input: MirValue,
        fail_on_error: bool,
    ) -> Result<MirValue, MirDiagnostic> {
        let graph = self
            .dynamic_execution_graphs
            .get(graph_id)
            .or_else(|| self.program.execution_graphs.get(graph_id))
            .cloned()
            .ok_or_else(|| {
                graph_diagnostic(
                    MirDiagnostic::new(
                        "execution.graph.unresolved",
                        format!("execution graph is unresolved: {graph_id}"),
                    ),
                    graph_id,
                    "preflight",
                )
            })?;
        self.check_graph_capabilities(&graph)
            .map_err(|diagnostic| graph_diagnostic(diagnostic, graph_id, "preflight"))?;
        if graph.graph().capture == ExecutionGraphCapture::SingleUse
            && !self
                .program
                .used_single_use_graphs
                .borrow_mut()
                .insert(graph_id.to_owned())
        {
            return Err(graph_diagnostic(
                MirDiagnostic::new(
                    "execution.graph.single_use_consumed",
                    format!("single-use execution graph was already run: {graph_id}"),
                ),
                graph_id,
                "preflight",
            ));
        }

        self.next_task_scope_id = self.next_task_scope_id.saturating_add(1);
        let scope_id = self.next_task_scope_id;
        self.task_scopes.insert(scope_id, Vec::new());
        let mut channels_by_target = HashMap::new();
        for edge in graph
            .graph()
            .edges
            .iter()
            .filter(|edge| edge.kind == ExecutionGraphEdgeKind::Data)
        {
            self.next_channel_id = self.next_channel_id.saturating_add(1);
            let channel_id = self.next_channel_id;
            self.channels.insert(
                channel_id,
                MirChannelState {
                    capacity: edge.capacity.unwrap_or(1) as usize,
                    queue: VecDeque::new(),
                    closed: false,
                },
            );
            channels_by_target.insert(edge.target.clone(), channel_id);
            if edge.source == graph.graph().input_port {
                self.channels
                    .get_mut(&channel_id)
                    .expect("new execution graph channel")
                    .queue
                    .push_back(input.clone());
            }
        }

        let result = (|| {
            let mut outputs = HashMap::<String, MirValue>::new();
            for node_id in graph.topological_order() {
                let node = graph.node(node_id).expect("validated execution graph node");
                let at_node = |diagnostic: MirDiagnostic| {
                    diagnostic
                        .with_detail("node_id", node.id.as_str())
                        .with_detail("node_span", serde_json::json!(node.span))
                };
                self.safe_point().map_err(at_node)?;
                let symbol = execution_graph_callable_symbol(&node.callable_id)
                    .expect("callable validated at MIR load");
                let function = self.program.function_indices[symbol];
                let mut args = Vec::with_capacity(node.input_ports.len());
                for port in &node.input_ports {
                    let channel_id = channels_by_target.get(port).ok_or_else(|| {
                        MirDiagnostic::new(
                            "execution.graph.input_missing",
                            format!("node `{}` input `{port}` has no data edge", node.id),
                        )
                    })?;
                    let channel = self.channels.get_mut(channel_id).expect("graph channel");
                    args.push(channel.queue.pop_front().ok_or_else(|| {
                        MirDiagnostic::new(
                            "execution.graph.channel_empty",
                            format!("node `{}` input `{port}` is empty", node.id),
                        )
                    })?);
                }
                self.operation_events.push(MirOperationEvent {
                    sequence: self.operation_events.len() as u64 + 1,
                    operation_path: format!("execution_graph.{graph_id}.node.{}", node.id),
                    engine: "mir",
                    stage: "execute",
                    status: "started",
                    task_id: None,
                    scope_id: Some(scope_id),
                    phase: Some("node_start".into()),
                    reason: None,
                    pending_count: Some(self.pending_tasks.len()),
                });
                let segment = self.profiler.as_ref().and_then(|profiler| {
                    profiler.start_segment(graph_id, &node.id, symbol)
                });
                let result = self.call_function(function, args);
                drop(segment);
                let value = match result {
                    Ok(value) => value,
                    Err(error) => {
                        self.operation_events.push(MirOperationEvent {
                            sequence: self.operation_events.len() as u64 + 1,
                            operation_path: format!("execution_graph.{graph_id}.node.{}", node.id),
                            engine: "mir",
                            stage: "execute",
                            status: "failed",
                            task_id: None,
                            scope_id: Some(scope_id),
                            phase: Some("node_terminal".into()),
                            reason: Some(error.code.as_ref().to_owned()),
                            pending_count: Some(self.pending_tasks.len()),
                        });
                        return Err(at_node(error).with_detail("function", symbol));
                    }
                };
                if fail_on_error
                    && matches!(&value, MirValue::Constructor { name, .. } if constructor_leaf(name) == "Err")
                {
                    return Err(MirDiagnostic::new(
                        "execution.graph.node_failed",
                        format!("node `{}` returned Err", node.id),
                    )
                    .with_detail("graph_id", graph_id)
                    .with_detail("node_id", node.id.clone()));
                }
                outputs.insert(node.output_port.clone(), value.clone());
                if let Some(edge) = graph.outgoing_data_edge(&node.output_port) {
                    let channel_id = channels_by_target[&edge.target];
                    let channel = self.channels.get_mut(&channel_id).expect("graph channel");
                    if channel.queue.len() >= channel.capacity {
                        return Err(MirDiagnostic::new(
                            "execution.graph.channel_capacity",
                            format!("channel {} -> {} is full", edge.source, edge.target),
                        ));
                    }
                    channel.queue.push_back(value);
                }
                self.operation_events.push(MirOperationEvent {
                    sequence: self.operation_events.len() as u64 + 1,
                    operation_path: format!("execution_graph.{graph_id}.node.{}", node.id),
                    engine: "mir",
                    stage: "execute",
                    status: "success",
                    task_id: None,
                    scope_id: Some(scope_id),
                    phase: Some("node_terminal".into()),
                    reason: None,
                    pending_count: Some(self.pending_tasks.len()),
                });
            }
            if graph.graph().output_port == graph.graph().input_port {
                Ok(input)
            } else {
                outputs.remove(&graph.graph().output_port).ok_or_else(|| {
                    MirDiagnostic::new(
                        "execution.graph.output_missing",
                        format!("graph output is missing: {}", graph.graph().output_port),
                    )
                })
            }
        })();

        for channel in channels_by_target.values() {
            self.channels.remove(channel);
        }
        self.close_task_scope(scope_id);
        result.map_err(|diagnostic| {
            graph_diagnostic(diagnostic, graph_id, "execute").with_detail("scope_id", scope_id)
        })
    }

    pub(super) fn call_function(
        &mut self,
        index: usize,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        if self.frames.len() >= self.options.budget.max_call_depth {
            return Err(self.budget_error("call_depth"));
        }
        let function = &self.program.functions[index].wire;
        self.check_function_capabilities(function)?;
        if function.params.len() != args.len() {
            return Err(MirDiagnostic::new(
                "execution.mir.control_invalid",
                format!(
                    "{} expects {} arguments, got {}",
                    function.name,
                    function.params.len(),
                    args.len()
                ),
            ));
        }
        let locals = function
            .params
            .iter()
            .zip(args)
            .map(|(parameter, value)| (parameter.name.clone(), Rc::new(RefCell::new(value))))
            .collect();
        self.frames.push(Frame {
            function: index,
            locals,
            current_expr: None,
            resumption: None,
        });
        self.update_profile_stack();
        self.usage.peak_call_depth = self.usage.peak_call_depth.max(self.frames.len());
        self.emit(TraceEventKind::Call, None, Some(function.name.clone()));
        let flow = self.eval_expr_in_position(index, function.body, true);
        let result =
            self.finish_frame(flow, FrameCompletion::Function(Some(function.name.clone())));
        Self::value_from_flow(result)
    }

    fn initialize_module_bindings(&mut self) -> Result<(), MirDiagnostic> {
        for binding in &self.program.module_bindings {
            self.initialize_module_binding(binding)?;
        }
        Ok(())
    }

    fn initialize_module_binding(
        &mut self,
        binding: &MirModuleBinding,
    ) -> Result<Slot, MirDiagnostic> {
        if let Some(slot) = self.globals.get(&binding.name) {
            return Ok(slot.clone());
        }
        let index = self
            .program
            .function_indices
            .get(&binding.function)
            .copied()
            .ok_or_else(|| {
                MirDiagnostic::new(
                    "execution.mir.function_unresolved",
                    format!(
                        "module binding function is unresolved: {}",
                        binding.function
                    ),
                )
            })?;
        if !self
            .initializing_module_bindings
            .insert(binding.name.clone())
        {
            return Err(MirDiagnostic::new(
                reml_mir::MODULE_INITIALIZATION_CYCLE,
                reml_mir::module_initialization_reentry(&binding.name),
            ));
        }
        let result = self.call_function(index, Vec::new());
        let result = if self.scheduler.enabled {
            let flow = self.drive_scheduler(result.map(Flow::Continue));
            Self::value_from_flow(flow)
        } else {
            result
        };
        self.initializing_module_bindings.remove(&binding.name);
        let slot = Rc::new(RefCell::new(result?));
        self.globals.insert(binding.name.clone(), slot.clone());
        Ok(slot)
    }

    fn pending_module_binding(&self, name: &str) -> Option<&'a MirModuleBinding> {
        if self.initializing_module_bindings.is_empty() {
            return None;
        }
        self.program
            .module_bindings
            .iter()
            .find(|binding| binding.name == name)
    }

    fn lookup_value_slot(&mut self, name: &str) -> Result<Option<Slot>, MirDiagnostic> {
        if let Some(slot) = self.lookup_slot(name) {
            return Ok(Some(slot));
        }
        self.pending_module_binding(name)
            .map(|binding| self.initialize_module_binding(binding))
            .transpose()
    }

    fn eval_expr(&mut self, function_index: usize, expr_id: usize) -> Result<Flow, MirDiagnostic> {
        self.eval_expr_in_position(function_index, expr_id, false)
    }

    fn eval_expr_in_position(
        &mut self,
        function_index: usize,
        expr_id: usize,
        return_position: bool,
    ) -> Evaluation {
        self.safe_point()?;
        let function = &self.program.functions[function_index];
        let expr = function
            .expr_indices
            .get(&expr_id)
            .map(|index| &function.wire.exprs[*index])
            .ok_or_else(|| {
                MirDiagnostic::new(
                    "execution.mir.expr_unresolved",
                    format!("expression {expr_id} is unresolved"),
                )
            })?
            .clone();
        if let Some(frame) = self.frames.last_mut() {
            frame.current_expr = Some(expr_id);
        }
        self.maybe_breakpoint(&expr)?;
        self.emit(TraceEventKind::Enter, Some(&expr), None);
        let result = self.eval_expr_kind(function_index, &expr, return_position);
        self.after_evaluation(result, move |machine, result| {
            machine.emit(TraceEventKind::Leave, Some(&expr), None);
            result
        })
    }

    fn normalize_flow(result: Evaluation) -> Evaluation {
        match result {
            Err(mut error) => match error.control.take() {
                Some(control) => Ok(match *control {
                    ControlTransfer::Loop(action) => Flow::Loop(action),
                    ControlTransfer::BreakValue(value) => Flow::BreakValue(value),
                    ControlTransfer::Return(value) => Flow::Return(value),
                    ControlTransfer::Propagate(value) => Flow::Propagate(value),
                    ControlTransfer::EffectAbort { handler_id, value } => {
                        Flow::EffectAbort { handler_id, value }
                    }
                    ControlTransfer::Suspended(suspension) => Flow::Suspended(suspension),
                }),
                None => Err(error),
            },
            result => result,
        }
    }

    fn after_evaluation(
        &mut self,
        result: Evaluation,
        next: impl FnOnce(&mut Machine<'_>, Evaluation) -> Evaluation + 'static,
    ) -> Evaluation {
        match Self::normalize_flow(result) {
            Ok(Flow::Suspended(suspension)) => Ok(Flow::Suspended(suspension.wrap(
                move |machine, resume, input| {
                    let result = resume(machine, input);
                    machine.after_evaluation(result, next)
                },
            ))),
            result => next(self, result),
        }
    }

    fn after_value(
        &mut self,
        result: Evaluation,
        next: impl FnOnce(&mut Machine<'_>, MirValue) -> Evaluation + 'static,
    ) -> Evaluation {
        self.after_evaluation(result, move |machine, result| match result? {
            Flow::Continue(value) => next(machine, value),
            flow => Ok(flow),
        })
    }

    fn eval_operand(
        &mut self,
        function: usize,
        operand: usize,
        next: impl FnOnce(&mut Machine<'_>, MirValue) -> Evaluation + 'static,
    ) -> Evaluation {
        let result = self.eval_expr(function, operand);
        self.after_value(result, next)
    }

    fn eval_operands(
        &mut self,
        function: usize,
        operands: &[usize],
        mut values: Vec<MirValue>,
        next: impl FnOnce(&mut Machine<'_>, Vec<MirValue>) -> Evaluation + 'static,
    ) -> Evaluation {
        for (index, operand) in operands.iter().enumerate() {
            let result = self.eval_expr(function, *operand);
            match result {
                Ok(Flow::Continue(value)) => values.push(value),
                Ok(Flow::Suspended(suspension)) => {
                    let remaining = operands[index + 1..].to_vec();
                    return self.after_value(
                        Ok(Flow::Suspended(suspension)),
                        move |machine, value| {
                            values.push(value);
                            machine.eval_operands(function, &remaining, values, next)
                        },
                    );
                }
                result => return result,
            }
        }
        next(self, values)
    }

    fn finish_frame(&mut self, flow: Evaluation, completion: FrameCompletion) -> Evaluation {
        match Self::normalize_flow(flow) {
            Ok(Flow::Suspended(suspension)) => {
                let frame = self.frames.pop().expect("関数の実行フレームがある");
                self.update_profile_stack();
                Ok(Flow::Suspended(suspension.wrap(
                    move |machine, resume, input| {
                        if machine.frames.len() >= machine.options.budget.max_call_depth {
                            return Err(machine.budget_error("call_depth"));
                        }
                        machine.frames.push(frame);
                        machine.update_profile_stack();
                        machine.usage.peak_call_depth =
                            machine.usage.peak_call_depth.max(machine.frames.len());
                        let flow = resume(machine, input);
                        machine.finish_frame(flow, completion)
                    },
                )))
            }
            result => match completion {
                FrameCompletion::Function(name) => {
                    if let Some(name) = name {
                        self.emit(TraceEventKind::Return, None, Some(name));
                    }
                    self.frames.pop();
                    self.update_profile_stack();
                    self.close_dropped_io_handles();
                    match result? {
                        Flow::Return(value) | Flow::Propagate(value) => Ok(Flow::Continue(value)),
                        Flow::Loop(_) | Flow::BreakValue(_) => Err(MirDiagnostic::new(
                            "execution.mir.loop_boundary",
                            "loop control escaped its callable",
                        )),
                        flow => Ok(flow),
                    }
                }
                FrameCompletion::Handler => {
                    self.frames.pop();
                    self.update_profile_stack();
                    self.close_dropped_io_handles();
                    result
                }
            },
        }
    }

    fn eval_expr_kind(
        &mut self,
        function_index: usize,
        expr: &MirWireExpr,
        return_position: bool,
    ) -> Result<Flow, MirDiagnostic> {
        match &expr.kind {
            MirWireExprKind::Record { fields, .. } => {
                let ids = fields.iter().map(|field| field.value).collect::<Vec<_>>();
                let names = fields
                    .iter()
                    .map(|field| field.name.clone())
                    .collect::<Vec<_>>();
                self.eval_operands(
                    function_index,
                    &ids,
                    Vec::with_capacity(ids.len()),
                    move |machine, values| {
                        machine
                            .allocate(MirValue::Record(names.into_iter().zip(values).collect()))
                            .map(Flow::Continue)
                    },
                )
            }
            MirWireExprKind::Tuple { elements } | MirWireExprKind::Array { elements } => {
                let is_array = matches!(expr.kind, MirWireExprKind::Array { .. });
                self.eval_operands(
                    function_index,
                    elements,
                    Vec::with_capacity(elements.len()),
                    move |machine, values| {
                        let value = if is_array {
                            MirValue::Array(values)
                        } else {
                            MirValue::Tuple(values)
                        };
                        machine.allocate(value).map(Flow::Continue)
                    },
                )
            }
            MirWireExprKind::ArrayRepeat { value, length } => {
                let length = *length;
                let value = self.eval_expr(function_index, *value);
                self.after_value(value, move |machine, value| {
                    // 予算を超える長さでは、要素を並べる前に止める。
                    let bytes = value.estimated_bytes().saturating_mul(length);
                    resource::charge_allocation(
                        &mut machine.usage,
                        machine.options.budget.max_allocation_bytes,
                        bytes,
                    )?;
                    let length = usize::try_from(length)
                        .map_err(|_| machine.budget_error("allocation_overflow"))?;
                    Ok(Flow::Continue(MirValue::Array(vec![value; length])))
                })
            }
            MirWireExprKind::Literal { value } => {
                let mut value = self.eval_literal_value(function_index, expr, value)?;
                if let MirValue::Int(integer) = value {
                    if reml_analysis_model::fixed_integer_semantics::FixedIntegerType::from_type_token(
                        &expr.ty,
                    )
                    .is_some_and(|ty| !ty.signed)
                    {
                        value = MirValue::UInt(u128::try_from(integer).map_err(|_| {
                            at_expr(
                                &self.program.functions[function_index].wire.name,
                                expr,
                                "execution.mir.type_contract_missing",
                                "符号なし整数リテラルが負です",
                            )
                        })?);
                    }
                }
                self.allocate(value).map(Flow::Continue)
            }
            MirWireExprKind::Identifier { ident } => {
                let name = json_name(ident).ok_or_else(|| {
                    at_expr(
                        &self.program.functions[function_index].wire.name,
                        expr,
                        "execution.mir.control_invalid",
                        "identifier name is missing",
                    )
                })?;
                if let Some(target) = reml_contracts::target_layout::c_struct::description_target(&name) {
                    let layout = self.program.c_struct_layout_values.get(target).ok_or_else(|| {
                        at_expr(&self.program.functions[function_index].wire.name, expr,
                            "execution.mir.layout_target_unavailable",
                            "配置記述には実行ターゲットのデータレイアウトが必要です。")
                    })?;
                    let fields = layout.fields.iter().map(|field| {
                        MirValue::Record(BTreeMap::from([
                            ("name".into(), MirValue::String(field.name.clone())),
                            ("offset".into(), MirValue::Int(field.offset.into())),
                            ("ty".into(), MirValue::String(field.ty.clone())),
                        ]))
                    }).collect();
                    let value = MirValue::Record(BTreeMap::from([
                        ("align".into(), MirValue::UInt(layout.alignment.into())),
                        ("fields".into(), MirValue::Array(fields)),
                        ("name".into(), MirValue::String(layout.name.clone())),
                        ("size".into(), MirValue::UInt(layout.size.into())),
                    ]));
                    return self.allocate(value).map(Flow::Continue);
                }
                if let Some(value) = self.program.memory_layout_values.get(&name) {
                    if expr.ty == "MemoryOffset" {
                        return Ok(Flow::Continue(MirValue::Int((*value).into())));
                    }
                    return Ok(Flow::Continue(MirValue::UInt((*value).into())));
                }
                if reml_contracts::target_layout::MemoryLayoutQuery::parse(&name).is_some() {
                    return Err(at_expr(
                        &self.program.functions[function_index].wire.name,
                        expr,
                        "execution.mir.layout_target_unavailable",
                        "レイアウト問い合わせには、実行ターゲットのデータレイアウトが必要です。",
                    ));
                }
                if let Some(id) = expr.std_api_id.filter(|_| !expr.ty.contains("->")) {
                    let canonical = canonical_value_path(id).ok_or_else(|| {
                        at_expr(
                            &self.program.functions[function_index].wire.name,
                            expr,
                            "execution.mir.operation_unresolved",
                            "non-callable StdApiId is absent from the canonical manifest",
                        )
                    })?;
                    self.call_named_operation(function_index, expr, &canonical, Vec::new())
                        .map(Flow::Continue)
                } else if let Some(slot) = self.lookup_value_slot(&name)? {
                    let value = self.read_owned_slot(
                        function_index,
                        expr,
                        &name,
                        &slot,
                        expr.ty.starts_with('&'),
                    )?;
                    let value = match value {
                        MirValue::SharedString(value) => {
                            MirValue::String(value.as_str().to_owned())
                        }
                        value => value,
                    };
                    Ok(Flow::Continue(value))
                } else if self.program.function_indices.contains_key(&name)
                    || expr.std_api_id.is_some()
                    || is_registered_std_operation(&name)
                    || name == "internal.std.parse.plan.run_json"
                {
                    let name = expr
                        .std_api_id
                        .and_then(error_callback_path)
                        .unwrap_or(&name);
                    Ok(Flow::Continue(MirValue::String(format!(
                        "@callable:{name}"
                    ))))
                } else if let Some(name) = self.program.constructor_identity(&expr.ty, &name) {
                    Ok(Flow::Continue(MirValue::Constructor {
                        name,
                        args: Vec::new(),
                    }))
                } else {
                    Err(at_expr(
                        &self.program.functions[function_index].wire.name,
                        expr,
                        "execution.mir.function_unresolved",
                        format!("identifier is unresolved: {name}"),
                    ))
                }
            }
            MirWireExprKind::Block {
                statements,
                tail,
                defers,
                defer_lifo,
            } => self.eval_block(
                function_index,
                statements,
                *tail,
                defers,
                defer_lifo,
                return_position,
            ),
            MirWireExprKind::Binary {
                operator,
                left,
                right,
            } => {
                if operator == reml_mir::SUM_PLACE_READ {
                    return self.eval_expr(function_index, *left);
                }
                let (left, right, expr_id) = (*left, *right, expr.id);
                let operator = operator.clone();
                self.eval_operand(function_index, left, move |machine, left| {
                    if operator == "&&" && left == MirValue::Bool(false) {
                        return Ok(Flow::Continue(MirValue::Bool(false)));
                    }
                    if operator == "||" && left == MirValue::Bool(true) {
                        return Ok(Flow::Continue(MirValue::Bool(true)));
                    }
                    machine.eval_operand(function_index, right, move |machine, right| {
                        let expr = machine.expr(function_index, expr_id)?;
                        binary(&operator, left, right, &expr.ty)
                            .map(Flow::Continue)
                            .map_err(|message| {
                                machine.expr_error(
                                    function_index,
                                    expr_id,
                                    "execution.program.panic",
                                    message,
                                )
                            })
                    })
                })
            }
            MirWireExprKind::IfElse {
                condition,
                then_branch,
                else_branch,
            } => {
                let (then_branch, else_branch, expr_id) = (*then_branch, *else_branch, expr.id);
                self.eval_operand(function_index, *condition, move |machine, condition| {
                    match condition {
                        MirValue::Bool(true) => machine.eval_expr_in_position(
                            function_index,
                            then_branch,
                            return_position,
                        ),
                        MirValue::Bool(false) => machine.eval_expr_in_position(
                            function_index,
                            else_branch,
                            return_position,
                        ),
                        _ => Err(machine.expr_error(
                            function_index,
                            expr_id,
                            "execution.mir.type_contract_missing",
                            "if condition is not Bool",
                        )),
                    }
                })
            }
            MirWireExprKind::While { condition, body } => self.eval_loop(
                function_index,
                expr.id,
                LoopHead::Boolean(*condition),
                *body,
            ),
            MirWireExprKind::WhileMatch { matched } => {
                let MirWireExprKind::Match { target, .. } =
                    self.expr(function_index, *matched)?.kind
                else {
                    return Err(self.expr_error(
                        function_index,
                        expr.id,
                        "execution.mir.type_contract_missing",
                        "while let の本体にはパターン照合が必要です",
                    ));
                };
                self.eval_loop(
                    function_index,
                    expr.id,
                    LoopHead::MatchTarget(target),
                    *matched,
                )
            }
            MirWireExprKind::Loop { body } => {
                self.eval_loop(function_index, expr.id, LoopHead::Always, *body)
            }
            MirWireExprKind::For {
                pattern,
                iterator,
                body,
                lowered: Some(_),
                ..
            } if self
                .expr(function_index, *iterator)?
                .ty
                .starts_with("List<") =>
            {
                let (source, body, pattern) = (expr.id, *body, pattern.clone());
                self.eval_operand(function_index, *iterator, move |machine, value| {
                    let MirValue::Array(values) = value else {
                        return Err(machine.expr_error(
                            function_index,
                            source,
                            "execution.mir.type_contract_missing",
                            "for source is not a List",
                        ));
                    };
                    machine.eval_list_for(function_index, source, body, pattern, values.into_iter())
                })
            }
            MirWireExprKind::For {
                lowered: Some(lowered),
                ..
            } => self.eval_expr(function_index, *lowered),
            MirWireExprKind::For { lowered: None, .. } => Err(self.expr_error(
                function_index,
                expr.id,
                "execution.mir.for_lowering_missing",
                "for expression needs executable lowering",
            )),
            MirWireExprKind::LoopControl { action } => Ok(Flow::Loop(*action)),
            MirWireExprKind::BreakValue { value } => {
                self.eval_operand(function_index, *value, |_, value| {
                    Ok(Flow::BreakValue(value))
                })
            }
            MirWireExprKind::IterOpen { source } => {
                let id = expr.id;
                self.eval_operand(function_index, *source, move |machine, source| {
                    if let MirValue::Iter(iter) = source {
                        machine
                            .allocate(Self::open_for_cursor(function_index, id, iter))
                            .map(Flow::Continue)
                    } else {
                        Err(machine.expr_error(
                            function_index,
                            id,
                            "execution.mir.type_contract_missing",
                            "for の走査元には Iter が必要です",
                        ))
                    }
                })
            }
            MirWireExprKind::IterNext { cursor } => {
                let id = expr.id;
                self.eval_operand(function_index, *cursor, move |machine, cursor| {
                    if let MirValue::Iter(IterValue {
                        source: IterSource::ForCursor(cursor),
                        ..
                    }) = cursor
                    {
                        machine.pull_for_cursor(cursor)
                    } else {
                        Err(machine.expr_error(
                            function_index,
                            id,
                            "execution.mir.type_contract_missing",
                            "要素の取得には for のカーソルが必要です",
                        ))
                    }
                })
            }
            MirWireExprKind::ArrayLength { target } => {
                let expr_id = expr.id;
                let name = match &self.expr(function_index, *target)?.kind {
                    MirWireExprKind::Identifier { ident } => json_name(ident),
                    _ => None,
                };
                if let Some(slot) = name.as_deref().and_then(|name| self.lookup_slot(name)) {
                    let length = match &*slot.borrow() {
                        MirValue::Array(values) => Some(values.len()),
                        MirValue::ArrayPlace(place) => Some(place.read(Vec::len).map_err(|error| {
                            self.storage_borrow_diagnostic(function_index, expr_id, error)
                        })?),
                        _ => None,
                    };
                    if let Some(length) = length {
                        return Ok(Flow::Continue(MirValue::Int(length as i128)));
                    }
                }
                self.eval_operand(function_index, *target, move |machine, value| {
                    let length = match value {
                        MirValue::Array(values) => values.len(),
                        MirValue::ArrayPlace(place) => place.read(Vec::len).map_err(|error| {
                            machine.storage_borrow_diagnostic(function_index, expr_id, error)
                        })?,
                        _ => return Err(machine.expr_error(
                            function_index,
                            expr_id,
                            "execution.mir.type_contract_missing",
                            "長さの取得には配列またはスライスが必要です",
                        )),
                    };
                    Ok(Flow::Continue(MirValue::Int(length as i128)))
                })
            }
            MirWireExprKind::Return { value: Some(value) } => {
                let result = self.eval_expr_in_position(function_index, *value, true);
                self.after_value(result, |_, value| Ok(Flow::Return(value)))
            }
            MirWireExprKind::Return { value: None } => Ok(Flow::Return(MirValue::Unit)),
            MirWireExprKind::Panic { argument } => {
                let expr_id = expr.id;
                match argument {
                    Some(argument) => {
                        self.eval_operand(function_index, *argument, move |machine, value| {
                            machine.panicked(function_index, expr_id, value.display())
                        })
                    }
                    None => self.panicked(function_index, expr_id, "panic".into()),
                }
            }
            MirWireExprKind::AsCast {
                expr: source,
                target,
            } => {
                let (target, expr_id) = (*target, expr.id);
                self.eval_operand(function_index, *source, move |machine, value| {
                    cast(value, target).map(Flow::Continue).map_err(|message| {
                        machine.expr_error(
                            function_index,
                            expr_id,
                            "execution.program.panic",
                            message,
                        )
                    })
                })
            }
            MirWireExprKind::FormatCall { template, args } => {
                let (template, expr_id) = (template.clone(), expr.id);
                self.eval_operands(
                    function_index,
                    args,
                    Vec::with_capacity(args.len()),
                    move |machine, values| {
                        let output = format_values(&template, &values).map_err(|message| {
                            machine.expr_error(
                                function_index,
                                expr_id,
                                "execution.mir.type_contract_missing",
                                message,
                            )
                        })?;
                        machine.allocate(output).map(Flow::Continue)
                    },
                )
            }
            MirWireExprKind::Call { callee, args, .. } => {
                self.eval_call(function_index, expr, *callee, args)
            }
            MirWireExprKind::Lambda {
                params,
                body,
                captures,
            } => {
                let mut environment = BTreeMap::new();
                let mut captures_owner = false;
                for capture in captures {
                    let slot = self.lookup_slot(&capture.name).ok_or_else(|| {
                        at_expr(
                            &self.program.functions[function_index].wire.name,
                            expr,
                            "execution.mir.control_invalid",
                            format!("capture is unresolved: {}", capture.name),
                        )
                    })?;
                    if capture.ty.starts_with("&Buffer<")
                        || reml_analysis_model::fixed_integer_semantics::array_borrow_write(&capture.ty) == Some(false)
                    {
                        environment.insert(capture.name.clone(), slot);
                        continue;
                    }
                    let owns_value = slot.borrow().must_move();
                    captures_owner |= owns_value;
                    let slot = if capture.mutable && !owns_value {
                        slot
                    } else {
                        let captured = self.read_owned_slot(
                            function_index,
                            expr,
                            &capture.name,
                            &slot,
                            false,
                        )?;
                        Rc::new(RefCell::new(captured))
                    };
                    environment.insert(capture.name.clone(), slot);
                }
                self.closure_generation += 1;
                let closure = MirValue::Closure(ClosureValue {
                    function: function_index,
                    body: *body,
                    params: params.iter().map(|item| item.name.clone()).collect(),
                    captures: environment,
                    generation: self.closure_generation,
                    sync_invoked: captures_owner.then(|| Rc::new(std::cell::Cell::new(false))),
                });
                let value = if expr.ty.starts_with("Future<") {
                    adt("@Future.Body", vec![closure])
                } else {
                    closure
                };
                self.allocate(value).map(Flow::Continue)
            }
            MirWireExprKind::Rec { target, ident } => {
                let name = ident.as_ref().and_then(json_name);
                self.eval_operand(function_index, *target, move |_, value| {
                    let value = if let MirValue::Closure(mut closure) = value {
                        if let Some(name) = name {
                            let slot = Rc::new(RefCell::new(MirValue::Unit));
                            closure.captures.insert(name, slot.clone());
                            *slot.borrow_mut() = MirValue::Closure(closure.clone());
                        }
                        MirValue::Closure(closure)
                    } else {
                        value
                    };
                    Ok(Flow::Continue(value))
                })
            }
            MirWireExprKind::FieldAccess { target, field } => {
                const JSON_NUMBER: StdApiId =
                    StdApiId::from_canonical_path("std.encode.json.number");
                if expr.std_api_id == Some(JSON_NUMBER) && expr.ty.contains("->") {
                    return Ok(Flow::Continue(MirValue::String(
                        "@callable:std.encode.json.number".into(),
                    )));
                }
                if let Some(id) = expr.std_api_id.filter(|_| !expr.ty.contains("->")) {
                    let canonical = canonical_value_path(id).ok_or_else(|| {
                        at_expr(
                            &self.program.functions[function_index].wire.name,
                            expr,
                            "execution.mir.operation_unresolved",
                            "non-callable StdApiId is absent from the canonical manifest",
                        )
                    })?;
                    return self
                        .call_named_operation(function_index, expr, &canonical, Vec::new())
                        .map(Flow::Continue);
                }
                let (field, expr_id) = (field.clone(), expr.id);
                self.eval_operand(function_index, *target, move |machine, target| {
                    let expr = machine.expr(function_index, expr_id)?;
                    match target {
                        MirValue::Constructor { name, args }
                            if name == "@DiagnosticBuilder"
                                && matches!(
                                    field.as_str(),
                                    "with_code"
                                        | "with_severity"
                                        | "with_domain"
                                        | "add_hint"
                                        | "attach_audit"
                                        | "finish"
                                ) =>
                        {
                            Ok(Flow::Continue(MirValue::Constructor {
                                name: format!("@DiagnosticBuilderMethod.{field}"),
                                args: vec![MirValue::Constructor { name, args }],
                            }))
                        }
                        MirValue::Constructor { name, args }
                            if name == "@RunConfigBuilder"
                                && matches!(field.as_str(), "with_extension" | "finish") =>
                        {
                            Ok(Flow::Continue(MirValue::Constructor {
                                name: format!("@RunConfigBuilderMethod.{field}"),
                                args: vec![MirValue::Constructor { name, args }],
                            }))
                        }
                        MirValue::Constructor { name, args }
                            if name == "@PrecedenceBuilder"
                                && matches!(field.as_str(), "level" | "build") =>
                        {
                            Ok(Flow::Continue(MirValue::Constructor {
                                name: format!("@PrecedenceBuilderMethod.{field}"),
                                args: vec![MirValue::Constructor { name, args }],
                            }))
                        }
                        MirValue::Constructor { name, args }
                            if name == "@OpLevel"
                                && matches!(
                                    field.as_str(),
                                    "prefix"
                                        | "postfix"
                                        | "infixl"
                                        | "infixr"
                                        | "infixn"
                                        | "ternary"
                                ) =>
                        {
                            Ok(Flow::Continue(MirValue::Constructor {
                                name: format!("@OpLevelMethod.{field}"),
                                args: vec![MirValue::Constructor { name, args }],
                            }))
                        }
                        MirValue::Constructor { name, args }
                            if name == "@OpBuilder"
                                && matches!(field.as_str(), "level" | "build") =>
                        {
                            Ok(Flow::Continue(MirValue::Constructor {
                                name: format!("@OpBuilderMethod.{field}"),
                                args: vec![MirValue::Constructor { name, args }],
                            }))
                        }
                        MirValue::Record(values) => values
                            .get(&field)
                            .cloned()
                            .map(Flow::Continue)
                            .ok_or_else(|| {
                                at_expr(
                                    &machine.program.functions[function_index].wire.name,
                                    expr,
                                    "execution.program.panic",
                                    format!("record field is missing: {field}"),
                                )
                            }),
                        MirValue::Cst(tree) => match field.as_str() {
                            "children" => Ok(Flow::Continue(green_children_to_mir(
                                &tree.root,
                                &tree.source,
                            ))),
                            "error" => Ok(Flow::Continue(MirValue::Bool(tree.root.error))),
                            "identity" => {
                                Ok(Flow::Continue(MirValue::String(tree.root.identity.clone())))
                            }
                            "kind" => Ok(Flow::Continue(MirValue::String("root".into()))),
                            "kind_id" => {
                                Ok(Flow::Continue(MirValue::Int(i128::from(tree.root.kind.0))))
                            }
                            "retention_level" => Ok(Flow::Continue(MirValue::String(
                                "source-slice-lossless".into(),
                            ))),
                            "source" => {
                                Ok(Flow::Continue(MirValue::String(tree.source.to_string())))
                            }
                            "synthetic" => Ok(Flow::Continue(MirValue::Bool(tree.root.synthetic))),
                            "span" => Ok(Flow::Continue(mir_parser_span(
                                Some(&tree.source),
                                tree.root.span.start,
                                tree.root.span.end,
                            ))),
                            "trivia_leading" | "trivia_trailing" => {
                                Ok(Flow::Continue(MirValue::Array(Vec::new())))
                            }
                            _ => Err(at_expr(
                                &machine.program.functions[function_index].wire.name,
                                expr,
                                "execution.program.panic",
                                format!("CST field is missing: {field}"),
                            )),
                        },
                        MirValue::Parser(parser)
                            if matches!(
                                field.as_str(),
                                "map" | "and_then" | "then" | "or" | "skip_l" | "skip_r"
                            ) || parser_method_operation(&field).is_some() =>
                        {
                            Ok(Flow::Continue(MirValue::ParserMethod {
                                parser,
                                method: field.clone(),
                            }))
                        }
                        MirValue::Constructor { name, args }
                            if args.is_empty()
                                && field.chars().next().is_some_and(char::is_uppercase) =>
                        {
                            Ok(Flow::Continue(MirValue::Constructor {
                                name: format!("{name}.{field}"),
                                args: Vec::new(),
                            }))
                        }
                        _ => Err(at_expr(
                            &machine.program.functions[function_index].wire.name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "field access target is not a record",
                        )),
                    }
                })
            }
            MirWireExprKind::TupleAccess { target, index } => {
                let (index, expr_id) = (*index, expr.id);
                self.eval_operand(
                    function_index,
                    *target,
                    move |machine, target| match target {
                        MirValue::Tuple(values) => values
                            .get(index)
                            .cloned()
                            .map(Flow::Continue)
                            .ok_or_else(|| {
                                machine.expr_error(
                                    function_index,
                                    expr_id,
                                    "execution.program.panic",
                                    "tuple index is out of range",
                                )
                            }),
                        _ => Err(machine.expr_error(
                            function_index,
                            expr_id,
                            "execution.mir.type_contract_missing",
                            "tuple access target is not a tuple",
                        )),
                    },
                )
            }
            MirWireExprKind::Index { target, index } => {
                let (index, expr_id) = (*index, expr.id);
                self.eval_operand(function_index, *target, move |machine, target| {
                    machine.eval_operand(function_index, index, move |machine, index| {
                        let index = as_index(index).map_err(|message| {
                            machine.expr_error(
                                function_index,
                                expr_id,
                                "execution.mir.type_contract_missing",
                                message,
                            )
                        })?;
                        match target {
                            MirValue::Array(values) => index
                                .and_then(|index| values.get(index))
                                .cloned()
                                .map(Flow::Continue)
                                .ok_or_else(|| {
                                    machine.expr_error(
                                        function_index,
                                        expr_id,
                                        "execution.program.panic",
                                        "array index is out of range",
                                    )
                                }),
                            MirValue::ArrayPlace(place) => {
                                let value = place
                                    .read(|values| index.and_then(|index| values.get(index)).cloned())
                                    .map_err(|error| machine.storage_borrow_diagnostic(function_index, expr_id, error))?;
                                match value {
                                    Some(value) => Ok(Flow::Continue(value)),
                                    None => machine.panicked(function_index, expr_id, "array index is out of range".into()),
                                }
                            }
                            MirValue::String(value) => index
                                .and_then(|index| value.chars().nth(index))
                                .map(|item| Flow::Continue(MirValue::Char(item)))
                                .ok_or_else(|| {
                                    machine.expr_error(
                                        function_index,
                                        expr_id,
                                        "execution.program.panic",
                                        "string index is out of range",
                                    )
                                }),
                            _ => Err(machine.expr_error(
                                function_index,
                                expr_id,
                                "execution.mir.type_contract_missing",
                                "index target is unsupported",
                            )),
                        }
                    })
                })
            }
            MirWireExprKind::Match { target, arms, .. } => {
                self.eval_match(function_index, expr, *target, arms, return_position)
            }
            MirWireExprKind::Propagate { expr: source } => {
                let expr_id = expr.id;
                self.eval_operand(function_index, *source, move |machine, value| match value {
                    MirValue::Constructor { name, mut args }
                        if name.ends_with("Ok") || name.ends_with("Some") =>
                    {
                        Ok(Flow::Continue(if args.is_empty() {
                            MirValue::Unit
                        } else {
                            args.remove(0)
                        }))
                    }
                    MirValue::Constructor { name, args }
                        if name.ends_with("Err") || name.ends_with("None") =>
                    {
                        Ok(Flow::Propagate(MirValue::Constructor { name, args }))
                    }
                    _ => Err(machine.expr_error(
                        function_index,
                        expr_id,
                        "execution.mir.type_contract_missing",
                        "propagate operand is not Result/Option",
                    )),
                })
            }
            MirWireExprKind::PerformCall { call } => {
                let (effect, operation, expr_id) =
                    (call.effect.name.clone(), call.effect_op_id, expr.id);
                let standard_io = call.owner.as_deref()
                    == Some(reml_contracts::stdlib_api::STANDARD_IO_EFFECT_OWNER);
                self.eval_operand(function_index, call.argument, move |machine, argument| {
                    if operation == GENERATOR_YIELD && machine.source_generator_depth > 0 {
                        return Ok(Flow::Suspended(Suspension::new(SuspensionRequest::Yield(
                            argument,
                        ))));
                    }
                    let expr = machine.expr(function_index, expr_id)?.clone();
                    match operation {
                        ASYNC_AWAIT => machine
                            .drive_future(function_index, &expr, argument)
                            .map(Flow::Continue),
                        ASYNC_SPAWN => machine
                            .call_named_operation(
                                function_index,
                                &expr,
                                "std.concurrency.task.spawn",
                                vec![argument],
                            )
                            .map(Flow::Continue),
                        _ => machine.eval_effect_operation(
                            function_index,
                            &expr,
                            &effect,
                            standard_io,
                            argument,
                        ),
                    }
                })
            }
            MirWireExprKind::Handle { target, handler } => {
                self.next_effect_handler_id += 1;
                let active = ActiveEffectHandler {
                    id: self.next_effect_handler_id,
                    function: function_index,
                    handler: handler.clone(),
                    locals: self
                        .frames
                        .last()
                        .map(|frame| frame.locals.clone())
                        .unwrap_or_default(),
                };
                self.run_handled(active, |machine| machine.eval_expr(function_index, *target))
            }
            MirWireExprKind::Resume { value } => {
                let expr_id = expr.id;
                self.eval_operand(function_index, *value, move |machine, value| {
                    machine.resume_effect(function_index, expr_id, value)
                })
            }
            MirWireExprKind::EffectBlock { body } => {
                self.eval_expr_in_position(function_index, *body, return_position)
            }
            MirWireExprKind::Async { .. } | MirWireExprKind::Await { .. } => Err(at_expr(
                &self.program.functions[function_index].wire.name,
                expr,
                "execution.mir.variant_unsupported",
                "async execution is Experimental and unsupported",
            )),
            MirWireExprKind::ExternAddress { .. } | MirWireExprKind::FunctionAddress { .. } => Err(at_expr(
                &self.program.functions[function_index].wire.name,
                expr,
                "execution.mir.ffi_unsupported",
                "C 関数ポインタは MIR インタプリタで扱えません",
            )),
            MirWireExprKind::Unsafe { .. } => Err(at_expr(
                &self.program.functions[function_index].wire.name,
                expr,
                "execution.mir.unsafe_policy_denied",
                "unsafe MIR is denied",
            )),
            MirWireExprKind::Asm { .. } | MirWireExprKind::LlvmIr { .. } => Err(at_expr(
                &self.program.functions[function_index].wire.name,
                expr,
                "execution.mir.native_unsupported",
                "native embedding is unsupported",
            )),
            MirWireExprKind::Unknown => Err(at_expr(
                &self.program.functions[function_index].wire.name,
                expr,
                "execution.mir.variant_unsupported",
                "unknown MIR variant",
            )),
        }
    }

    fn expr_error(
        &self,
        function: usize,
        id: usize,
        code: &str,
        message: impl Into<String>,
    ) -> MirDiagnostic {
        match self.expr(function, id) {
            Ok(expr) => at_expr(
                &self.program.functions[function].wire.name,
                expr,
                code,
                message,
            ),
            Err(error) => error,
        }
    }

    fn panicked(&mut self, function: usize, id: usize, message: String) -> Evaluation {
        let diagnostic = self.expr_error(function, id, "execution.program.panic", message);
        let expr = self.expr(function, id)?.clone();
        self.emit(TraceEventKind::Panic, Some(&expr), None);
        Ok(Flow::Panic(diagnostic))
    }

    fn eval_loop(
        &mut self,
        function: usize,
        source: usize,
        head: LoopHead,
        body: usize,
    ) -> Evaluation {
        // Normal iterations use this loop without adding frames to the Rust stack.
        loop {
            let evaluated = match head {
                LoopHead::Always => Ok(Flow::Continue(MirValue::Unit)),
                LoopHead::Boolean(id) | LoopHead::MatchTarget(id) => self.eval_expr(function, id),
            };
            let test = match evaluated {
                Ok(Flow::Continue(test)) => test,
                result => {
                    return self.after_value(result, move |machine, test| {
                        let next = machine.eval_loop_body(function, source, head, body, test)?;
                        match next {
                            Some(result) => Ok(result),
                            None => machine.eval_loop(function, source, head, body),
                        }
                    })
                }
            };
            if let Some(result) = self.eval_loop_body(function, source, head, body, test)? {
                return Ok(result);
            }
            if self.scheduler_should_yield() {
                return self.after_value(
                    Ok(Flow::Suspended(Suspension::new(
                        SuspensionRequest::Schedule,
                    ))),
                    move |machine, _| machine.eval_loop(function, source, head, body),
                );
            }
        }
    }

    fn eval_loop_body(
        &mut self,
        function: usize,
        source: usize,
        head: LoopHead,
        body: usize,
        test: MirValue,
    ) -> Result<Option<Flow>, MirDiagnostic> {
        let result = match (head, test) {
            (LoopHead::Boolean(_), MirValue::Bool(false)) => {
                return Ok(Some(Flow::Continue(MirValue::Unit)));
            }
            (LoopHead::Always, _) | (LoopHead::Boolean(_), MirValue::Bool(true)) => {
                self.eval_expr(function, body)
            }
            (LoopHead::MatchTarget(_), target) => {
                let MirWireExprKind::Match { arms, .. } = self.expr(function, body)?.kind.clone()
                else {
                    return Err(self.expr_error(
                        function,
                        source,
                        "execution.mir.type_contract_missing",
                        "while let の本体にはパターン照合が必要です",
                    ));
                };
                self.eval_match_arms(function, body, target, &arms, false)
            }
            (LoopHead::Boolean(_), _) => {
                return Err(self.expr_error(
                    function,
                    source,
                    "execution.mir.type_contract_missing",
                    "while condition is not Bool",
                ));
            }
        };
        let accepts_value = matches!(head, LoopHead::Always);
        match Self::normalize_flow(result) {
            Ok(Flow::Continue(_) | Flow::Loop(MirLoopAction::Continue)) => Ok(None),
            Ok(Flow::Loop(MirLoopAction::Break)) => Ok(Some(Flow::Continue(MirValue::Unit))),
            Ok(Flow::BreakValue(value)) if accepts_value => Ok(Some(Flow::Continue(value))),
            result => self
                .after_evaluation(result, move |machine, result| match result {
                    Ok(Flow::Continue(_) | Flow::Loop(MirLoopAction::Continue)) => {
                        machine.eval_loop(function, source, head, body)
                    }
                    Ok(Flow::Loop(MirLoopAction::Break)) => Ok(Flow::Continue(MirValue::Unit)),
                    Ok(Flow::BreakValue(value)) if accepts_value => Ok(Flow::Continue(value)),
                    Ok(Flow::BreakValue(_)) => Err(machine.invalid_break_value(function, source)),
                    other => other,
                })
                .map(Some),
        }
    }

    fn invalid_break_value(&self, function: usize, source: usize) -> MirDiagnostic {
        self.expr_error(
            function,
            source,
            "execution.mir.type_contract_missing",
            "値付き break の脱出先には無条件ループが必要です",
        )
    }

    fn eval_list_for(
        &mut self,
        function: usize,
        source: usize,
        body: usize,
        pattern: MirPattern,
        mut items: std::vec::IntoIter<MirValue>,
    ) -> Evaluation {
        while let Some(item) = items.next() {
            let Some(bindings) = self.match_pattern_runtime(&pattern, &item)? else {
                drop(item);
                drop(items);
                self.close_dropped_io_handles();
                return self.panicked(function, source, "let pattern did not match".into());
            };
            drop(item);
            let saved = self
                .frames
                .last()
                .expect("for の実行フレームがある")
                .locals
                .clone();
            for (name, value) in bindings {
                self.bind(name, value);
            }
            let result = self.eval_expr(function, body);
            match self.finish_local_scope(result, saved) {
                Ok(Flow::Continue(_) | Flow::Loop(MirLoopAction::Continue)) => {}
                result => {
                    return self.after_evaluation(result, move |machine, result| match result {
                        Ok(Flow::Continue(_) | Flow::Loop(MirLoopAction::Continue)) => {
                            machine.eval_list_for(function, source, body, pattern, items)
                        }
                        other => {
                            drop(items);
                            machine.close_dropped_io_handles();
                            match other {
                                Ok(Flow::Loop(MirLoopAction::Break)) => {
                                    Ok(Flow::Continue(MirValue::Unit))
                                }
                                Ok(Flow::BreakValue(_)) => {
                                    Err(machine.invalid_break_value(function, source))
                                }
                                result => result,
                            }
                        }
                    });
                }
            }
            if self.scheduler_should_yield() {
                let pause = Ok(Flow::Suspended(Suspension::new(
                    SuspensionRequest::Schedule,
                )));
                return self.after_value(pause, move |machine, _| {
                    machine.eval_list_for(function, source, body, pattern, items)
                });
            }
        }
        Ok(Flow::Continue(MirValue::Unit))
    }

    fn eval_literal_value(
        &mut self,
        function_index: usize,
        expr: &MirWireExpr,
        value: &JsonValue,
    ) -> Result<MirValue, MirDiagnostic> {
        match value.get("kind").and_then(JsonValue::as_str) {
            Some("tuple") | Some("array") => {
                let values = value
                    .get("elements")
                    .and_then(JsonValue::as_array)
                    .ok_or_else(|| {
                        at_expr(
                            &self.program.functions[function_index].wire.name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "aggregate elements missing",
                        )
                    })?
                    .iter()
                    .map(|value| self.eval_inline_value(function_index, expr, value))
                    .collect::<Result<Vec<_>, _>>()?;
                if value.get("kind").and_then(JsonValue::as_str) == Some("tuple") {
                    Ok(MirValue::Tuple(values))
                } else {
                    Ok(MirValue::Array(values))
                }
            }
            Some("record") => {
                let mut fields = BTreeMap::new();
                for field in value
                    .get("fields")
                    .and_then(JsonValue::as_array)
                    .ok_or_else(|| {
                        at_expr(
                            &self.program.functions[function_index].wire.name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "record fields missing",
                        )
                    })?
                {
                    let key = field.get("key").and_then(json_name).ok_or_else(|| {
                        at_expr(
                            &self.program.functions[function_index].wire.name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "record key missing",
                        )
                    })?;
                    let item = field.get("value").ok_or_else(|| {
                        at_expr(
                            &self.program.functions[function_index].wire.name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "record value missing",
                        )
                    })?;
                    fields.insert(key, self.eval_inline_value(function_index, expr, item)?);
                }
                Ok(MirValue::Record(fields))
            }
            _ => parse_literal(value).map_err(|message| {
                at_expr(
                    &self.program.functions[function_index].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    message,
                )
            }),
        }
    }

    fn eval_inline_value(
        &mut self,
        function_index: usize,
        owner: &MirWireExpr,
        value: &JsonValue,
    ) -> Result<MirValue, MirDiagnostic> {
        let node = value
            .get("kind")
            .filter(|kind| kind.is_object())
            .unwrap_or(value);
        let kind = node
            .get("kind")
            .and_then(JsonValue::as_str)
            .ok_or_else(|| {
                at_expr(
                    &self.program.functions[function_index].wire.name,
                    owner,
                    "execution.mir.type_contract_missing",
                    "nested expression kind is missing",
                )
            })?;
        let ty = value.get("ty").and_then(JsonValue::as_str).unwrap_or("");
        match kind {
            "literal" => node
                .get("value")
                .ok_or_else(|| {
                    at_expr(
                        &self.program.functions[function_index].wire.name,
                        owner,
                        "execution.mir.type_contract_missing",
                        "nested literal value missing",
                    )
                })
                .and_then(|value| self.eval_literal_value(function_index, owner, value)),
            "identifier" => {
                let name = json_name(node).ok_or_else(|| {
                    at_expr(
                        &self.program.functions[function_index].wire.name,
                        owner,
                        "execution.mir.control_invalid",
                        "nested identifier name is missing",
                    )
                })?;
                if let Some(slot) = self.lookup_value_slot(&name)? {
                    self.read_owned_slot(function_index, owner, &name, &slot, ty.starts_with('&'))
                } else if self.program.function_indices.contains_key(&name) {
                    Ok(MirValue::String(format!("@callable:{name}")))
                } else if let Some(name) = self.program.constructor_identity(ty, &name) {
                    Ok(MirValue::Constructor {
                        name,
                        args: Vec::new(),
                    })
                } else {
                    Err(at_expr(
                        &self.program.functions[function_index].wire.name,
                        owner,
                        "execution.mir.function_unresolved",
                        format!("nested identifier is unresolved: {name}"),
                    ))
                }
            }
            "call" => {
                let callee = node.get("callee").ok_or_else(|| {
                    at_expr(
                        &self.program.functions[function_index].wire.name,
                        owner,
                        "execution.mir.control_invalid",
                        "nested call callee is missing",
                    )
                })?;
                let callee_node = callee
                    .get("kind")
                    .filter(|kind| kind.is_object())
                    .unwrap_or(callee);
                let name = json_name(callee_node)
                    .or_else(|| nested_field_operation_name(callee_node))
                    .ok_or_else(|| {
                        at_expr(
                            &self.program.functions[function_index].wire.name,
                            owner,
                            "execution.mir.function_unresolved",
                            "nested call requires a named callee",
                        )
                    })?;
                let argument_nodes =
                    node.get("args")
                        .and_then(JsonValue::as_array)
                        .ok_or_else(|| {
                            at_expr(
                                &self.program.functions[function_index].wire.name,
                                owner,
                                "execution.mir.control_invalid",
                                "nested call args are missing",
                            )
                        })?;
                let mut args = argument_nodes
                    .iter()
                    .map(|arg| self.eval_inline_value(function_index, owner, arg))
                    .collect::<Result<Vec<_>, _>>()?;
                for (arg, value) in argument_nodes.iter().zip(&mut args) {
                    let ty = arg.get("ty").and_then(JsonValue::as_str).unwrap_or("");
                    borrow_storage_argument(value, ty).map_err(|error| {
                        self.storage_borrow_diagnostic(function_index, owner.id, error)
                    })?;
                }
                if let Some(name) = self.program.constructor_identity(ty, &name) {
                    Ok(MirValue::Constructor { name, args })
                } else if is_registered_std_operation(&name) {
                    self.call_named_operation(function_index, owner, &name, args)
                } else if let Some(index) = self.program.function_indices.get(&name).copied() {
                    self.call_function(index, args)
                } else {
                    Err(at_expr(
                        &self.program.functions[function_index].wire.name,
                        owner,
                        "execution.mir.function_unresolved",
                        format!("nested callee is unresolved: {name}"),
                    ))
                }
            }
            "tuple_access" => {
                let target = node.get("target").ok_or_else(|| {
                    at_expr(
                        &self.program.functions[function_index].wire.name,
                        owner,
                        "execution.mir.control_invalid",
                        "nested tuple access target is missing",
                    )
                })?;
                let index = node
                    .get("index")
                    .and_then(JsonValue::as_u64)
                    .and_then(|index| usize::try_from(index).ok())
                    .ok_or_else(|| {
                        at_expr(
                            &self.program.functions[function_index].wire.name,
                            owner,
                            "execution.mir.control_invalid",
                            "nested tuple access index is invalid",
                        )
                    })?;
                match self.eval_inline_value(function_index, owner, target)? {
                    MirValue::Tuple(values) => values.get(index).cloned().ok_or_else(|| {
                        at_expr(
                            &self.program.functions[function_index].wire.name,
                            owner,
                            "execution.mir.type_contract_missing",
                            "nested tuple access is out of bounds",
                        )
                    }),
                    _ => Err(at_expr(
                        &self.program.functions[function_index].wire.name,
                        owner,
                        "execution.mir.type_contract_missing",
                        "nested tuple access target is not a tuple",
                    )),
                }
            }
            "tuple" | "array" => self.eval_literal_value(function_index, owner, node),
            other => Err(at_expr(
                &self.program.functions[function_index].wire.name,
                owner,
                "execution.mir.type_contract_missing",
                format!("unsupported nested expression kind: {other}"),
            )),
        }
    }

    fn eval_block(
        &mut self,
        function: usize,
        statements: &[reml_mir::MirWireStmt],
        tail: Option<usize>,
        defers: &[usize],
        defer_lifo: &[usize],
        return_position: bool,
    ) -> Evaluation {
        let outer_locals = statements
            .iter()
            .any(|statement| matches!(statement.kind, MirWireStmtKind::Let { .. }))
            .then(|| {
                self.frames
                    .last()
                    .expect("ブロックの実行フレームがある")
                    .locals
                    .clone()
            });
        let deferred = if statements
            .iter()
            .any(|statement| matches!(statement.kind, MirWireStmtKind::Defer { .. }))
        {
            Vec::new()
        } else if !defer_lifo.is_empty() {
            defer_lifo.iter().rev().copied().collect()
        } else {
            defers.to_vec()
        };
        let result =
            self.eval_block_statements(function, statements, tail, deferred, return_position);
        if let Some(outer_locals) = outer_locals {
            self.finish_local_scope(result, outer_locals)
        } else {
            result
        }
    }

    fn eval_block_statements(
        &mut self,
        function: usize,
        statements: &[reml_mir::MirWireStmt],
        tail: Option<usize>,
        mut deferred: Vec<usize>,
        return_position: bool,
    ) -> Evaluation {
        for (index, statement) in statements.iter().enumerate() {
            let evaluated = self.eval_statement(function, statement, &mut deferred);
            match Self::normalize_flow(evaluated) {
                Ok(Flow::Continue(_)) => {}
                Ok(Flow::Suspended(suspension)) => {
                    let remaining = statements[index + 1..].to_vec();
                    return self.after_evaluation(
                        Ok(Flow::Suspended(suspension)),
                        move |machine, flow| match flow {
                            Ok(Flow::Continue(_)) => machine.eval_block_statements(
                                function,
                                &remaining,
                                tail,
                                deferred,
                                return_position,
                            ),
                            flow => {
                                machine.finish_block(function, flow, &deferred, return_position)
                            }
                        },
                    );
                }
                flow => return self.finish_block(function, flow, &deferred, return_position),
            }
        }
        let result = match tail {
            Some(id) => self.eval_expr_in_position(function, id, return_position),
            None => Ok(Flow::Continue(MirValue::Unit)),
        };
        self.after_evaluation(result, move |machine, flow| {
            machine.finish_block(function, flow, &deferred, return_position)
        })
    }

    fn eval_statement(
        &mut self,
        function: usize,
        statement: &reml_mir::MirWireStmt,
        deferred: &mut Vec<usize>,
    ) -> Evaluation {
        match &statement.kind {
            MirWireStmtKind::Let { pattern, value, .. } => {
                let pattern = pattern.clone();
                self.eval_operand(function, *value, move |machine, value| {
                    let bindings = machine
                        .match_pattern_runtime(&pattern, &value)?
                        .ok_or_else(|| {
                            MirDiagnostic::new(
                                "execution.mir.control_invalid",
                                "let pattern did not match",
                            )
                        })?;
                    for (name, value) in bindings {
                        machine.bind(name, value);
                    }
                    Ok(Flow::Continue(MirValue::Unit))
                })
            }
            MirWireStmtKind::Expr { expr } => self.eval_expr(function, *expr),
            MirWireStmtKind::Assign { target, value } => {
                let target = *target;
                if let MirWireExprKind::Index { target: array, index } =
                    self.expr(function, target)?.kind
                {
                    return self.assign_array_element(function, target, array, index, *value);
                }
                self.eval_operand(function, *value, move |machine, value| {
                    machine.assign(function, target, value)?;
                    Ok(Flow::Continue(MirValue::Unit))
                })
            }
            MirWireStmtKind::Defer { expr } => {
                deferred.push(*expr);
                Ok(Flow::Continue(MirValue::Unit))
            }
            MirWireStmtKind::Expect { condition } | MirWireStmtKind::Require { condition } => {
                let span = statement.span;
                let required = matches!(&statement.kind, MirWireStmtKind::Require { .. });
                let expression = self.expr(function, *condition)?;
                match &expression.kind {
                    MirWireExprKind::Binary {
                        operator,
                        left,
                        right,
                    } if matches!(operator.as_str(), "==" | "!=" | "<" | "<=" | ">" | ">=") => {
                        let (left, right) = (*left, *right);
                        let (operator, ty) = (operator.clone(), expression.ty.clone());
                        self.eval_operand(function, left, move |machine, left| {
                            machine.eval_operand(function, right, move |machine, right| {
                                let (actual, actual_truncated) =
                                    bounded_assertion_projection(&left);
                                let (expected, expected_truncated) =
                                    bounded_assertion_projection(&right);
                                let result =
                                    binary(&operator, left, right, &ty).map_err(|message| {
                                        MirDiagnostic::new(
                                            "test.assertion.evaluation_failed",
                                            message,
                                        )
                                    })?;
                                let MirValue::Bool(passed) = result else {
                                    return Err(MirDiagnostic::new(
                                        "test.assertion.condition_not_bool",
                                        "comparison did not evaluate to Bool",
                                    ));
                                };
                                Ok(machine.record_assertion(
                                    required,
                                    MirAssertionEvent {
                                        kind: if required { "require" } else { "expect" },
                                        passed,
                                        expression_kind: "comparison",
                                        operator: Some(operator),
                                        actual: Some(actual),
                                        expected: Some(expected),
                                        truncated: actual_truncated || expected_truncated,
                                        span,
                                    },
                                ))
                            })
                        })
                    }
                    _ => self.eval_operand(function, *condition, move |machine, value| {
                        let MirValue::Bool(passed) = value else {
                            return Err(MirDiagnostic::new(
                                "test.assertion.condition_not_bool",
                                "expect/require condition did not evaluate to Bool",
                            ));
                        };
                        Ok(machine.record_assertion(
                            required,
                            MirAssertionEvent {
                                kind: if required { "require" } else { "expect" },
                                passed,
                                expression_kind: "condition",
                                operator: None,
                                actual: None,
                                expected: None,
                                truncated: false,
                                span,
                            },
                        ))
                    }),
                }
            }
        }
    }

    fn record_assertion(&mut self, required: bool, event: MirAssertionEvent) -> Flow {
        let failed = required && !event.passed;
        self.assertions.push(event);
        if failed {
            Flow::Return(MirValue::Unit)
        } else {
            Flow::Continue(MirValue::Unit)
        }
    }

    fn finish_block(
        &mut self,
        function: usize,
        flow: Evaluation,
        deferred: &[usize],
        return_position: bool,
    ) -> Evaluation {
        let outcome = match flow {
            Ok(Flow::Panic(error)) => Err(error),
            flow => flow,
        };
        if deferred.is_empty() || self.cleanup_exhausted {
            return outcome;
        }
        let started = self.cleanup_started.unwrap_or_else(Instant::now);
        self.in_cleanup(started, |machine| {
            machine.eval_defers(function, deferred, outcome, return_position)
        })
    }

    fn in_cleanup(
        &mut self,
        started: Instant,
        run: impl FnOnce(&mut Self) -> Evaluation,
    ) -> Evaluation {
        let previous_mode = std::mem::replace(&mut self.cleanup_mode, true);
        let previous_started = self.cleanup_started.replace(started);
        let result = run(self);
        self.cleanup_mode = previous_mode;
        self.cleanup_started = previous_started;
        result
    }

    fn eval_defers(
        &mut self,
        function: usize,
        deferred: &[usize],
        mut outcome: Evaluation,
        return_position: bool,
    ) -> Evaluation {
        for (index, &id) in deferred.iter().enumerate().rev() {
            if self.cleanup_exhausted {
                break;
            }
            self.emit(TraceEventKind::Cleanup, None, Some(format!("expr:{id}")));
            match self.eval_expr(function, id) {
                Ok(Flow::Suspended(suspension)) => {
                    return self.suspended_defer(
                        function,
                        deferred[..index].to_vec(),
                        outcome,
                        suspension,
                        return_position,
                    );
                }
                result => Self::merge_cleanup_result(&mut outcome, result, return_position),
            }
        }
        outcome
    }

    fn suspended_defer(
        &self,
        function: usize,
        remaining: Vec<usize>,
        mut outcome: Evaluation,
        suspension: Suspension,
        return_position: bool,
    ) -> Evaluation {
        let started = self.cleanup_started.expect("defer の評価開始時刻がある");
        Ok(Flow::Suspended(suspension.wrap(
            move |machine, resume, input| {
                machine.in_cleanup(started, move |machine| match resume(machine, input) {
                    Ok(Flow::Suspended(suspension)) => machine.suspended_defer(
                        function,
                        remaining,
                        outcome,
                        suspension,
                        return_position,
                    ),
                    result => {
                        Self::merge_cleanup_result(&mut outcome, result, return_position);
                        machine.eval_defers(function, &remaining, outcome, return_position)
                    }
                })
            },
        )))
    }

    fn returned_error(outcome: &Evaluation, return_position: bool) -> Option<&MirValue> {
        let value = match outcome {
            Ok(Flow::Return(value) | Flow::Propagate(value)) => value,
            Ok(Flow::Continue(value)) if return_position => value,
            _ => return None,
        };
        match value {
            MirValue::Constructor { name, args }
                if matches!(name.as_str(), "Err" | "Result::Err") =>
            {
                args.first()
            }
            _ => None,
        }
    }

    fn merge_cleanup_result(outcome: &mut Evaluation, result: Evaluation, return_position: bool) {
        match result {
            Ok(Flow::Panic(mut error)) | Err(mut error) => {
                if let Some(payload) = Self::returned_error(outcome, return_position)
                    .filter(|_| error.code.as_ref() == "execution.program.panic")
                {
                    let (payload, truncated) = bounded_assertion_projection(payload);
                    let mut diagnostic =
                        MirDiagnostic::new("execution.program.panic", format!("Err({payload})"))
                            .with_detail("failure_origin", "body")
                            .with_detail("body_error", payload);
                    if truncated {
                        diagnostic = diagnostic.with_detail("body_error_truncated", true);
                    }
                    *outcome = Err(diagnostic);
                }
                match outcome {
                    Err(primary) if primary.control.is_none() => {
                        let related = primary
                            .details
                            .entry("cleanup_failures".into())
                            .or_insert_with(|| JsonValue::Array(Vec::new()));
                        if let Some(related) = related.as_array_mut() {
                            related.push(
                                serde_json::json!({"code": error.code, "message": error.message}),
                            );
                            if let Some(JsonValue::Array(nested)) =
                                error.details.remove("cleanup_failures")
                            {
                                related.extend(nested);
                            }
                        }
                    }
                    _ => *outcome = Err(error.with_detail("failure_origin", "cleanup")),
                }
            }
            result @ Ok(Flow::EffectAbort { .. }) if outcome.is_ok() => *outcome = result,
            _ => {}
        }
    }

    fn eval_call(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        callee: usize,
        args: &[usize],
    ) -> Evaluation {
        let target = CallSite {
            function,
            expression: expr.id,
            callee,
        };
        if self.program.functions[function]
            .native_io_methods
            .contains_key(&expr.id)
        {
            return self.eval_call_arguments(
                target,
                args,
                None,
                None,
                Vec::with_capacity(args.len()),
            );
        }
        let callee_expr = self.expr(function, callee)?;
        let named_callee = match &callee_expr.kind {
            MirWireExprKind::Identifier { ident } => json_name(ident).filter(|name| {
                self.lookup_slot(name).is_none() && self.pending_module_binding(name).is_none()
            }),
            _ => None,
        };
        let resolved_operation =
            callee_expr.std_api_id.is_some() || callee_expr.runtime_call_id.is_some();
        if resolved_operation || named_callee.is_some() {
            self.eval_call_arguments(
                target,
                args,
                named_callee,
                None,
                Vec::with_capacity(args.len()),
            )
        } else {
            let expr_id = expr.id;
            self.eval_operand(function, callee, move |machine, callee| {
                let call = machine.expr(function, expr_id)?;
                let MirWireExprKind::Call { args, .. } = &call.kind else {
                    unreachable!("呼び出し式の引数を取得する");
                };
                let args = args.clone();
                machine.eval_call_arguments(
                    target,
                    &args,
                    None,
                    Some(callee),
                    Vec::with_capacity(args.len()),
                )
            })
        }
    }

    fn eval_call_arguments(
        &mut self,
        site: CallSite,
        remaining: &[usize],
        named_callee: Option<String>,
        callee_value: Option<MirValue>,
        mut argument_values: Vec<MirValue>,
    ) -> Evaluation {
        let share_lexer_source = matches!(
            &self.expr(site.function, site.callee)?.kind,
            MirWireExprKind::Identifier { ident }
                if json_name(ident).as_deref() == Some("std.parse.tokenize")
        );
        let takes_reader = named_callee.as_deref() == Some("reml_std_io_buffered_with_reader_v2");
        let borrows_first = named_callee.as_deref() == Some(reml_mir::BUFFER_READ_BORROW_SYMBOL)
            || self
            .expr(site.function, site.callee)?
            .std_api_id
            .is_some_and(|id| {
                [
                    "std.collections.list.head",
                    "std.collections.list.get",
                    "std.collections.list.is_empty",
                    "std.collections.list.len",
                    "std.collections.list.length",
                ]
                .iter()
                .any(|path| id == StdApiId::from_canonical_path(path))
            });
        for (index, &id) in remaining.iter().enumerate() {
            let result = if takes_reader && argument_values.is_empty() {
                self.move_buffered_reader(site.function, id)
            } else if borrows_first && argument_values.is_empty() {
                let expr = self.expr(site.function, id)?;
                let borrowed = match &expr.kind {
                    MirWireExprKind::Identifier { ident } => json_name(ident)
                        .and_then(|name| self.lookup_slot(&name).map(|slot| (name, slot))),
                    _ => None,
                };
                if let Some((name, slot)) = borrowed {
                    self.read_owned_slot(site.function, expr, &name, &slot, true)
                        .map(Flow::Continue)
                } else {
                    self.eval_expr(site.function, id)
                }
            } else if share_lexer_source && argument_values.len() == 2 {
                Self::normalize_flow(
                    self.shared_string_value(site.function, id)
                        .map(Flow::Continue),
                )
            } else {
                self.eval_expr(site.function, id)
            };
            match result {
                Ok(Flow::Continue(value)) => {
                    argument_values.push(self.prepare_array_argument(site.function, id, value)?);
                }
                Ok(Flow::Suspended(suspension)) => {
                    let remaining = remaining[index + 1..].to_vec();
                    return self.after_value(
                        Ok(Flow::Suspended(suspension)),
                        move |machine, value| {
                            argument_values.push(machine.prepare_array_argument(site.function, id, value)?);
                            machine.eval_call_arguments(
                                site,
                                &remaining,
                                named_callee,
                                callee_value,
                                argument_values,
                            )
                        },
                    );
                }
                result => return result,
            }
        }
        self.dispatch_call(site, named_callee, callee_value, argument_values)
    }

    fn prepare_array_argument(
        &self,
        function: usize,
        id: usize,
        value: MirValue,
    ) -> Result<MirValue, MirDiagnostic> {
        use reml_analysis_model::fixed_integer_semantics::array_borrow_write;

        let expr = self.expr(function, id)?;
        match (array_borrow_write(&expr.ty), value) {
            // 読み取り専用の引数には、その呼び出しで評価した一時配列も貸せる。
            (Some(false), MirValue::Array(values)) => Ok(MirValue::ArrayPlace(
                MirStorage::new(values)
                    .borrow_for_call(false)
                    .map_err(|error| self.storage_borrow_diagnostic(function, id, error))?,
            )),
            (Some(true), MirValue::Array(_)) => Err(self.expr_error(
                function, id, "execution.mir.type_contract_missing", "配列の書き込み借用には格納先が必要です",
            )),
            (_, value) => Ok(value),
        }
    }

    fn move_buffered_reader(&mut self, function: usize, id: usize) -> Evaluation {
        let expr = self.expr(function, id)?;
        if let MirWireExprKind::Identifier { ident } = &expr.kind {
            // ニュータイプの構築式が識別子へ簡約された場合、元の束縛を消費しない。
            let direct = expr.span.as_ref().is_some_and(|expr_span| {
                ident.get("span").is_some_and(|span| {
                    span.get("start").and_then(JsonValue::as_u64)
                        == Some(u64::from(expr_span.start))
                        && span.get("end").and_then(JsonValue::as_u64)
                            == Some(u64::from(expr_span.end))
                })
            });
            if !direct {
                return self.eval_expr(function, id);
            }
            if let Some(name) = json_name(ident) {
                if let Some(slot) = self.frames.last().and_then(|frame| frame.locals.get(&name)) {
                    let mut reader = slot.borrow_mut();
                    if !matches!(*reader, MirValue::MovedSyncOwner) {
                        let reader = std::mem::replace(&mut *reader, MirValue::MovedSyncOwner);
                        return Ok(Flow::Continue(reader));
                    }
                }
            }
        }
        self.eval_expr(function, id)
    }

    fn dispatch_call(
        &mut self,
        site: CallSite,
        named_callee: Option<String>,
        callee_value: Option<MirValue>,
        mut argument_values: Vec<MirValue>,
    ) -> Evaluation {
        let function = site.function;
        let expr = self.expr(function, site.expression)?.clone();
        let expr = &expr;
        if let MirWireExprKind::Call { args, .. } = &expr.kind {
            for (&argument, value) in args.iter().zip(&mut argument_values) {
                let ty = &self.expr(function, argument)?.ty;
                if let Err(error) = borrow_storage_argument(value, ty) {
                    let diagnostic = self.storage_borrow_diagnostic(function, expr.id, error);
                    self.emit(TraceEventKind::Panic, Some(expr), None);
                    return Ok(Flow::Panic(diagnostic));
                }
            }
        }
        let callee_expr = self.expr(function, site.callee)?.clone();
        if let Some(method) = self.program.functions[function]
            .native_io_methods
            .get(&expr.id)
        {
            return self
                .call_named_operation(function, expr, method.operation(), argument_values)
                .map(Flow::Continue);
        }
        if let Some(name) = callee_expr.std_api_id.and_then(error_callback_path) {
            if let Some(flow) =
                self.call_prelude_adt_operation(function, expr, name, &argument_values)?
            {
                return Ok(flow);
            }
        }
        if let Some(result) = callee_expr
            .std_api_id
            .and_then(collection_update_path)
            .and_then(|name| self.call_collection_update(function, expr, name, &argument_values))
        {
            return result;
        }
        let resolved_operation =
            callee_expr.std_api_id.is_some() || callee_expr.runtime_call_id.is_some();
        if resolved_operation {
            return self
                .call_operation(function, expr, &callee_expr, argument_values)
                .map(Flow::Continue);
        }
        if let Some(name) = named_callee {
            if name == "internal.std.parse.plan.run_json" {
                return self
                    .call_named_operation(function, expr, &name, argument_values)
                    .map(Flow::Continue);
            }
            if is_registered_std_operation(&name) {
                return self
                    .call_named_operation(function, expr, &name, argument_values)
                    .map(Flow::Continue);
            }
            if let Some(index) = self.program.function_indices.get(&name).copied() {
                return self
                    .call_function(index, argument_values)
                    .map(Flow::Continue);
            }
            if name == "Generator.from_fn" {
                return self
                    .call_named_operation(function, expr, &name, argument_values)
                    .map(Flow::Continue);
            }
            if let Some(flow) =
                self.call_prelude_adt_operation(function, expr, &name, &argument_values)?
            {
                return Ok(flow);
            }
            if let Some(name) = self.program.constructor_identity(&expr.ty, &name) {
                return self
                    .allocate(MirValue::Constructor {
                        name,
                        args: argument_values,
                    })
                    .map(Flow::Continue);
            }
        }
        match callee_value {
            Some(value) => self.dispatch_callable_value(function, expr, value, argument_values),
            None => self.eval_operand(function, site.callee, move |machine, value| {
                let expr = machine.expr(function, site.expression)?.clone();
                machine.dispatch_callable_value(function, &expr, value, argument_values)
            }),
        }
    }

    fn storage_borrow_diagnostic(
        &self,
        function: usize,
        expr_id: usize,
        error: StorageError,
    ) -> MirDiagnostic {
        let (reason, message) = error.diagnostic();
        self.expr_error(function, expr_id, "execution.program.panic", message)
            .with_detail("reason", reason)
    }

    fn dispatch_callable_value(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        callee_value: MirValue,
        argument_values: Vec<MirValue>,
    ) -> Evaluation {
        match callee_value {
            MirValue::Constructor { name, mut args }
                if name.starts_with("@DiagnosticBuilderMethod.") && args.len() == 1 =>
            {
                let builder = args.pop().expect("one builder argument");
                self.call_diagnostic_builder_method(
                    function,
                    expr,
                    name.trim_start_matches("@DiagnosticBuilderMethod."),
                    builder,
                    argument_values,
                )
                .map(Flow::Continue)
            }
            MirValue::Constructor { name, mut args }
                if name.starts_with("@RunConfigBuilderMethod.") && args.len() == 1 =>
            {
                let builder = args.pop().expect("one builder argument");
                let MirValue::Constructor {
                    name: builder_name,
                    args: builder_args,
                } = builder
                else {
                    unreachable!("guarded RunConfigBuilder method payload")
                };
                let entries = match builder_args.as_slice() {
                    [MirValue::Array(entries)] if builder_name == "@RunConfigBuilder" => {
                        entries.clone()
                    }
                    _ => {
                        return Err(at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "RunConfigBuilder payload is malformed",
                        ))
                    }
                };
                match (
                    name.trim_start_matches("@RunConfigBuilderMethod."),
                    argument_values.as_slice(),
                ) {
                    ("with_extension", [MirValue::String(key), value]) => {
                        let mut entries = entries;
                        entries.push(MirValue::Tuple(vec![
                            MirValue::String(key.clone()),
                            value.clone(),
                        ]));
                        self.allocate(MirValue::Constructor {
                            name: "@RunConfigBuilder".into(),
                            args: vec![MirValue::Array(entries)],
                        })
                        .map(Flow::Continue)
                    }
                    ("finish", []) => {
                        let extensions = entries
                            .into_iter()
                            .filter_map(|entry| match entry {
                                MirValue::Tuple(mut pair) if pair.len() == 2 => {
                                    let value = pair.pop()?;
                                    let MirValue::String(key) = pair.pop()? else {
                                        return None;
                                    };
                                    Some((key, value))
                                }
                                _ => None,
                            })
                            .collect();
                        self.allocate(MirValue::Constructor {
                            name: "RunConfig".into(),
                            args: vec![MirValue::Record(extensions)],
                        })
                        .map(Flow::Continue)
                    }
                    _ => Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "RunConfigBuilder method argument mismatch",
                    )),
                }
            }
            MirValue::Constructor { name, mut args }
                if name.starts_with("@PrecedenceBuilderMethod.") && args.len() == 1 =>
            {
                let builder = args.pop().expect("one precedence builder argument");
                self.call_precedence_builder_method(
                    function,
                    expr,
                    name.trim_start_matches("@PrecedenceBuilderMethod."),
                    builder,
                    argument_values,
                )
                .map(Flow::Continue)
            }
            MirValue::Constructor { name, mut args }
                if name.starts_with("@OpLevelMethod.") && args.len() == 1 =>
            {
                let builder = args.pop().expect("one operator level argument");
                self.call_op_level_method(
                    function,
                    expr,
                    name.trim_start_matches("@OpLevelMethod."),
                    builder,
                    argument_values,
                )
                .map(Flow::Continue)
            }
            MirValue::Constructor { name, mut args }
                if name.starts_with("@OpBuilderMethod.") && args.len() == 1 =>
            {
                let builder = args.pop().expect("one OpBuilder argument");
                self.call_op_builder_method(
                    function,
                    expr,
                    name.trim_start_matches("@OpBuilderMethod."),
                    builder,
                    argument_values,
                )
                .map(Flow::Continue)
            }
            MirValue::Constructor { name, args } if name == "@ParseDoBind" => self
                .invoke_callable(
                    function,
                    expr,
                    MirValue::Constructor { name, args },
                    argument_values,
                )
                .map(Flow::Continue),
            MirValue::Closure(closure) => self
                .call_closure(closure, argument_values)
                .map(Flow::Continue),
            MirValue::String(name) if name.starts_with("@callable:") => {
                let name = &name[10..];
                if name.starts_with("std.errors.") || matches!(name, "Box.of" | "Box.unbox") {
                    if let Some(flow) =
                        self.call_prelude_adt_operation(function, expr, name, &argument_values)?
                    {
                        return Ok(flow);
                    }
                }
                if let Some(result) =
                    self.call_collection_update(function, expr, name, &argument_values)
                {
                    return result;
                }
                if is_registered_std_operation(name) {
                    return self
                        .call_named_operation(function, expr, name, argument_values)
                        .map(Flow::Continue);
                }
                self.program
                    .function_indices
                    .get(name)
                    .copied()
                    .ok_or_else(|| {
                        at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.mir.function_unresolved",
                            format!("callee unresolved: {name}"),
                        )
                    })
                    .and_then(|index| self.call_function(index, argument_values))
                    .map(Flow::Continue)
            }
            MirValue::ParserMethod { parser, method } => {
                if let Some(operation) = parser_method_operation(&method) {
                    let mut operation_args = Vec::with_capacity(1 + argument_values.len());
                    operation_args.push(MirValue::Parser(parser));
                    operation_args.extend(argument_values);
                    return self
                        .call_named_operation(function, expr, operation, operation_args)
                        .map(Flow::Continue);
                }
                let value = match (method.as_str(), argument_values.as_slice()) {
                    ("or", [MirValue::Parser(right)]) => {
                        MirValue::Parser(ParserValue::Or(Box::new(parser), Box::new(right.clone())))
                    }
                    ("then", [MirValue::Parser(right)]) => MirValue::Parser(ParserValue::Then(
                        Box::new(parser),
                        Box::new(right.clone()),
                    )),
                    ("map", [MirValue::Closure(mapper)]) => {
                        MirValue::Parser(ParserValue::Map(Box::new(parser), mapper.clone()))
                    }
                    ("map", [MirValue::String(mapper)]) if mapper.starts_with("@callable:") => {
                        MirValue::Parser(ParserValue::MapFunction(
                            Box::new(parser),
                            mapper[10..].to_owned(),
                        ))
                    }
                    ("and_then", [MirValue::Closure(mapper)]) => {
                        MirValue::Parser(ParserValue::AndThen(Box::new(parser), mapper.clone()))
                    }
                    ("and_then", [MirValue::String(mapper)])
                        if mapper.starts_with("@callable:") =>
                    {
                        MirValue::Parser(ParserValue::AndThenFunction(
                            Box::new(parser),
                            mapper[10..].to_owned(),
                        ))
                    }
                    ("skip_l", [MirValue::Parser(right)]) => MirValue::Parser(ParserValue::SkipL(
                        Box::new(parser),
                        Box::new(right.clone()),
                    )),
                    ("skip_r", [MirValue::Parser(right)]) => MirValue::Parser(ParserValue::SkipR(
                        Box::new(parser),
                        Box::new(right.clone()),
                    )),
                    _ => {
                        return Err(at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.mir.type_contract_missing",
                            format!("parser method argument mismatch: {method}"),
                        ))
                    }
                };
                self.allocate(value).map(Flow::Continue)
            }
            _ => Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.function_unresolved",
                "callee is not callable",
            )),
        }
    }

    /// Evaluates built-in operations for `Box`, `Option`, and `Result`.
    fn call_prelude_adt_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: &[MirValue],
    ) -> Result<Option<Flow>, MirDiagnostic> {
        if !name.starts_with("Option.")
            && !name.starts_with("Result.")
            && !name.starts_with("std.errors.")
            && !matches!(name, "Box.of" | "Box.unbox")
        {
            return Ok(None);
        }
        let mismatch = |message: &str| {
            at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.type_contract_missing",
                message,
            )
        };
        let unary = |value: &MirValue, variant: &str| adt_payload(value, variant);

        let value = match (name, args) {
            ("Box.of", [value]) => {
                MirValue::UniqueBox(MirBox(Rc::new(RefCell::new(Some(value.clone())))))
            }
            ("Box.unbox", [MirValue::UniqueBox(boxed)]) => {
                boxed.0.borrow_mut().take().ok_or_else(|| {
                    at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "ownership.unique.use_after_move",
                        "Box の内容は既に取り出されています",
                    )
                })?
            }
            ("Option.is_some", [value]) => match unary(value, "Some") {
                Some(Some(_)) => MirValue::Bool(true),
                Some(None) => return Err(mismatch("Option.Some payload is missing")),
                None if unary(value, "None") == Some(None) => MirValue::Bool(false),
                None => return Err(mismatch("Option.is_some requires Option")),
            },
            ("Option.is_none", [value]) => match unary(value, "None") {
                Some(None) => MirValue::Bool(true),
                Some(Some(_)) => return Err(mismatch("Option.None must not have a payload")),
                None if matches!(unary(value, "Some"), Some(Some(_))) => MirValue::Bool(false),
                None if unary(value, "Some") == Some(None) => {
                    return Err(mismatch("Option.Some payload is missing"))
                }
                None => return Err(mismatch("Option.is_none requires Option")),
            },
            ("Option.unwrap_or", [value, default]) => match unary(value, "Some") {
                Some(Some(value)) => value,
                Some(None) => return Err(mismatch("Option.Some payload is missing")),
                None if unary(value, "None") == Some(None) => default.clone(),
                None => return Err(mismatch("Option.unwrap_or requires Option")),
            },
            ("Option.expect", [value, MirValue::String(message)]) => match unary(value, "Some") {
                Some(Some(value)) => value,
                Some(None) => return Err(mismatch("Option.Some payload is missing")),
                None if unary(value, "None") == Some(None) => {
                    return Ok(Some(Flow::Panic(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.program.panic",
                        message.clone(),
                    ))))
                }
                None => return Err(mismatch("Option.expect requires Option")),
            },
            ("Option.ok_or", [value, error]) => match unary(value, "Some") {
                Some(Some(value)) => adt("Ok", vec![value]),
                Some(None) => return Err(mismatch("Option.Some payload is missing")),
                None if unary(value, "None") == Some(None) => {
                    return self.call_adt_callback(
                        function,
                        expr,
                        error,
                        Vec::new(),
                        |_, error| Ok(adt("Err", vec![error])),
                    );
                }
                None => return Err(mismatch("Option.ok_or requires Option")),
            },
            ("Result.ok", [value]) => adt("Ok", vec![value.clone()]),
            ("Result.err", [value]) => adt("Err", vec![value.clone()]),
            ("Result.is_ok", [value]) => match unary(value, "Ok") {
                Some(Some(_)) => MirValue::Bool(true),
                Some(None) => return Err(mismatch("Result.Ok payload is missing")),
                None if matches!(unary(value, "Err"), Some(Some(_))) => MirValue::Bool(false),
                None if unary(value, "Err") == Some(None) => {
                    return Err(mismatch("Result.Err payload is missing"))
                }
                None => return Err(mismatch("Result.is_ok requires Result")),
            },
            ("Result.is_err", [value]) => match unary(value, "Err") {
                Some(Some(_)) => MirValue::Bool(true),
                Some(None) => return Err(mismatch("Result.Err payload is missing")),
                None if matches!(unary(value, "Ok"), Some(Some(_))) => MirValue::Bool(false),
                None if unary(value, "Ok") == Some(None) => {
                    return Err(mismatch("Result.Ok payload is missing"))
                }
                None => return Err(mismatch("Result.is_err requires Result")),
            },
            ("Result.unwrap_or", [value, default]) => match unary(value, "Ok") {
                Some(Some(value)) => value,
                Some(None) => return Err(mismatch("Result.Ok payload is missing")),
                None if unary(value, "Err").is_some() => default.clone(),
                None => return Err(mismatch("Result.unwrap_or requires Result")),
            },
            ("Result.expect", [value, MirValue::String(message)]) => match unary(value, "Ok") {
                Some(Some(value)) => value,
                Some(None) => return Err(mismatch("Result.Ok payload is missing")),
                None if unary(value, "Err").is_some() => {
                    return Ok(Some(Flow::Panic(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.program.panic",
                        message.clone(),
                    ))))
                }
                None => return Err(mismatch("Result.expect requires Result")),
            },
            ("Result.to_option", [value]) => match unary(value, "Ok") {
                Some(Some(value)) => adt("Some", vec![value]),
                Some(None) => return Err(mismatch("Result.Ok payload is missing")),
                None if unary(value, "Err").is_some() => adt("None", Vec::new()),
                None => return Err(mismatch("Result.to_option requires Result")),
            },
            ("Result.from_option", [value, error]) => match unary(value, "Some") {
                Some(Some(value)) => adt("Ok", vec![value]),
                Some(None) => return Err(mismatch("Option.Some payload is missing")),
                None if unary(value, "None") == Some(None) => adt("Err", vec![error.clone()]),
                None => return Err(mismatch("Result.from_option requires Option")),
            },
            ("Option.match", [value, some, none]) => match unary(value, "Some") {
                Some(Some(value)) => {
                    return self.call_adt_callback(
                        function,
                        expr,
                        some,
                        vec![value],
                        |_, value| Ok(value),
                    );
                }
                Some(None) => return Err(mismatch("Option.Some payload is missing")),
                None if unary(value, "None") == Some(None) => {
                    return self
                        .call_adt_callback(function, expr, none, Vec::new(), |_, value| Ok(value));
                }
                None => return Err(mismatch("Option.match requires Option")),
            },
            ("Result.match", [value, ok, err]) => match unary(value, "Ok") {
                Some(Some(value)) => {
                    return self
                        .call_adt_callback(function, expr, ok, vec![value], |_, value| Ok(value));
                }
                Some(None) => return Err(mismatch("Result.Ok payload is missing")),
                None => match unary(value, "Err") {
                    Some(Some(value)) => {
                        return self.call_adt_callback(
                            function,
                            expr,
                            err,
                            vec![value],
                            |_, value| Ok(value),
                        );
                    }
                    Some(None) => return Err(mismatch("Result.Err payload is missing")),
                    None => return Err(mismatch("Result.match requires Result")),
                },
            },
            ("Option.unwrap_or_else", [value, default]) => match unary(value, "Some") {
                Some(Some(value)) => value,
                Some(None) => return Err(mismatch("Option.Some payload is missing")),
                None if unary(value, "None") == Some(None) => {
                    return self.call_adt_callback(
                        function,
                        expr,
                        default,
                        Vec::new(),
                        |_, value| Ok(value),
                    );
                }
                None => return Err(mismatch("Option.unwrap_or_else requires Option")),
            },
            ("Result.unwrap_or_else", [value, default]) => match unary(value, "Ok") {
                Some(Some(value)) => value,
                Some(None) => return Err(mismatch("Result.Ok payload is missing")),
                None => match unary(value, "Err") {
                    Some(Some(error)) => {
                        return self.call_adt_callback(
                            function,
                            expr,
                            default,
                            vec![error],
                            |_, value| Ok(value),
                        );
                    }
                    Some(None) => return Err(mismatch("Result.Err payload is missing")),
                    None => return Err(mismatch("Result.unwrap_or_else requires Result")),
                },
            },
            ("Option.map", [value, mapper]) => match unary(value, "Some") {
                Some(Some(value)) => {
                    return self.call_adt_callback(
                        function,
                        expr,
                        mapper,
                        vec![value],
                        |_, value| Ok(adt("Some", vec![value])),
                    );
                }
                Some(None) => return Err(mismatch("Option.Some payload is missing")),
                None if unary(value, "None") == Some(None) => adt("None", Vec::new()),
                None => return Err(mismatch("Option.map requires Option")),
            },
            ("Option.and_then" | "std.errors.option.and_then", [value, mapper]) => {
                match unary(value, "Some") {
                    Some(Some(value)) => {
                        return self.call_adt_callback(
                            function,
                            expr,
                            mapper,
                            vec![value],
                            |_, value| Ok(value),
                        );
                    }
                    Some(None) => return Err(mismatch("Option.Some payload is missing")),
                    None if unary(value, "None") == Some(None) => adt("None", Vec::new()),
                    None => return Err(mismatch("Option.and_then requires Option")),
                }
            }
            ("Option.tap_some", [value, observer]) => match unary(value, "Some") {
                Some(Some(payload)) => {
                    let (original, expression) = (value.clone(), expr.id);
                    return self.call_adt_callback(
                        function,
                        expr,
                        observer,
                        vec![payload],
                        move |machine, observed| {
                            if observed != MirValue::Unit {
                                return Err(machine.expr_error(
                                    function,
                                    expression,
                                    "execution.mir.type_contract_missing",
                                    "Option.tap_some callback must return Unit",
                                ));
                            }
                            Ok(original)
                        },
                    );
                }
                Some(None) => return Err(mismatch("Option.Some payload is missing")),
                None if unary(value, "None") == Some(None) => value.clone(),
                None => return Err(mismatch("Option.tap_some requires Option")),
            },
            ("Result.map", [value, mapper]) => match unary(value, "Ok") {
                Some(Some(payload)) => {
                    return self.call_adt_callback(
                        function,
                        expr,
                        mapper,
                        vec![payload],
                        |_, value| Ok(adt("Ok", vec![value])),
                    );
                }
                Some(None) => return Err(mismatch("Result.Ok payload is missing")),
                None if unary(value, "Err").is_some() => value.clone(),
                None => return Err(mismatch("Result.map requires Result")),
            },
            ("Result.map_err" | "std.errors.result.map_error", [value, mapper]) => {
                match unary(value, "Err") {
                    Some(Some(error)) => {
                        return self.call_adt_callback(
                            function,
                            expr,
                            mapper,
                            vec![error],
                            |_, value| Ok(adt("Err", vec![value])),
                        );
                    }
                    Some(None) => return Err(mismatch("Result.Err payload is missing")),
                    None if unary(value, "Ok").is_some() => value.clone(),
                    None => return Err(mismatch("Result.map_err requires Result")),
                }
            }
            ("Result.and_then" | "std.errors.result.and_then", [value, mapper]) => {
                match unary(value, "Ok") {
                    Some(Some(payload)) => {
                        return self.call_adt_callback(
                            function,
                            expr,
                            mapper,
                            vec![payload],
                            |_, value| Ok(value),
                        );
                    }
                    Some(None) => return Err(mismatch("Result.Ok payload is missing")),
                    None if unary(value, "Err").is_some() => value.clone(),
                    None => return Err(mismatch("Result.and_then requires Result")),
                }
            }
            ("Result.or_else", [value, mapper]) => match unary(value, "Err") {
                Some(Some(error)) => {
                    return self.call_adt_callback(
                        function,
                        expr,
                        mapper,
                        vec![error],
                        |_, value| Ok(value),
                    );
                }
                Some(None) => return Err(mismatch("Result.Err payload is missing")),
                None if unary(value, "Ok").is_some() => value.clone(),
                None => return Err(mismatch("Result.or_else requires Result")),
            },
            ("Result.tap_ok", [value, observer]) => match unary(value, "Ok") {
                Some(Some(payload)) => {
                    let (original, expression) = (value.clone(), expr.id);
                    return self.call_adt_callback(
                        function,
                        expr,
                        observer,
                        vec![payload],
                        move |machine, observed| {
                            if observed != MirValue::Unit {
                                return Err(machine.expr_error(
                                    function,
                                    expression,
                                    "execution.mir.type_contract_missing",
                                    "Result.tap_ok callback must return Unit",
                                ));
                            }
                            Ok(original)
                        },
                    );
                }
                Some(None) => return Err(mismatch("Result.Ok payload is missing")),
                None if unary(value, "Err").is_some() => value.clone(),
                None => return Err(mismatch("Result.tap_ok requires Result")),
            },
            ("Result.tap_err", [value, observer]) => match unary(value, "Err") {
                Some(Some(payload)) => {
                    let (original, expression) = (value.clone(), expr.id);
                    return self.call_adt_callback(
                        function,
                        expr,
                        observer,
                        vec![payload],
                        move |machine, observed| {
                            if observed != MirValue::Unit {
                                return Err(machine.expr_error(
                                    function,
                                    expression,
                                    "execution.mir.type_contract_missing",
                                    "Result.tap_err callback must return Unit",
                                ));
                            }
                            Ok(original)
                        },
                    );
                }
                Some(None) => return Err(mismatch("Result.Err payload is missing")),
                None if unary(value, "Ok").is_some() => value.clone(),
                None => return Err(mismatch("Result.tap_err requires Result")),
            },
            _ => return Ok(None),
        };
        self.allocate(value).map(Flow::Continue).map(Some)
    }

    fn call_adt_callback(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        callback: &MirValue,
        arguments: Vec<MirValue>,
        finish: impl FnOnce(&mut Machine<'_>, MirValue) -> Result<MirValue, MirDiagnostic> + 'static,
    ) -> Result<Option<Flow>, MirDiagnostic> {
        let result = self.invoke_callable(function, expr, callback.clone(), arguments);
        self.after_value(result.map(Flow::Continue), move |machine, value| {
            let result = finish(machine, value)?;
            machine.allocate(result).map(Flow::Continue)
        })
        .map(Some)
    }

    fn invoke_callable(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        callable: MirValue,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        match callable {
            MirValue::Closure(closure) => self.call_closure(closure, args),
            MirValue::Constructor {
                name,
                args: bind_args,
            } if name == "@ParseDoBind" => {
                let [MirValue::UInt(id)] = bind_args.as_slice() else {
                    return Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "parse.do.bind_invalid",
                        "do-notation bind token is invalid",
                    ));
                };
                let id = u64::try_from(*id).map_err(|_| {
                    at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "parse.do.bind_invalid",
                        "do-notation bind token is outside u64 range",
                    )
                })?;
                let [MirValue::Parser(parser)] = args.as_slice() else {
                    return Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "do-notation bind expects one Parser",
                    ));
                };
                let (source, base, offset) = self
                    .parse_do_bind_states
                    .get(&id)
                    .map(|state| (state.source.clone(), state.base, state.offset))
                    .ok_or_else(|| {
                        at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "parse.do.bind_stale",
                            "do-notation bind token is stale",
                        )
                    })?;
                let mut reply = self.parse_parser_reply_at(parser, &source, base + offset)?;
                reply.offset += offset;
                reply.consumed |= offset > 0;
                if let Some(value) = reply.value.take() {
                    if let Some(state) = self.parse_do_bind_states.get_mut(&id) {
                        state.offset = reply.offset;
                    }
                    Ok(value)
                } else {
                    if let Some(state) = self.parse_do_bind_states.get_mut(&id) {
                        state.failure = Some(reply);
                    }
                    Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "parse.do.bind_failed",
                        "do-notation bound parser failed",
                    ))
                }
            }
            MirValue::String(name) if name.starts_with("@callable:") => {
                let name = &name[10..];
                if is_registered_std_operation(name) {
                    return self.call_named_operation(function, expr, name, args);
                }
                let index = self
                    .program
                    .function_indices
                    .get(name)
                    .copied()
                    .ok_or_else(|| {
                        at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.mir.function_unresolved",
                            format!("callback unresolved: {name}"),
                        )
                    })?;
                self.call_function(index, args)
            }
            _ => Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.type_contract_missing",
                "Prelude callback is not callable",
            )),
        }
    }

    fn drive_scope_tasks(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        scope_id: u64,
        timeout: Option<Duration>,
    ) -> Result<ScopeJoin, MirDiagnostic> {
        let task_ids = self.task_scopes.get(&scope_id).cloned().unwrap_or_default();
        if let Some(task_id) = task_ids
            .iter()
            .copied()
            .find(|id| self.cancelled_tasks.get(id).is_some_and(Option::is_some))
        {
            let reason = self.cancelled_tasks.remove(&task_id).flatten().unwrap();
            self.joined_task_ids.insert(task_id);
            return Ok(ScopeJoin::Failed(mir_async_error(
                "Cancelled",
                &reason,
                "task",
            )));
        }
        let mut completed = true;
        for task_id in task_ids {
            if self.cancelled_tasks.remove(&task_id).is_some() {
                self.joined_task_ids.insert(task_id);
                continue;
            }
            let delay = self.pending_tasks.get(&task_id).and_then(mir_future_delay);
            if matches!((delay, timeout), (Some(delay), Some(limit)) if delay > limit) {
                completed = false;
                continue;
            }
            if let Some(future) = self.pending_tasks.remove(&task_id) {
                self.joined_task_ids.insert(task_id);
                let result = self.join_task_future(function, expr, future)?;
                if adt_payload(&result, "Err").is_some() {
                    return Ok(ScopeJoin::Failed(result));
                }
            }
        }
        if completed {
            if let Some(tasks) = self.task_scopes.get_mut(&scope_id) {
                tasks.clear();
            }
        }
        Ok(if completed {
            ScopeJoin::Complete
        } else {
            ScopeJoin::TimedOut
        })
    }

    fn cancel_scope_tasks(&mut self, scope_id: u64) {
        if let Some(token) = self.task_scope_tokens.get(&scope_id) {
            token.set(true);
        }
        let task_ids = self.task_scopes.get(&scope_id).cloned().unwrap_or_default();
        if self.scheduler.enabled {
            for &task_id in &task_ids {
                self.request_task_cancellation(task_id, None);
            }
        }
        for task_id in task_ids {
            if self.scheduler.enabled {
                // 取消しでスコープの後始末が実行されてから、結果を破棄する。
                let deadline =
                    self.scheduler_now() + self.options.budget.cleanup_wall_time.as_nanos() as i128;
                let _ = self.wait_scoped_task(task_id, Some(deadline));
            }
            self.forget_task(task_id);
            self.joined_task_ids.insert(task_id);
        }
        if let Some(tasks) = self.task_scopes.get_mut(&scope_id) {
            tasks.clear();
        }
    }

    fn close_task_scope(&mut self, scope_id: u64) {
        self.task_scopes.remove(&scope_id);
        self.task_scope_tokens.remove(&scope_id);
    }

    fn join_task_future(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        future: MirValue,
    ) -> Result<MirValue, MirDiagnostic> {
        let outcome = self.drive_future(function, expr, future);
        Self::task_completion_value(outcome)
    }

    fn task_completion_value(
        outcome: Result<MirValue, MirDiagnostic>,
    ) -> Result<MirValue, MirDiagnostic> {
        match outcome {
            Ok(value) => Ok(adt("Ok", vec![value])),
            Err(error) if error.code.as_ref() == "execution.program.panic" => {
                let causes = error
                    .details
                    .get("cleanup_failures")
                    .and_then(JsonValue::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|failure| failure.get("message")?.as_str())
                    .map(|message| {
                        MirValue::Record(BTreeMap::from([
                            ("kind".into(), adt("TaskFailure", Vec::new())),
                            ("message".into(), MirValue::String(message.into())),
                            ("metadata".into(), MirValue::Map(Vec::new())),
                            ("origin".into(), adt("Task", Vec::new())),
                            ("span".into(), adt("None", Vec::new())),
                        ]))
                    })
                    .collect();
                Ok(mir_async_error_with_causes(
                    "TaskFailure",
                    &error.message,
                    "task",
                    causes,
                ))
            }
            Err(error) => Err(error),
        }
    }

    fn drive_future(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        future: MirValue,
    ) -> Result<MirValue, MirDiagnostic> {
        let MirValue::Constructor { name, args } = future else {
            return Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.type_contract_missing",
                "task payload is not a Future",
            ));
        };
        match (name.as_str(), args.as_slice()) {
            ("@Future.Ready", [value]) => Ok(value.clone()),
            ("@Future.Body", [closure @ MirValue::Closure(_)]) => {
                self.invoke_callable(function, expr, closure.clone(), Vec::new())
            }
            ("@Future.ChannelSend", [channel, message])
                if ChannelEndpoint::from_value(channel, ChannelDirection::Sender).is_some() =>
            {
                let sender =
                    ChannelEndpoint::from_value(channel, ChannelDirection::Sender).unwrap();
                Ok(if sender.channel.closed.get() {
                    sender.channel.observations.borrow_mut().discarded(1);
                    mir_async_error("ChannelClosed", "channel is closed", "channel")
                } else if sender.channel.queue.borrow().len() >= sender.channel.capacity {
                    sender.channel.observations.borrow_mut().discarded(1);
                    mir_async_error(
                        "Backpressure",
                        "channel send is pending because capacity is full",
                        "channel",
                    )
                } else {
                    sender
                        .channel
                        .enqueue(message.clone(), self.scheduler_now());
                    adt("Ok", vec![MirValue::Unit])
                })
            }
            ("@Future.ChannelReceive", [channel])
                if ChannelEndpoint::from_value(channel, ChannelDirection::Receiver).is_some() =>
            {
                let receiver =
                    ChannelEndpoint::from_value(channel, ChannelDirection::Receiver).unwrap();
                let now = self.scheduler_now();
                let item = receiver.channel.dequeue(now, now);
                Ok(match item {
                    Some(value) => adt("Ok", vec![value]),
                    None if receiver.channel.closed.get() => {
                        mir_async_error("ChannelClosed", "channel is closed and empty", "channel")
                    }
                    None => mir_async_error(
                        "ChannelEmpty",
                        "channel receive is pending because the open channel is empty",
                        "channel",
                    ),
                })
            }
            ("@Future.ActorAsk", [actor, builder, decoder, duration])
                if mir_opaque_id(actor, "@ActorRef").is_some()
                    && mir_timer_duration(duration).is_some() =>
            {
                let actor_id =
                    mir_opaque_id(actor, "@ActorRef").expect("actor ref shape was checked");
                let duration = mir_timer_duration(duration).expect("duration shape was checked");
                self.drive_actor_ask(
                    function,
                    expr,
                    actor_id,
                    builder.clone(),
                    decoder.clone(),
                    duration,
                )
            }
            ("@Future.ActorHandle", [MirValue::UInt(actor_id), message]) => {
                self.drive_actor_handler(function, expr, *actor_id as u64, message.clone())
            }
            ("@Future.Sleep", [duration]) if mir_timer_duration(duration).is_some() => {
                if self.scheduler.enabled {
                    let target = self.scheduler_now()
                        + mir_timer_duration(duration).unwrap().as_nanos() as i128;
                    Self::value_from_flow(Ok(Flow::Suspended(Suspension::new(
                        SuspensionRequest::Timer(target),
                    ))))
                } else {
                    Ok(MirValue::Unit)
                }
            }
            ("@Future.Map", [source, mapper]) => {
                let result = self.drive_future(function, expr, source.clone());
                let expression = expr.id;
                let mapper = mapper.clone();
                let flow = self.after_value(result.map(Flow::Continue), move |machine, value| {
                    let expr = machine.expr(function, expression)?.clone();
                    machine
                        .invoke_callable(function, &expr, mapper, vec![value])
                        .map(Flow::Continue)
                });
                Self::value_from_flow(flow)
            }
            ("@Future.Timeout", [source, duration]) => {
                let limit = mir_timer_duration(duration).ok_or_else(|| {
                    at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "timeout Future duration is invalid",
                    )
                })?;
                let waited = mir_future_delay(source).ok_or_else(|| {
                    at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "timeout Future source is invalid",
                    )
                })?;
                if waited > limit {
                    Ok(mir_async_error("Timeout", "async timeout", "timer"))
                } else {
                    let result = self.drive_future(function, expr, source.clone());
                    let flow = self.after_value(result.map(Flow::Continue), |_, value| {
                        Ok(Flow::Continue(adt("Ok", vec![value])))
                    });
                    Self::value_from_flow(flow)
                }
            }
            ("@Future.Select", [MirValue::Array(futures), timeout @ ..]) => {
                let cleanup_timeout = if let [duration] = timeout {
                    let Some(duration) = mir_timer_duration(duration) else {
                        return self.allocate(mir_async_error(
                            "InvalidConfiguration",
                            "Future の回収期限が無効です",
                            "task",
                        ));
                    };
                    Some(duration)
                } else {
                    None
                };
                self.schedule_select(function, expr.id, futures, cleanup_timeout)
            }
            _ => Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.type_contract_missing",
                "Future representation is invalid",
            )),
        }
    }

    pub(super) fn call_closure(
        &mut self,
        closure: ClosureValue,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        if closure.params.len() != args.len() {
            return Err(MirDiagnostic::new(
                "execution.mir.control_invalid",
                "closure arity mismatch",
            ));
        }
        if self.frames.len() >= self.options.budget.max_call_depth {
            return Err(self.budget_error("call_depth"));
        }
        if closure
            .sync_invoked
            .as_ref()
            .is_some_and(|invoked| invoked.replace(true))
        {
            return Err(MirDiagnostic::new(
                "ownership.unique.use_after_move",
                "同期資源を所有するクロージャは既に実行されました",
            ));
        }
        let mut locals = closure.captures.clone();
        for (name, value) in closure.params.iter().cloned().zip(args) {
            locals.insert(name, Rc::new(RefCell::new(value)));
        }
        self.frames.push(Frame {
            function: closure.function,
            locals,
            current_expr: None,
            resumption: None,
        });
        self.update_profile_stack();
        self.usage.peak_call_depth = self.usage.peak_call_depth.max(self.frames.len());
        let flow = self.eval_expr_in_position(closure.function, closure.body, true);
        let result = self.finish_frame(flow, FrameCompletion::Function(None));
        Self::value_from_flow(result)
    }

    fn eval_effect_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        qualified_name: &str,
        standard_io: bool,
        argument: MirValue,
    ) -> Evaluation {
        let (effect_name, operation_name) = qualified_name
            .rsplit_once("::")
            .or_else(|| qualified_name.rsplit_once('.'))
            .unwrap_or((qualified_name, qualified_name));
        let selected = self.find_effect_handler(effect_name, operation_name, standard_io);
        let Some((handler_id, operation)) = selected else {
            if standard_io && effect_name == "Io" {
                return self
                    .perform_standard_io(operation_name, argument)
                    .map(Flow::Continue);
            }
            if reml_contracts::stdlib_api::is_time_sleep_effect(qualified_name) {
                if let MirValue::Tuple(args) = argument {
                    return self
                        .call_named_operation(function, expr, "std.time.sleep", args)
                        .map(Flow::Continue);
                }
                return self
                    .allocate(mir_async_error(
                        "InvalidConfiguration",
                        "Time.sleep には Duration と Cancellation が必要です",
                        "timer",
                    ))
                    .map(Flow::Continue);
            }
            return Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "effects.handler.unhandled_operation",
                format!("操作 `{qualified_name}` を処理するハンドラがありません"),
            ));
        };
        Ok(Flow::Suspended(Suspension::new(
            SuspensionRequest::Effect {
                handler_id,
                operation,
                function,
                expression: expr.id,
                argument,
            },
        )))
    }

    fn find_effect_handler(
        &self,
        effect: &str,
        operation: &str,
        standard_io: bool,
    ) -> Option<(u64, usize)> {
        self.effect_handlers.iter().rev().find_map(|active| {
            let standard_handler = active.handler.owner.as_deref()
                == Some(reml_contracts::stdlib_api::STANDARD_IO_EFFECT_OWNER);
            if standard_handler != standard_io
                || active.handler.name.rsplit("::").next() != Some(effect)
            {
                return None;
            }
            active
                .handler
                .entries
                .iter()
                .position(|entry| {
                    matches!(entry, reml_mir::MirHandlerEntry::Operation { name, .. } if name == operation)
                })
                .map(|operation| (active.id, operation))
        })
    }

    fn run_handled(
        &mut self,
        active: ActiveEffectHandler,
        run: impl FnOnce(&mut Self) -> Evaluation,
    ) -> Evaluation {
        self.effect_handlers.push(active.clone());
        let result = run(self);
        self.effect_handlers.pop();
        self.finish_handled(active, result)
    }

    fn finish_handled(&mut self, active: ActiveEffectHandler, result: Evaluation) -> Evaluation {
        match Self::normalize_flow(result)? {
            Flow::Continue(value) => {
                let return_entry = active.handler.entries.iter().find_map(|entry| match entry {
                    reml_mir::MirHandlerEntry::Return {
                        value_ident, body, ..
                    } => Some((value_ident.clone(), *body)),
                    _ => None,
                });
                if let Some((value_ident, body)) = return_entry {
                    let mut locals = active.locals;
                    locals.insert(value_ident, Rc::new(RefCell::new(value)));
                    self.eval_handler_frame(active.function, body, locals, None)
                } else {
                    Ok(Flow::Continue(value))
                }
            }
            Flow::Suspended(suspension) => {
                if matches!(&suspension.request, SuspensionRequest::Effect { handler_id, .. } if *handler_id == active.id)
                {
                    self.run_effect_clause(active, suspension)
                } else {
                    Ok(Flow::Suspended(suspension.wrap(
                        move |machine, resume, input| {
                            machine.run_handled(active, |machine| resume(machine, input))
                        },
                    )))
                }
            }
            flow => Ok(flow),
        }
    }

    fn run_effect_clause(
        &mut self,
        active: ActiveEffectHandler,
        mut suspended: Suspension,
    ) -> Evaluation {
        let SuspensionRequest::Effect {
            operation,
            function,
            expression,
            argument,
            ..
        } = &mut suspended.request
        else {
            unreachable!("効果操作の中断で操作節を開始する");
        };
        let (operation, function, expression) = (*operation, *function, *expression);
        let argument = std::mem::replace(argument, MirValue::Unit);
        let reml_mir::MirHandlerEntry::Operation {
            name, params, body, ..
        } = &active.handler.entries[operation]
        else {
            unreachable!("操作の中断には対応する操作節がある");
        };

        let has_resume = params.last().is_some_and(|param| param.name == "resume");
        let value_params = &params[..params.len() - usize::from(has_resume)];
        let arguments = match (value_params.len(), argument) {
            (0, _) => Vec::new(),
            (1, value) => vec![value],
            (count, MirValue::Tuple(values)) if count == values.len() => values,
            _ => {
                return Err(self.expr_error(
                    function,
                    expression,
                    "execution.mir.type_contract_missing",
                    format!("効果操作の引数が一致しません: {name}"),
                ))
            }
        };

        let mut locals = active.locals.clone();
        locals.extend(
            value_params
                .iter()
                .zip(arguments)
                .map(|(param, value)| (param.name.clone(), Rc::new(RefCell::new(value)))),
        );
        let continuation = Rc::new(RefCell::new(Some(suspended)));
        let resumption = has_resume.then(|| Resumption {
            handler: active.clone(),
            continuation: continuation.clone(),
        });
        let result = self.eval_handler_frame(active.function, *body, locals, resumption);
        self.after_evaluation(result, move |machine, result| {
            if let Some(abandoned) = continuation.take() {
                let id = active.id;
                let cleanup = machine.run_handled(active, |machine| {
                    abandoned.resume(
                        machine,
                        Ok(Flow::EffectAbort {
                            handler_id: id,
                            value: MirValue::Unit,
                        }),
                    )
                });
                return machine.after_evaluation(cleanup, move |_, cleanup| match cleanup {
                    Ok(Flow::EffectAbort { handler_id, .. }) if handler_id == id => {
                        Self::effect_clause_result(result)
                    }
                    other => other,
                });
            }
            Self::effect_clause_result(result)
        })
    }

    fn effect_clause_result(result: Evaluation) -> Evaluation {
        match result? {
            Flow::Return(value) | Flow::Propagate(value) => Ok(Flow::Continue(value)),
            flow => Ok(flow),
        }
    }

    fn resume_effect(&mut self, function: usize, expression: usize, value: MirValue) -> Evaluation {
        let resumption = self
            .frames
            .last()
            .and_then(|frame| frame.resumption.clone());
        let Some((handler, suspended)) = resumption.and_then(|resumption| {
            resumption
                .continuation
                .take()
                .map(|suspended| (resumption.handler, suspended))
        }) else {
            return Err(self.expr_error(
                function,
                expression,
                "effects.handler.invalid_resume",
                "再開可能な継続がありません",
            ));
        };
        self.run_handled(handler, |machine| {
            suspended.resume(machine, Ok(Flow::Continue(value)))
        })
    }

    fn eval_handler_frame(
        &mut self,
        function: usize,
        body: usize,
        locals: BTreeMap<String, Slot>,
        resumption: Option<Resumption>,
    ) -> Evaluation {
        if self.frames.len() >= self.options.budget.max_call_depth {
            return Err(self.budget_error("call_depth"));
        }
        self.frames.push(Frame {
            function,
            locals,
            current_expr: None,
            resumption,
        });
        self.update_profile_stack();
        self.usage.peak_call_depth = self.usage.peak_call_depth.max(self.frames.len());
        let flow = self.eval_expr(function, body);
        self.finish_frame(flow, FrameCompletion::Handler)
    }

    fn eval_match(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        target: usize,
        arms: &[MirMatchArm],
        return_position: bool,
    ) -> Evaluation {
        let result = self.eval_expr(function, target);
        let source = expr.id;
        match result {
            Ok(Flow::Continue(value)) => {
                self.eval_match_arms(function, source, value, arms, return_position)
            }
            result => {
                let arms = arms.to_vec();
                self.after_value(result, move |machine, value| {
                    machine.eval_match_arms(function, source, value, &arms, return_position)
                })
            }
        }
    }

    fn eval_match_arms(
        &mut self,
        function: usize,
        source: usize,
        target: MirValue,
        arms: &[MirMatchArm],
        return_position: bool,
    ) -> Evaluation {
        for (index, arm) in arms.iter().enumerate() {
            let Some(bindings) = self.match_pattern_runtime(&arm.pattern, &target)? else {
                continue;
            };
            let saved = self
                .frames
                .last()
                .expect("match の実行フレームがある")
                .locals
                .clone();
            for (name, value) in bindings {
                self.bind(name, value);
            }
            if let Some(alias) = &arm.alias {
                self.bind(alias.clone(), target.clone());
            }
            if let Some(guard) = arm.guard {
                match self.eval_expr(function, guard) {
                    Ok(Flow::Continue(MirValue::Bool(true))) => {}
                    Ok(Flow::Continue(_)) => {
                        self.replace_locals(saved);
                        continue;
                    }
                    result => {
                        return self.finish_match_guard(
                            function,
                            source,
                            target,
                            &arms[index + 1..],
                            arm.body,
                            result,
                            saved,
                            return_position,
                        )
                    }
                }
            }
            drop(target);
            let result = self.eval_expr_in_position(function, arm.body, return_position);
            return self.finish_local_scope(result, saved);
        }
        Ok(Flow::Panic(self.expr_error(
            function,
            source,
            "execution.program.panic",
            "non-exhaustive match",
        )))
    }

    fn finish_match_guard(
        &mut self,
        function: usize,
        source: usize,
        target: MirValue,
        remaining: &[MirMatchArm],
        body: usize,
        result: Evaluation,
        saved: BTreeMap<String, Slot>,
        return_position: bool,
    ) -> Evaluation {
        match Self::normalize_flow(result) {
            Ok(Flow::Continue(MirValue::Bool(true))) => {
                drop(target);
                let result = self.eval_expr_in_position(function, body, return_position);
                self.finish_local_scope(result, saved)
            }
            Ok(Flow::Continue(_)) => {
                self.replace_locals(saved);
                self.eval_match_arms(function, source, target, remaining, return_position)
            }
            Ok(Flow::Suspended(suspension)) => {
                let locals = self.replace_locals(saved);
                let remaining = remaining.to_vec();
                Ok(Flow::Suspended(suspension.wrap(
                    move |machine, resume, input| {
                        let saved = machine.replace_locals(locals);
                        let result = resume(machine, input);
                        machine.finish_match_guard(
                            function,
                            source,
                            target,
                            &remaining,
                            body,
                            result,
                            saved,
                            return_position,
                        )
                    },
                )))
            }
            result => self.finish_local_scope(result, saved),
        }
    }

    fn replace_locals(&mut self, locals: BTreeMap<String, Slot>) -> BTreeMap<String, Slot> {
        let frame = self
            .frames
            .last_mut()
            .expect("ローカル束縛の実行フレームがある");
        std::mem::replace(&mut frame.locals, locals)
    }

    fn finish_local_scope(
        &mut self,
        result: Evaluation,
        saved: BTreeMap<String, Slot>,
    ) -> Evaluation {
        let locals = self.replace_locals(saved);
        match Self::normalize_flow(result) {
            Ok(Flow::Suspended(suspension)) => Ok(Flow::Suspended(suspension.wrap(
                move |machine, resume, input| {
                    let saved = machine.replace_locals(locals);
                    let result = resume(machine, input);
                    machine.finish_local_scope(result, saved)
                },
            ))),
            result => {
                drop(locals);
                self.close_dropped_io_handles();
                result
            }
        }
    }

    fn match_pattern_runtime(
        &mut self,
        pattern: &MirPattern,
        value: &MirValue,
    ) -> Result<Option<BTreeMap<String, MirValue>>, MirDiagnostic> {
        match_pattern(pattern, value, &mut |active, input| {
            self.evaluate_active_pattern(active, input)
        })
    }

    fn evaluate_active_pattern(
        &mut self,
        active: &MirActivePatternCall,
        value: &MirValue,
    ) -> Result<Option<MirValue>, MirDiagnostic> {
        let (index, kind, carrier) = self
            .program
            .active_pattern_indices
            .get(&active.name)
            .copied()
            .ok_or_else(|| {
                MirDiagnostic::new(
                    "execution.mir.function_unresolved",
                    format!("active pattern is unresolved: {}", active.name),
                )
            })?;
        if kind != active.kind {
            return Err(MirDiagnostic::new(
                "execution.mir.type_contract_missing",
                "active pattern kind does not match its definition",
            ));
        }
        let result = self.call_function(index, vec![value.clone()])?;
        match (kind, carrier, result) {
            (
                MirActivePatternKind::Partial,
                MirActiveReturnCarrier::OptionLike,
                MirValue::Constructor { name, args },
            ) if constructor_leaf(&name) == "None" && args.is_empty() => Ok(None),
            (
                MirActivePatternKind::Partial,
                MirActiveReturnCarrier::OptionLike,
                MirValue::Constructor { name, mut args },
            ) if constructor_leaf(&name) == "Some" && args.len() == 1 => Ok(args.pop()),
            (MirActivePatternKind::Total, MirActiveReturnCarrier::Value, value) => Ok(Some(value)),
            _ => Err(MirDiagnostic::new(
                "execution.mir.type_contract_missing",
                "active pattern returned an invalid carrier",
            )),
        }
    }

    fn call_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        callee: &MirWireExpr,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        if callee.runtime_call_id == Some(ASSERTION_MISMATCH) {
            return self.call_named_operation(function, expr, ASSERTION_MISMATCH_KEY, args);
        }
        if callee.runtime_call_id == Some(GENERATOR_FROM_THUNK) {
            if let [callback @ MirValue::Closure(_)] = args.as_slice() {
                return self.allocate(MirValue::Generator(GeneratorValue(Rc::new(
                    GeneratorState {
                        callback: callback.clone(),
                        done: Cell::new(false),
                        suspended_body: Some(RefCell::new(None)),
                    },
                ))));
            }
            return Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.type_contract_missing",
                "source generator requires a body closure",
            ));
        }
        if let MirWireExprKind::Identifier { ident } = &callee.kind {
            if let Some(name) = json_name(ident) {
                let canonical_name = if let Some(id) = callee.std_api_id {
                    let Some(canonical) = canonical_std_operation_name(&name, id) else {
                        return Err(at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.mir.operation_unresolved",
                            "StdApiId does not match the canonical operation name",
                        ));
                    };
                    canonical
                } else if callee.runtime_call_id.is_some() {
                    return Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.operation_unresolved",
                        "RuntimeCallId has no registered interpreter operation",
                    ));
                } else {
                    name
                };
                return self.call_named_operation(function, expr, &canonical_name, args);
            }
        }
        Err(at_expr(
            &self.program.functions[function].wire.name,
            expr,
            "execution.mir.operation_unresolved",
            format!(
                "operation ID is not registered: std={:?} runtime={:?}",
                callee.std_api_id, callee.runtime_call_id
            ),
        ))
    }

    fn annotate_last_operation(
        &mut self,
        task_id: Option<u64>,
        scope_id: Option<u64>,
        phase: &str,
        reason: Option<&str>,
    ) {
        let pending = self.pending_task_count();
        if let Some(event) = self.operation_events.last_mut() {
            event.task_id = task_id;
            event.scope_id = scope_id;
            event.phase = Some(phase.into());
            event.reason = reason.map(str::to_string);
            event.pending_count = Some(pending);
        }
    }

    fn call_diagnostic_builder_method(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        method: &str,
        builder: MirValue,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let Some((id, mut state)) = mir_diagnostic_builder_parts(builder) else {
            return Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "diagnostics.builder.handle_invalid",
                "DiagnosticBuilder value is invalid",
            ));
        };
        if self.finished_diagnostic_builders.contains(&id) {
            return Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "diagnostics.builder.already_finished",
                "DiagnosticBuilder was already finished",
            ));
        }
        match (method, args.as_slice()) {
            ("with_code", [MirValue::String(code)]) if !code.trim().is_empty() => {
                state.insert("code".into(), MirValue::String(code.clone()));
                self.allocate(mir_diagnostic_builder_from_state(id, state))
            }
            ("with_severity", [MirValue::Constructor { name, .. }]) => {
                state.insert(
                    "severity".into(),
                    MirValue::String(mir_constructor_leaf(name).to_ascii_lowercase()),
                );
                self.allocate(mir_diagnostic_builder_from_state(id, state))
            }
            ("with_domain", [MirValue::Constructor { name, .. }]) => {
                state.insert(
                    "domain".into(),
                    MirValue::String(mir_constructor_leaf(name).to_ascii_lowercase()),
                );
                self.allocate(mir_diagnostic_builder_from_state(id, state))
            }
            ("add_hint", [MirValue::String(hint)]) if !hint.trim().is_empty() => {
                let hints = state
                    .entry("hints".into())
                    .or_insert_with(|| MirValue::Array(Vec::new()));
                if let MirValue::Array(hints) = hints {
                    hints.push(MirValue::String(hint.clone()));
                }
                self.allocate(mir_diagnostic_builder_from_state(id, state))
            }
            ("attach_audit", [audit]) => {
                state.insert("audit".into(), audit.clone());
                self.allocate(mir_diagnostic_builder_from_state(id, state))
            }
            ("finish", []) => {
                self.finished_diagnostic_builders.insert(id);
                state.remove("builder_id");
                self.allocate(MirValue::Record(state))
            }
            _ => Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "diagnostics.builder.argument_invalid",
                format!("DiagnosticBuilder.{method} arguments are invalid"),
            )),
        }
    }

    fn empty_op_level() -> MirValue {
        MirValue::Constructor {
            name: "@OpLevel".into(),
            args: (0..6).map(|_| MirValue::Array(Vec::new())).collect(),
        }
    }

    fn parser_choice(values: &[MirValue]) -> Result<ParserValue, &'static str> {
        let parsers = values
            .iter()
            .map(|value| match value {
                MirValue::Parser(parser) => Ok(parser.clone()),
                _ => Err("operator level contains a non-parser value"),
            })
            .collect::<Result<Vec<_>, _>>()?;
        match parsers.as_slice() {
            [] => Err("operator level is empty"),
            [parser] => Ok(parser.clone()),
            _ => Ok(ParserValue::Choice(parsers)),
        }
    }

    fn compile_precedence_levels(
        &self,
        mut parser: ParserValue,
        levels: &[MirValue],
    ) -> Result<ParserValue, &'static str> {
        let commit_operator =
            |parser| ParserValue::SkipR(Box::new(parser), Box::new(ParserValue::CutHere));
        for level in levels {
            let MirValue::Constructor { name, args } = level else {
                return Err("precedence level payload is malformed");
            };
            let [MirValue::Array(prefix), MirValue::Array(postfix), MirValue::Array(infixl), MirValue::Array(infixr), MirValue::Array(infixn), MirValue::Array(ternary)] =
                args.as_slice()
            else {
                return Err("precedence level payload is malformed");
            };
            if name != "@OpLevel" {
                return Err("precedence level tag is malformed");
            }
            if !prefix.is_empty() || !postfix.is_empty() {
                let unary = |operators: &[MirValue]| {
                    (!operators.is_empty())
                        .then(|| {
                            Self::parser_choice(operators)
                                .map(|parser| Box::new(commit_operator(parser)))
                        })
                        .transpose()
                };
                parser = ParserValue::UnaryOperators {
                    term: Box::new(parser),
                    prefix: unary(prefix)?,
                    postfix: unary(postfix)?,
                };
            }
            if !ternary.is_empty() {
                let mut operators = Vec::with_capacity(ternary.len());
                for definition in ternary {
                    let MirValue::Record(fields) = definition else {
                        return Err("三項演算子の定義にはレコードが必要です");
                    };
                    let (Some(MirValue::Parser(head)), Some(MirValue::Parser(middle)), Some(build)) =
                        (fields.get("head"), fields.get("mid"), fields.get("build"))
                    else {
                        return Err("三項演算子の定義には head、mid、build が必要です");
                    };
                    operators.push(TernaryOperatorValue {
                        head: commit_operator(head.clone()),
                        middle: middle.clone(),
                        build: build.clone(),
                    });
                }
                parser = ParserValue::TernaryOperators {
                    term: Box::new(parser),
                    operators,
                };
            }
            let mut infix = Vec::new();
            for (tag, operators) in [(0, infixl), (1, infixr), (2, infixn)] {
                if !operators.is_empty() {
                    infix.push(ParserValue::Then(
                        Box::new(ParserValue::Value(Box::new(MirValue::Int(tag)))),
                        Box::new(commit_operator(Self::parser_choice(operators)?)),
                    ));
                }
            }
            if !infix.is_empty() {
                parser = ParserValue::Chain {
                    term: Box::new(parser),
                    operator: Box::new(ParserValue::Choice(infix)),
                    associativity: ChainAssociativity::OperatorTagged,
                };
            }
        }
        Ok(parser)
    }

    fn call_op_level_method(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        method: &str,
        builder: MirValue,
        arguments: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let MirValue::Constructor { name, mut args } = builder else {
            unreachable!("guarded OpLevel method payload")
        };
        if name != "@OpLevel" || args.len() != 6 {
            return Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "parse.precedence.level_invalid",
                "OpLevel payload is malformed",
            ));
        }
        let index = match method {
            "prefix" => 0,
            "postfix" => 1,
            "infixl" => 2,
            "infixr" => 3,
            "infixn" => 4,
            "ternary" => 5,
            _ => unreachable!("guarded OpLevel method"),
        };
        let [value] = arguments.as_slice() else {
            return Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "parse.precedence.level_argument_invalid",
                "OpLevel method requires one parser",
            ));
        };
        let MirValue::Array(items) = &mut args[index] else {
            unreachable!("validated OpLevel array payload")
        };
        items.push(value.clone());
        self.allocate(MirValue::Constructor { name, args })
    }

    fn call_precedence_builder_method(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        method: &str,
        builder: MirValue,
        arguments: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let MirValue::Constructor { name, args } = builder else {
            unreachable!("guarded PrecedenceBuilder method payload")
        };
        let [MirValue::Parser(operand), MirValue::Array(levels)] = args.as_slice() else {
            return Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "parse.precedence.builder_invalid",
                "PrecedenceBuilder payload is malformed",
            ));
        };
        if name != "@PrecedenceBuilder" {
            unreachable!("guarded PrecedenceBuilder tag")
        }
        match (method, arguments.as_slice()) {
            ("level", [MirValue::Closure(configure)]) => {
                let level = self.call_closure(configure.clone(), vec![Self::empty_op_level()])?;
                let mut levels = levels.clone();
                levels.push(level);
                self.allocate(MirValue::Constructor {
                    name,
                    args: vec![MirValue::Parser(operand.clone()), MirValue::Array(levels)],
                })
            }
            ("level", [MirValue::Parser(operator)]) => {
                let mut level = Self::empty_op_level();
                let MirValue::Constructor { args, .. } = &mut level else {
                    unreachable!("empty OpLevel is a constructor")
                };
                let MirValue::Array(infixl) = &mut args[2] else {
                    unreachable!("empty OpLevel infixl is an array")
                };
                infixl.push(MirValue::Parser(operator.clone()));
                let mut levels = levels.clone();
                levels.push(level);
                self.allocate(MirValue::Constructor {
                    name,
                    args: vec![MirValue::Parser(operand.clone()), MirValue::Array(levels)],
                })
            }
            ("build", []) => self
                .compile_precedence_levels(operand.clone(), levels)
                .map(MirValue::Parser)
                .map_err(|message| {
                    at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "parse.precedence.level_invalid",
                        message,
                    )
                }),
            _ => Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "parse.precedence.builder_argument_invalid",
                "PrecedenceBuilder method arguments are invalid",
            )),
        }
    }

    fn unit_operator_parser(tokens: &[MirValue]) -> Result<ParserValue, &'static str> {
        let parsers = tokens
            .iter()
            .map(|token| match token {
                MirValue::String(token) if !token.is_empty() => Ok(ParserValue::SkipL(
                    Box::new(ParserValue::Literal(token.clone())),
                    Box::new(ParserValue::Value(Box::new(MirValue::String(
                        "@builtin:unit_binary".into(),
                    )))),
                )),
                _ => Err("operator token list must contain non-empty strings"),
            })
            .collect::<Result<Vec<_>, _>>()?;
        match parsers.as_slice() {
            [] => Err("operator token list is empty"),
            [parser] => Ok(parser.clone()),
            _ => Ok(ParserValue::Choice(parsers)),
        }
    }

    fn unit_token_parser(tokens: &[MirValue]) -> Result<ParserValue, &'static str> {
        let parsers = tokens
            .iter()
            .map(|token| match token {
                MirValue::String(token) if !token.is_empty() => Ok(ParserValue::SkipL(
                    Box::new(ParserValue::Literal(token.clone())),
                    Box::new(ParserValue::Value(Box::new(MirValue::Unit))),
                )),
                _ => Err("operator token list must contain non-empty strings"),
            })
            .collect::<Result<Vec<_>, _>>()?;
        match parsers.as_slice() {
            [] => Err("operator token list is empty"),
            [parser] => Ok(parser.clone()),
            _ => Ok(ParserValue::Choice(parsers)),
        }
    }

    fn compile_opbuilder(
        &self,
        mut parser: ParserValue,
        levels: &[MirValue],
    ) -> Result<ParserValue, &'static str> {
        let mut levels = levels.to_vec();
        levels.sort_by(|left, right| {
            let priority = |value: &MirValue| match value {
                MirValue::Tuple(values) => values.first().and_then(|value| match value {
                    MirValue::Int(value) => Some(*value),
                    _ => None,
                }),
                _ => None,
            };
            priority(right).cmp(&priority(left))
        });
        for level in levels {
            let MirValue::Tuple(values) = level else {
                return Err("OpBuilder level payload is malformed");
            };
            let [MirValue::Int(_priority), MirValue::String(fixity), MirValue::Array(tokens)] =
                values.as_slice()
            else {
                return Err("OpBuilder level payload is malformed");
            };
            match fixity.as_str() {
                "infix_left" => {
                    parser = ParserValue::Chain {
                        term: Box::new(parser),
                        operator: Box::new(Self::unit_operator_parser(tokens)?),
                        associativity: ChainAssociativity::Left,
                    };
                }
                "infix_right" => {
                    parser = ParserValue::Chain {
                        term: Box::new(parser),
                        operator: Box::new(Self::unit_operator_parser(tokens)?),
                        associativity: ChainAssociativity::Right,
                    };
                }
                "infix_nonassoc" => {
                    parser = ParserValue::Chain {
                        term: Box::new(parser),
                        operator: Box::new(Self::unit_operator_parser(tokens)?),
                        associativity: ChainAssociativity::NonAssociative,
                    };
                }
                "prefix" => {
                    parser = ParserValue::SkipL(
                        Box::new(ParserValue::Many(Box::new(Self::unit_token_parser(
                            tokens,
                        )?))),
                        Box::new(parser),
                    );
                }
                "postfix" => {
                    parser = ParserValue::SkipR(
                        Box::new(parser),
                        Box::new(ParserValue::Many(Box::new(Self::unit_token_parser(
                            tokens,
                        )?))),
                    );
                }
                "ternary" => {
                    let [head, middle] = tokens.as_slice() else {
                        return Err("ternary operator requires exactly two tokens");
                    };
                    let head = Self::unit_token_parser(std::slice::from_ref(head))?;
                    let middle = Self::unit_token_parser(std::slice::from_ref(middle))?;
                    let sequence = ParserValue::Then(
                        Box::new(parser.clone()),
                        Box::new(ParserValue::Then(
                            Box::new(head),
                            Box::new(ParserValue::Then(
                                Box::new(parser.clone()),
                                Box::new(ParserValue::Then(
                                    Box::new(middle),
                                    Box::new(parser.clone()),
                                )),
                            )),
                        )),
                    );
                    parser = ParserValue::SkipL(
                        Box::new(sequence),
                        Box::new(ParserValue::Value(Box::new(MirValue::Unit))),
                    );
                }
                _ => return Err("unknown OpBuilder fixity"),
            }
        }
        Ok(parser)
    }

    fn call_op_builder_method(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        method: &str,
        builder: MirValue,
        arguments: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let MirValue::Constructor { name, args } = builder else {
            unreachable!("guarded OpBuilder method payload")
        };
        let [MirValue::Array(levels)] = args.as_slice() else {
            return Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "parse.opbuilder.handle_invalid",
                "OpBuilder payload is malformed",
            ));
        };
        if name != "@OpBuilder" {
            unreachable!("guarded OpBuilder tag")
        }
        match (method, arguments.as_slice()) {
            ("level", [MirValue::Int(priority), fixity, MirValue::Array(tokens)]) => {
                let fixity = match fixity {
                    MirValue::String(value) => value.clone(),
                    MirValue::Constructor { name, .. } => mir_constructor_leaf(name).into(),
                    _ => {
                        return Err(at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "parse.opbuilder.fixity_invalid",
                            "OpBuilder fixity must be a symbol or string",
                        ))
                    }
                };
                if tokens.is_empty()
                    || tokens
                        .iter()
                        .any(|token| !matches!(token, MirValue::String(value) if !value.is_empty()))
                {
                    return Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "parse.opbuilder.tokens_invalid",
                        "OpBuilder token list must contain non-empty strings",
                    ));
                }
                if levels.iter().any(|level| match level {
                    MirValue::Tuple(values) => matches!(values.as_slice(), [MirValue::Int(existing), MirValue::String(existing_fixity), _] if existing == priority && existing_fixity != &fixity),
                    _ => false,
                }) {
                    return Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "parse.opbuilder.level_conflict",
                        format!("priority {priority} has conflicting fixities"),
                    ));
                }
                let mut levels = levels.clone();
                levels.push(MirValue::Tuple(vec![
                    MirValue::Int(*priority),
                    MirValue::String(fixity),
                    MirValue::Array(tokens.clone()),
                ]));
                self.allocate(MirValue::Constructor {
                    name,
                    args: vec![MirValue::Array(levels)],
                })
            }
            ("build", [MirValue::Parser(atom)]) => self
                .compile_opbuilder(atom.clone(), levels)
                .map(MirValue::Parser)
                .map_err(|message| {
                    at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "parse.opbuilder.build_invalid",
                        message,
                    )
                }),
            _ => Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "parse.opbuilder.argument_invalid",
                "OpBuilder method arguments are invalid",
            )),
        }
    }

    fn mir_fuzz_bytes(
        &mut self,
        callback: ClosureValue,
        seed: Arc<[u8]>,
        max_cases: usize,
        max_bytes: usize,
    ) -> Result<Result<(), String>, MirDiagnostic> {
        use reml_contracts::testing::{GeneratedCaseKind, TestStatus};
        const OPERATION: &str = "std.tools.test.fuzz_bytes";
        let kind = GeneratedCaseKind::Fuzz;
        let group = self.next_generated_test_group(kind);
        let started = Instant::now();
        let mut state = 0_u64;
        for (index, byte) in seed.iter().enumerate() {
            state ^= u64::from(*byte) << ((index % 8) * 8);
        }
        if state == 0 {
            state = 0x6f_72_65_6d_6c;
        }
        let seed_hex = mir_hex(&seed);
        let seed_digest = (self.report_child_cases && seed.len() > 64)
            .then(|| reml_contracts::testing::stable_sha256(&seed));
        for case_index in 0..max_cases {
            if started.elapsed() > Duration::from_secs(30) {
                for rest in case_index..max_cases {
                    let id = kind.case_id(group, rest);
                    if self
                        .options
                        .test_case_id
                        .as_deref()
                        .is_some_and(|selected| selected != id)
                    {
                        self.record_generated_test_case(
                            &id,
                            TestStatus::Excluded,
                            OPERATION,
                            Some("selection"),
                            None,
                        );
                    } else {
                        self.record_generated_test_case(
                            &id,
                            TestStatus::NotRun,
                            OPERATION,
                            Some("time_limit"),
                            None,
                        );
                    }
                }
                return Ok(Err(format!(
                    "fuzz.budget.time_exceeded: seed={seed_hex} case={case_index}"
                )));
            }
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            let length = (state % max_bytes as u64) as usize;
            let mut bytes = vec![0_u8; length];
            for chunk in bytes.chunks_mut(8) {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
                let generated = state.to_le_bytes();
                chunk.copy_from_slice(&generated[..chunk.len()]);
            }
            let case_id = kind.case_id(group, case_index);
            if !self.admit_generated_test_case(&case_id, OPERATION, false) {
                continue;
            }
            let callback_value = match self.call_closure(
                callback.clone(),
                vec![MirValue::ByteBuffer(bytes.as_slice().into())],
            ) {
                Ok(value) => value,
                Err(error) => {
                    self.interrupt_generated_test_case(
                        kind, group, case_index, max_cases, OPERATION, &error,
                    );
                    return Err(error);
                }
            };
            match callback_value {
                MirValue::Constructor { ref name, .. } if name.ends_with("Ok") => {
                    self.record_generated_test_case(
                        &case_id,
                        TestStatus::Passed,
                        OPERATION,
                        None,
                        None,
                    );
                    if self.report_child_cases {
                        let details = &mut self
                            .advanced_test_events
                            .last_mut()
                            .expect("実行した子ケースの結果")["details"];
                        details["case_index"] = serde_json::json!(case_index);
                        details["max_cases"] = serde_json::json!(max_cases);
                        details["max_bytes"] = serde_json::json!(max_bytes);
                        if let Some(digest) = &seed_digest {
                            details["seed_sha256"] = serde_json::json!(digest);
                        } else {
                            details["seed_hex"] = serde_json::json!(seed_hex);
                        }
                    }
                }
                MirValue::Constructor { ref name, ref args } if name.ends_with("Err") => {
                    let diagnostic = args.first().and_then(|value| match value {
                        MirValue::Record(fields) => Some(fields),
                        _ => None,
                    });
                    let diagnostic_code = diagnostic
                        .and_then(|fields| fields.get("code"))
                        .and_then(|code| {
                            code.as_str()
                                .map(str::to_owned)
                                .or_else(|| mir_option_string(code).flatten())
                        });
                    let diagnostic_message = diagnostic
                        .and_then(|fields| fields.get("message"))
                        .and_then(MirValue::as_str);
                    let original = bytes.clone();
                    let mut shrunk = bytes;
                    let mut attempts = 0_usize;
                    let mut index = 0_usize;
                    while index < shrunk.len()
                        && attempts < 4096
                        && started.elapsed() <= Duration::from_secs(30)
                    {
                        attempts += 1;
                        let mut candidate = shrunk.clone();
                        candidate.remove(index);
                        let result = match self.call_closure(
                            callback.clone(),
                            vec![MirValue::ByteBuffer(candidate.as_slice().into())],
                        ) {
                            Ok(value) => value,
                            Err(error) => {
                                self.interrupt_generated_test_case(
                                    kind, group, case_index, max_cases, OPERATION, &error,
                                );
                                return Err(error);
                            }
                        };
                        if matches!(result, MirValue::Constructor { ref name, .. } if name.ends_with("Err"))
                        {
                            shrunk = candidate;
                        } else {
                            index += 1;
                        }
                    }
                    let reproduction_command = std::env::var("REML_TEST_REPRO_COMMAND")
                        .ok()
                        .and_then(|value| serde_json::from_str::<JsonValue>(&value).ok())
                        .unwrap_or(JsonValue::Null);
                    self.record_test_event_with_details(
                        &case_id,
                        false,
                        Some(mir_hex(&original)),
                        Some("callback Ok".into()),
                        serde_json::json!({
                            "operation": OPERATION,
                            "code": "fuzz.case.failed",
                            "callback_diagnostic_code": diagnostic_code,
                            "callback_diagnostic_message": diagnostic_message,
                            "seed_hex": seed_hex,
                            "case_index": case_index,
                            "original_hex": mir_hex(&original),
                            "shrunk_hex": mir_hex(&shrunk),
                            "max_cases": max_cases,
                            "max_bytes": max_bytes,
                            "shrink_attempts": attempts,
                            "reproduction_command": reproduction_command
                        }),
                    );
                    self.mark_generated_test_case(Some(
                        diagnostic_code.as_deref().unwrap_or("fuzz.case.failed"),
                    ));
                    for rest in case_index + 1..max_cases {
                        self.admit_generated_test_case(&kind.case_id(group, rest), OPERATION, true);
                    }
                    return Ok(Err(format!(
                        "fuzz.case.failed: seed={seed_hex} case={case_index} original={} shrunk={}",
                        mir_hex(&original),
                        mir_hex(&shrunk)
                    )));
                }
                _ => {
                    let error = MirDiagnostic::new(
                        "execution.mir.type_contract_missing",
                        "fuzz callback must return Result",
                    );
                    self.interrupt_generated_test_case(
                        kind, group, case_index, max_cases, OPERATION, &error,
                    );
                    return Err(error);
                }
            }
        }
        if !self.report_child_cases {
            self.record_test_event_with_details(
                &format!("fuzz:{seed_hex}"),
                true,
                Some(max_cases.to_string()),
                Some(max_cases.to_string()),
                serde_json::json!({
                    "operation": OPERATION,
                    "seed_hex": seed_hex,
                    "generated_count": max_cases,
                    "max_cases": max_cases,
                    "max_bytes": max_bytes
                }),
            );
        }
        Ok(Ok(()))
    }

    fn host_time(&mut self, monotonic: bool) -> Result<i128, String> {
        match &mut self.options.host {
            HostMode::Deterministic {
                unix_time_ns,
                monotonic_ns,
                ..
            } => Ok(if monotonic {
                *monotonic_ns
            } else {
                *unix_time_ns
            }),
            HostMode::Normal { .. } if self.options.profile != ExecutionProfileId::Const => {
                self.record_external_effect("std.time", Some("システム時計"));
                Ok(if monotonic {
                    self.started.elapsed().as_nanos() as i128
                } else {
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_err(|error| error.to_string())?
                        .as_nanos() as i128
                })
            }
            HostMode::Normal { .. } | HostMode::Deny => Err("host time access is denied".into()),
        }
    }

    pub(super) fn clock_result(ns: i128, monotonic: bool) -> MirValue {
        let seconds = ns.div_euclid(1_000_000_000);
        let nanos = ns.rem_euclid(1_000_000_000);
        MirValue::Constructor {
            name: "Ok".into(),
            args: vec![MirValue::Constructor {
                name: if monotonic {
                    "@Instant"
                } else {
                    "@Timestamp.Wall"
                }
                .into(),
                args: vec![MirValue::Int(seconds), MirValue::Int(nanos)],
            }],
        }
    }

    fn host_read_file_bytes(
        &mut self,
        name: &str,
        operation: &'static str,
        path: &str,
        max_input_bytes: u64,
    ) -> Result<Vec<u8>, MirValue> {
        use crate::TestIoOperation::{Close, Open, Read};
        use scoped_io::test_io_attempt;
        use std::io::Read as _;

        let failure = |operation, error: HostIoFailure| {
            mir_io_error_kind(error.kind, operation, path, &error.message)
        };
        let host = &self.options.host;
        match &self.options.host {
            HostMode::Deterministic { files, .. } => {
                let audit = &mut self.resource_audit;
                test_io_attempt(host, audit, Open, path, Some("read"))
                    .map_err(|error| failure("OpenRead", error))?;
                let bytes = files.get(path).ok_or_else(|| {
                    mir_io_error_kind("NotFound", "OpenRead", path, "virtual file not found")
                })?;
                let result = test_io_attempt(host, audit, Read, path, None)
                    .map_err(|error| failure("Read", error))
                    .and_then(|()| check_read_text_input_size(bytes.len() as u64, max_input_bytes)
                        .map_err(|error| failure(operation, error)));
                let close = test_io_attempt(host, audit, Close, path, None)
                    .map_err(|error| failure("Close", error));
                result.and(close)?;
                Ok(bytes.clone())
            }
            HostMode::Normal { .. } if self.options.profile != ExecutionProfileId::Const => {
                self.record_external_effect(name, Some(path));
                let metadata = std::fs::metadata(path)
                    .map_err(|error| failure("OpenRead", HostIoFailure::from_io(error)))?;
                if !metadata.is_file() {
                    return Err(mir_io_error_kind(
                        "InvalidInput", operation, path, "通常ファイルを指定してください"));
                }
                check_read_text_input_size(metadata.len(), max_input_bytes)
                    .map_err(|error| failure(operation, error))?;
                let file = std::fs::File::open(path)
                    .map_err(|error| failure("OpenRead", HostIoFailure::from_io(error)))?;
                let mut bytes = Vec::new();
                file.take(max_input_bytes.saturating_add(1))
                    .read_to_end(&mut bytes)
                    .map_err(|error| failure("Read", HostIoFailure::from_io(error)))?;
                check_read_text_input_size(bytes.len() as u64, max_input_bytes)
                    .map_err(|error| failure(operation, error))?;
                Ok(bytes)
            }
            HostMode::Normal { .. } | HostMode::Deny => Err(mir_io_error_kind(
                "SecurityViolation",
                "OpenRead",
                path,
                "filesystem access is denied",
            )),
        }
    }

    fn host_write_file_bytes(
        &mut self,
        name: &str,
        path: &str,
        bytes: &[u8],
        options: MirFileOptions,
    ) -> Result<(), MirValue> {
        use crate::TestIoOperation::{Close, Flush, Open, Write};
        use scoped_io::test_io_attempt;

        let failure = |operation, error: HostIoFailure| {
            mir_io_error_kind(error.kind, operation, path, &error.message)
        };
        let host = &mut self.options.host;
        match host {
            HostMode::Deterministic { .. } => {
                let audit = &mut self.resource_audit;
                let mode = if options.append {
                    "append"
                } else if options.truncate {
                    "truncate"
                } else {
                    "overwrite"
                };
                test_io_attempt(host, audit, Open, path, Some(mode))
                    .map_err(|error| failure("OpenWrite", error))?;
                let HostMode::Deterministic { files, .. } = host else {
                    unreachable!("deterministic I/O host")
                };
                let file = files.entry(path.into()).or_default();
                if options.truncate {
                    file.clear();
                }
                let result = test_io_attempt(host, audit, Write, path, None)
                    .map_err(|error| failure("Write", error)).and_then(|()| {
                    let HostMode::Deterministic { files, .. } = host else {
                        unreachable!("deterministic I/O host")
                    };
                    let file = files.get_mut(path).expect("virtual file was opened");
                    if options.append {
                        file.extend_from_slice(bytes);
                    } else {
                        if file.len() < bytes.len() {
                            file.resize(bytes.len(), 0);
                        }
                        file[..bytes.len()].copy_from_slice(bytes);
                    }
                    test_io_attempt(host, audit, Flush, path, None)
                        .map_err(|error| failure("Flush", error))
                });
                let close = test_io_attempt(host, audit, Close, path, None)
                    .map_err(|error| failure("Close", error));
                result.and(close)
            }
            HostMode::Normal { .. } if self.options.profile != ExecutionProfileId::Const => {
                use std::io::Write;

                self.record_external_effect(name, Some(path));
                let mut open = std::fs::OpenOptions::new();
                open.write(true).create(true);
                if options.append {
                    open.append(true);
                } else {
                    open.truncate(options.truncate);
                }
                let mut file = open.open(path)
                    .map_err(|error| failure("OpenWrite", HostIoFailure::from_io(error)))?;
                file.write_all(bytes)
                    .map_err(|error| failure("Write", HostIoFailure::from_io(error)))?;
                file.flush().map_err(|error| failure("Flush", HostIoFailure::from_io(error)))
            }
            HostMode::Normal { .. } | HostMode::Deny => Err(mir_io_error_kind(
                "SecurityViolation",
                "OpenWrite",
                path,
                "filesystem access is denied",
            )),
        }
    }

    fn host_environment(&self, key: &str) -> Result<Option<String>, (&'static str, &'static str)> {
        let denied = ("PermissionDenied", "environment access is denied");
        if !self.options.capabilities.contains("environment") {
            return Err(denied);
        }
        if key.is_empty() || key.contains('=') || key.contains('\0') {
            return Err(("IoFailure", "invalid environment key"));
        }
        match &self.options.host {
            HostMode::Deterministic { environment, .. } => Ok(environment.get(key).cloned()),
            HostMode::Normal { environment }
                if self.options.profile != ExecutionProfileId::Const =>
            {
                if let Some(value) = environment.get(key) {
                    return Ok(Some(value.clone()));
                }
                self.record_external_effect("std.system.env.get", Some(key));
                match std::env::var(key) {
                    Ok(value) => Ok(Some(value)),
                    Err(std::env::VarError::NotPresent) => Ok(None),
                    Err(std::env::VarError::NotUnicode(_)) => {
                        Err(("InvalidEncoding", "environment variable is not valid UTF-8"))
                    }
                }
            }
            HostMode::Normal { .. } | HostMode::Deny => Err(denied),
        }
    }

    fn host_random(&mut self) -> Result<u128, String> {
        match &mut self.options.host {
            HostMode::Deterministic { random_state, .. } => {
                let mut value = *random_state;
                value ^= value << 13;
                value ^= value >> 7;
                value ^= value << 17;
                *random_state = value;
                Ok(value as u128)
            }
            HostMode::Normal { .. } if self.options.profile != ExecutionProfileId::Const => {
                self.record_external_effect("std.random.next_u64", Some("システム時計"));
                Ok(std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(|error| error.to_string())?
                    .as_nanos())
            }
            HostMode::Normal { .. } | HostMode::Deny => Err("random access is denied".into()),
        }
    }

    pub(super) fn value(
        &mut self,
        function: usize,
        expr: usize,
    ) -> Result<MirValue, MirDiagnostic> {
        Self::value_from_flow(self.eval_expr(function, expr))
    }

    fn value_from_flow(result: Evaluation) -> Result<MirValue, MirDiagnostic> {
        match result? {
            Flow::Continue(value) => Ok(value),
            Flow::Loop(action) => Err(MirDiagnostic {
                control: Some(Box::new(ControlTransfer::Loop(action))),
                ..MirDiagnostic::new("execution.mir.control_transfer", "loop control")
            }),
            Flow::BreakValue(value) => Err(MirDiagnostic {
                control: Some(Box::new(ControlTransfer::BreakValue(value))),
                ..MirDiagnostic::new("execution.mir.control_transfer", "break value")
            }),
            Flow::Return(value) => Err(MirDiagnostic {
                control: Some(Box::new(ControlTransfer::Return(value))),
                ..MirDiagnostic::new("execution.mir.control_transfer", "return")
            }),
            Flow::Propagate(value) => Err(MirDiagnostic {
                control: Some(Box::new(ControlTransfer::Propagate(value))),
                ..MirDiagnostic::new("execution.mir.control_transfer", "propagate")
            }),
            Flow::EffectAbort { handler_id, value } => Err(MirDiagnostic {
                control: Some(Box::new(ControlTransfer::EffectAbort { handler_id, value })),
                ..MirDiagnostic::new("execution.mir.control_transfer", "effect abort")
            }),
            Flow::Suspended(suspension) => Err(MirDiagnostic {
                control: Some(Box::new(ControlTransfer::Suspended(suspension))),
                ..MirDiagnostic::new("execution.mir.control_transfer", "継続の中断")
            }),
            Flow::Panic(error) => Err(error),
        }
    }

    fn shared_string_value(
        &mut self,
        function: usize,
        expr: usize,
    ) -> Result<MirValue, MirDiagnostic> {
        let name = match &self.expr(function, expr)?.kind {
            MirWireExprKind::Identifier { ident } => json_name(ident),
            _ => None,
        };
        if let Some(slot) = name.as_deref().and_then(|name| self.lookup_slot(name)) {
            let mut value = slot.borrow_mut();
            match &mut *value {
                MirValue::String(text) => {
                    let shared = Arc::new(std::mem::take(text));
                    *value = MirValue::SharedString(Arc::clone(&shared));
                    return Ok(MirValue::SharedString(shared));
                }
                MirValue::SharedString(text) => {
                    return Ok(MirValue::SharedString(Arc::clone(text)));
                }
                _ => {}
            }
        }
        self.value(function, expr)
    }
    pub(super) fn expr(&self, function: usize, id: usize) -> Result<&MirWireExpr, MirDiagnostic> {
        let function = &self.program.functions[function];
        function
            .expr_indices
            .get(&id)
            .map(|index| &function.wire.exprs[*index])
            .ok_or_else(|| {
                MirDiagnostic::new(
                    "execution.mir.expr_unresolved",
                    format!("expression {id} is unresolved"),
                )
            })
    }
    fn lookup_slot(&self, name: &str) -> Option<Slot> {
        // 呼出しフレームには仮引数と捕捉済みの束縛が入る。
        self.frames
            .last()
            .and_then(|frame| frame.locals.get(name).cloned())
            .or_else(|| self.globals.get(name).cloned())
    }

    fn read_owned_slot(
        &self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        slot: &Slot,
        borrowed: bool,
    ) -> Result<MirValue, MirDiagnostic> {
        use reml_analysis_model::fixed_integer_semantics::array_borrow_write;

        let mut value = slot.borrow_mut();
        if expr.ty.starts_with("&write ") && matches!(&*value, MirValue::Constructor { .. }) {
            return Ok(MirValue::SumPlace(MirSumPlace::new(slot.clone())));
        }
        if let Some(write) = array_borrow_write(&expr.ty) {
            if let MirValue::Array(elements) = &mut *value {
                *value = MirValue::ArrayPlace(MirStorage::new(std::mem::take(elements)));
            }
            if let MirValue::ArrayPlace(place) = &*value {
                return place
                    .borrow_for_call(write)
                    .map(MirValue::ArrayPlace)
                    .map_err(|error| self.storage_borrow_diagnostic(function, expr.id, error));
            }
        }
        match &*value {
            MirValue::ArrayPlace(place) => place
                .read(|elements| MirValue::Array(elements.clone()))
                .map_err(|error| self.storage_borrow_diagnostic(function, expr.id, error)),
            MirValue::MovedSyncOwner => Err(self.expr_error(
                function,
                expr.id,
                "ownership.unique.use_after_move",
                format!("`{name}` は既に移動されています"),
            )),
            value_ref if !borrowed && value_ref.must_move() => {
                Ok(std::mem::replace(&mut *value, MirValue::MovedSyncOwner))
            }
            value => Ok(value.clone()),
        }
    }

    fn bind(&mut self, name: String, value: MirValue) {
        if let Some(frame) = self.frames.last_mut() {
            frame.locals.insert(name, Rc::new(RefCell::new(value)));
        }
    }

    fn assign(
        &mut self,
        function: usize,
        target: usize,
        value: MirValue,
    ) -> Result<(), MirDiagnostic> {
        let slot = self.assignment_slot(function, target)?;
        let mut slot_value = slot.borrow_mut();
        if let MirValue::SumPlace(place) = &*slot_value {
            place.replace(value)?;
        } else if let MirValue::ArrayPlace(place) = &*slot_value {
            let MirValue::Array(elements) = value else {
                return Err(self.expr_error(
                    function, target, "execution.mir.type_contract_missing", "配列全体への代入には配列が必要です",
                ));
            };
            place.write(|current| *current = elements)
                .map_err(|error| self.storage_borrow_diagnostic(function, target, error))?;
        } else {
            *slot_value = value;
        }
        Ok(())
    }

    fn assignment_slot(&self, function: usize, target: usize) -> Result<Slot, MirDiagnostic> {
        let expr = self.expr(function, target)?;
        if let MirWireExprKind::Identifier { ident } = &expr.kind {
            let name = json_name(ident).ok_or_else(|| {
                MirDiagnostic::new(
                    "execution.mir.control_invalid",
                    "assignment target name missing",
                )
            })?;
            self.lookup_slot(&name).ok_or_else(|| {
                MirDiagnostic::new(
                    "execution.mir.expr_unresolved",
                    format!("assignment target unresolved: {name}"),
                )
            })
        } else {
            Err(MirDiagnostic::new(
                "execution.mir.control_invalid",
                "assignment target is not a local identifier",
            ))
        }
    }

    fn assign_array_element(
        &mut self,
        function: usize,
        target: usize,
        array: usize,
        index: usize,
        value: usize,
    ) -> Evaluation {
        let mut base = array;
        let mut operands = vec![index];
        while let MirWireExprKind::Index { target, index } = self.expr(function, base)?.kind {
            operands.push(index);
            base = target;
        }
        operands.reverse();
        operands.push(value);
        let slot = self.assignment_slot(function, base)?;
        self.eval_operands(function, &operands, Vec::new(), move |machine, mut values| {
            let value = values.pop().expect("配列の代入値");
            let indices = values.into_iter().map(as_index).collect::<Result<Vec<_>, _>>()
                .map_err(|message| {
                    machine.expr_error(function, target, "execution.mir.type_contract_missing", message)
                })?;
            fn element<'a>(items: &'a mut [MirValue], indices: &[Option<usize>]) -> Option<&'a mut MirValue> {
                let (index, rest) = indices.split_first()?;
                let item = items.get_mut((*index)?)?;
                match (rest.is_empty(), item) {
                    (true, item) => Some(item),
                    (false, MirValue::Array(row)) => element(row, rest),
                    (false, _) => None,
                }
            }
            let replace = |items: &mut Vec<MirValue>| {
                let Some(item) = element(items, &indices) else { return false; };
                *item = value;
                true
            };
            let updated = match &mut *slot.borrow_mut() {
                MirValue::Array(elements) => replace(elements),
                MirValue::ArrayPlace(place) => place.write(replace)
                    .map_err(|error| machine.storage_borrow_diagnostic(function, target, error))?,
                _ => return Err(machine.expr_error(
                    function, target, "execution.mir.type_contract_missing", "代入先が配列ではありません",
                )),
            };
            if updated {
                Ok(Flow::Continue(MirValue::Unit))
            } else {
                machine.panicked(function, target, "array index is out of range".into())
            }
        })
    }

    pub(super) fn allocate(&mut self, value: MirValue) -> Result<MirValue, MirDiagnostic> {
        resource::allocate(
            &mut self.usage,
            self.options.budget.max_allocation_bytes,
            value,
        )
    }

    fn value_operation_context<'operation>(
        &'operation mut self,
        function: usize,
        expr: &'operation MirWireExpr,
    ) -> named_operations::ValueOperationContext<'operation> {
        named_operations::ValueOperationContext {
            function_name: &self.program.functions[function].wire.name,
            expr,
            usage: &mut self.usage,
            max_allocation_bytes: self.options.budget.max_allocation_bytes,
        }
    }

    fn safe_point(&mut self) -> Result<(), MirDiagnostic> {
        self.close_dropped_io_handles();
        if self.cleanup_mode {
            self.usage.cleanup_steps = self.usage.cleanup_steps.saturating_add(1);
            let cleanup_timed_out = self
                .cleanup_started
                .is_some_and(|started| started.elapsed() > self.options.budget.cleanup_wall_time);
            if self.usage.cleanup_steps > self.options.budget.max_cleanup_steps || cleanup_timed_out
            {
                self.cleanup_exhausted = true;
                return Err(MirDiagnostic::new(
                    "test.execution.cleanup_timeout",
                    "cleanup resource budget exhausted",
                ));
            }
            return Ok(());
        }
        self.usage.steps = self
            .usage
            .steps
            .checked_add(1)
            .ok_or_else(|| self.budget_error("step_overflow"))?;
        if self.usage.steps > self.options.budget.max_steps {
            return Err(self.budget_error("steps"));
        }
        if self.options.cancellation.load(Ordering::Relaxed) {
            return Err(MirDiagnostic::new(
                "execution.mir.budget_exhausted",
                "execution cancelled",
            ));
        }
        if self.started.elapsed() > self.options.budget.wall_time {
            return Err(self.budget_error("wall_time"));
        }
        Ok(())
    }

    fn budget_error(&self, dimension: &str) -> MirDiagnostic {
        let diagnostic = resource::budget_error(dimension);
        match dimension {
            "steps" => diagnostic
                .with_detail("limit", self.options.budget.max_steps)
                .with_detail("observed", self.usage.steps),
            "call_depth" => diagnostic
                .with_detail("limit", self.options.budget.max_call_depth)
                .with_detail("observed", self.frames.len().saturating_add(1)),
            "wall_time" => {
                let nanos = |duration: std::time::Duration| {
                    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
                };
                diagnostic
                    .with_detail("limit", nanos(self.options.budget.wall_time))
                    .with_detail("observed", nanos(self.started.elapsed()))
                    .with_detail("unit", "nanoseconds")
            }
            _ => diagnostic,
        }
    }

    fn update_profile_stack(&self) {
        if let Some(profiler) = &self.profiler {
            profiler.update_stack(self.program, &self.frames);
        }
    }

    fn record_external_effect(&self, operation: &str, target: Option<&str>) {
        if let Some(controller) = &self.options.debug.controller {
            controller.record_effect(operation, target);
        }
    }

    fn emit(&mut self, kind: TraceEventKind, expr: Option<&MirWireExpr>, detail: Option<String>) {
        if !self.options.debug.trace && kind != TraceEventKind::Breakpoint {
            return;
        }
        let limit = self.options.debug.max_trace_events;
        if self.trace.len() >= limit {
            return;
        }
        let function = self
            .frames
            .last()
            .map(|frame| self.program.functions[frame.function].wire.name.clone())
            .unwrap_or_default();
        self.trace.push(TraceEvent {
            sequence: self.trace.len() as u64,
            kind,
            function,
            expr_id: expr.map(|item| item.id),
            span: expr.and_then(|item| item.span),
            detail,
        });
    }

    fn maybe_breakpoint(&mut self, expr: &MirWireExpr) -> Result<(), MirDiagnostic> {
        let depth = self.frames.len();
        let step_break = match self.options.debug.step_mode {
            DebugStepMode::Continue => false,
            DebugStepMode::Into => true,
            DebugStepMode::Over => depth <= self.options.debug.step_reference_depth.max(1),
            DebugStepMode::Out => {
                self.options.debug.step_reference_depth > 0
                    && depth < self.options.debug.step_reference_depth
            }
        };
        let condition_break = self
            .options
            .debug
            .conditional_breakpoints
            .iter()
            .any(|condition| {
                condition.expr_id == expr.id
                    && self.frames.last().is_some_and(|frame| {
                        frame
                            .locals
                            .get(&condition.local)
                            .is_some_and(|slot| slot.borrow().display() == condition.equals)
                    })
            });
        let pause_break = self
            .options
            .debug
            .controller
            .as_ref()
            .is_some_and(DebugController::take_pause_request);
        let frame = match self.frames.last() {
            Some(value) => value,
            None => return Ok(()),
        };
        let function = self.program.functions[frame.function].wire.name.clone();
        let source = self.source_location(&function, expr.id);
        let source_break = source.as_ref().is_some_and(|location| {
            self.options
                .debug
                .source_breakpoints
                .iter()
                .any(|breakpoint| {
                    breakpoint.line == location.line
                        && (breakpoint.path == location.path
                            || location.path.ends_with(&breakpoint.path)
                            || breakpoint.path.ends_with(&location.path))
                        && breakpoint.condition.as_ref().is_none_or(|condition| {
                            frame
                                .locals
                                .get(&condition.local)
                                .is_some_and(|slot| slot.borrow().display() == condition.equals)
                        })
                })
        });
        let stopped = step_break || condition_break || source_break || pause_break
            || self.options.debug.break_expr_ids.contains(&expr.id);
        let controller = self.options.debug.controller.clone();
        if !stopped && !controller.as_ref().is_some_and(DebugController::records_history) {
            return Ok(());
        }
        let locals = frame
            .locals
            .iter()
            .map(|(name, value)| snapshot_value(name.clone(), &value.borrow()))
            .collect();
        let stack = self.stack();
        let snapshot = BreakpointSnapshot {
            function,
            expr_id: expr.id,
            span: expr.span,
            source,
            stack,
            locals,
        };
        let history_sequence = controller
            .as_ref()
            .filter(|controller| controller.records_history())
            .and_then(|controller| controller.record_history(DebugHistoryEntry::Checkpoint {
                snapshot: snapshot.clone(),
            }));
        if !stopped {
            return Ok(());
        }
        self.breakpoints.push(snapshot.clone());
        self.emit(TraceEventKind::Breakpoint, Some(expr), None);
        if let Some(controller) = controller {
            let reason = if pause_break {
                DebugStopReason::Pause
            } else if step_break {
                DebugStopReason::Step
            } else {
                DebugStopReason::Breakpoint
            };
            match controller.stop_and_wait(DebugStopEvent { reason, snapshot, history_sequence }) {
                DebugResumeAction::Continue => {
                    self.options.debug.step_mode = DebugStepMode::Continue;
                }
                DebugResumeAction::StepInto => {
                    self.options.debug.step_mode = DebugStepMode::Into;
                    self.options.debug.step_reference_depth = depth;
                }
                DebugResumeAction::StepOver => {
                    self.options.debug.step_mode = DebugStepMode::Over;
                    self.options.debug.step_reference_depth = depth;
                }
                DebugResumeAction::StepOut => {
                    self.options.debug.step_mode = DebugStepMode::Out;
                    self.options.debug.step_reference_depth = depth;
                }
                DebugResumeAction::Terminate => {
                    return Err(MirDiagnostic::new(
                        "execution.mir.cancelled",
                        "debug session terminated",
                    ));
                }
            }
        }
        Ok(())
    }

    fn source_location(&self, function: &str, expr_id: usize) -> Option<SourceLocation> {
        let debug = self.program.debug.as_ref()?;
        let location = debug.locations.iter().find(|location| {
            location.mir_id == Some(expr_id) && location.scope.function == function
        })?;
        let source = debug
            .sources
            .iter()
            .find(|source| source.id == location.source.file_id)?;
        Some(SourceLocation {
            path: source
                .workspace_relative_path
                .clone()
                .unwrap_or_else(|| source.path.clone()),
            line: location.source.start_line,
            column: location.source.start_column,
        })
    }

    fn stack(&self) -> Vec<MirStackFrame> {
        self.frames
            .iter()
            .rev()
            .map(|frame| {
                let function = &self.program.functions[frame.function];
                let span = frame.current_expr.and_then(|id| {
                    function
                        .expr_indices
                        .get(&id)
                        .and_then(|index| function.wire.exprs[*index].span)
                });
                MirStackFrame {
                    function: function.wire.name.clone(),
                    expr_id: frame.current_expr,
                    span,
                }
            })
            .collect()
    }

    fn run_parser(
        &mut self,
        parser: &ParserValue,
        source: &str,
        config: &[MirValue],
    ) -> Result<MirValue, MirDiagnostic> {
        let parsed = self.run_parser_reply_configured(parser, source, config, true)?;
        self.parser_reply_to_result(parsed, source)
    }

    fn start_parse_stream(
        &mut self,
        parser: &ParserValue,
        initial: &[u8],
        finished: bool,
        byte_input: bool,
        config: StreamingConfig,
        ascii_whitespace_only: Option<bool>,
    ) -> Result<MirValue, MirDiagnostic> {
        let mut next_callback = 0;
        let plan = mir_parser_to_plan(parser, &mut next_callback)
            .map_err(|error| MirDiagnostic::new(error.code, error.message))?
            .ok_or_else(|| {
                MirDiagnostic::new(
                    "parse.stream.plan_required",
                    "streaming requires a canonical parser plan",
                )
            })?;
        let plan = binary_mir_parser_plan(
            plan,
            primitive_mir_parser_plan(PlanNode::Eof),
            |left, right| PlanNode::SkipRight { left, right },
        );
        let mut capabilities = self.options.capabilities.clone();
        if !plan.closures.is_empty() {
            capabilities.insert("parse.callback.mir_closure".into());
        }
        if plan
            .plan
            .nodes
            .iter()
            .any(PlanNode::requires_dynamic_callback)
        {
            capabilities.insert("parse.callback.dynamic_closure".into());
        }
        let verify_limits = PlanVerifyLimits {
            capabilities,
            ..PlanVerifyLimits::default()
        };
        let execution_limits = PlanExecutionLimits {
            max_input_bytes: config.max_retained_bytes,
            max_steps: self
                .options
                .budget
                .max_steps
                .saturating_sub(self.usage.steps),
            max_call_depth: self.options.budget.max_call_depth,
            max_diagnostics: config.max_diagnostics,
            max_repeat_items: 1_000_000,
            max_expected_items: 128,
            max_context_depth: 64,
            max_recovery_scan: config.max_backtrack_bytes,
            recovery_enabled: true,
            ascii_whitespace_only: ascii_whitespace_only.unwrap_or_default(),
            ..Default::default()
        };
        let session = if byte_input {
            PlanStreamSession::new_owned_bytes(plan.plan, verify_limits, execution_limits, config)
        } else {
            PlanStreamSession::new_owned(plan.plan, verify_limits, execution_limits, config)
        };
        let mut session = session.map_err(|_| {
            MirDiagnostic::new(
                "parse.stream.config_invalid",
                "invalid streaming configuration",
            )
        })?;
        let outcome = session.feed(initial).map_err(|_| {
            MirDiagnostic::new("parse.stream.state_invalid", "stream session is terminal")
        })?;
        if matches!(outcome, PlanStreamOutcome::Failed { .. }) {
            let source = String::from_utf8_lossy(session.retained_input()).into_owned();
            return self.parse_stream_outcome_to_mir(outcome, None, &source);
        }
        if finished {
            let source = String::from_utf8_lossy(session.retained_input()).into_owned();
            let mut host = MirPlanCallbackHost {
                machine: self,
                closures: plan.closures,
            };
            let outcome = session.finish(&mut host).map_err(|_| {
                MirDiagnostic::new("parse.stream.state_invalid", "stream session is terminal")
            })?;
            return self.parse_stream_outcome_to_mir(outcome, None, &source);
        }
        let continuation = mir_stream_continuation(MirParseStream::V1(MirParseStreamSession {
            session,
            closures: plan.closures,
            byte_input,
        }));
        self.parse_stream_outcome_to_mir(outcome, Some(continuation), "")
    }

    fn resume_parse_stream(
        &mut self,
        continuation: &MirParseContinuation,
        chunk: &[u8],
        byte_input: bool,
    ) -> Result<MirValue, MirDiagnostic> {
        use reml_contracts::stdlib::v3::StreamAccessErrorTag;
        let state = continuation.0.borrow_mut().take();
        let Some(MirParseStream::V1(mut state)) = state else {
            return Ok(mir_stream_operation_error(
                1,
                mir_stream_reason(StreamAccessErrorTag::StaleContinuation),
            ));
        };
        if state.byte_input != byte_input {
            *continuation.0.borrow_mut() = Some(MirParseStream::V1(state));
            return Ok(mir_stream_operation_error(
                1,
                mir_stream_reason(StreamAccessErrorTag::InputModeMismatch),
            ));
        }
        let outcome = state.session.feed(chunk).map_err(|_| {
            MirDiagnostic::new("parse.stream.state_invalid", "stream session is terminal")
        })?;
        let source = String::from_utf8_lossy(state.session.retained_input()).into_owned();
        if matches!(outcome, PlanStreamOutcome::NeedMore { .. }) {
            *continuation.0.borrow_mut() = Some(MirParseStream::V1(state));
        }
        self.parse_stream_outcome_to_mir(outcome, None, &source)
    }

    fn finish_parse_stream(
        &mut self,
        continuation: &MirParseContinuation,
    ) -> Result<MirValue, MirDiagnostic> {
        let state = continuation.0.borrow_mut().take();
        let Some(MirParseStream::V1(mut state)) = state else {
            return Ok(mir_stream_operation_error(
                1,
                mir_stream_reason(
                    reml_contracts::stdlib::v3::StreamAccessErrorTag::StaleContinuation,
                ),
            ));
        };
        let source = String::from_utf8_lossy(state.session.retained_input()).into_owned();
        let mut host = MirPlanCallbackHost {
            machine: self,
            closures: state.closures,
        };
        let outcome = state.session.finish(&mut host).map_err(|_| {
            MirDiagnostic::new("parse.stream.state_invalid", "stream session is terminal")
        })?;
        self.parse_stream_outcome_to_mir(outcome, None, &source)
    }

    fn cancel_parse_stream(
        &mut self,
        continuation: &MirParseContinuation,
    ) -> Result<MirValue, MirDiagnostic> {
        let state = continuation.0.borrow_mut().take();
        let Some(MirParseStream::V1(mut state)) = state else {
            return Ok(mir_stream_operation_error(
                1,
                mir_stream_reason(
                    reml_contracts::stdlib::v3::StreamAccessErrorTag::StaleContinuation,
                ),
            ));
        };
        let outcome = state.session.cancel().map_err(|_| {
            MirDiagnostic::new("parse.stream.state_invalid", "stream session is terminal")
        })?;
        self.parse_stream_outcome_to_mir(outcome, None, "")
    }

    fn parse_stream_outcome_to_mir(
        &self,
        outcome: PlanStreamOutcome,
        continuation: Option<MirValue>,
        source: &str,
    ) -> Result<MirValue, MirDiagnostic> {
        let (status, result, metrics) = match outcome {
            PlanStreamOutcome::NeedMore { .. } => ("need_more", None, None),
            PlanStreamOutcome::Complete { result, metrics } => {
                let reply = plan_envelope_to_parser_reply(result)?;
                (
                    "complete",
                    Some(self.parser_reply_to_result(reply, source)?),
                    Some(metrics),
                )
            }
            PlanStreamOutcome::Failed { result, metrics } => {
                let reply = plan_envelope_to_parser_reply(result)?;
                (
                    "failed",
                    Some(self.parser_reply_to_result(reply, source)?),
                    Some(metrics),
                )
            }
            PlanStreamOutcome::Cancelled { metrics } => ("cancelled", None, Some(metrics)),
        };
        let continuation = continuation.unwrap_or_else(none_value);
        let result = result.map_or(
            MirValue::Constructor {
                name: "None".into(),
                args: Vec::new(),
            },
            |value| MirValue::Constructor {
                name: "Some".into(),
                args: vec![value],
            },
        );
        let metrics = metrics.map_or(MirValue::Unit, |metrics| {
            MirValue::Record(BTreeMap::from([
                (
                    "feed_count".into(),
                    MirValue::UInt(metrics.feed_count.into()),
                ),
                (
                    "peak_retained_bytes".into(),
                    MirValue::UInt(metrics.peak_retained_bytes as u128),
                ),
                (
                    "received_bytes".into(),
                    MirValue::UInt(metrics.received_bytes as u128),
                ),
            ]))
        });
        Ok(MirValue::Record(BTreeMap::from([
            ("continuation".into(), continuation),
            ("generation".into(), MirValue::Int(1)),
            ("metrics".into(), metrics),
            ("result".into(), result),
            ("status".into(), MirValue::String(status.into())),
        ])))
    }

    fn start_parse_stream_v2(
        &mut self,
        parser: &ParserValue,
        initial: &[u8],
        finished: bool,
        byte_input: bool,
        require_eof: bool,
        config: PlanStreamV2Config,
        ascii_whitespace_only: Option<bool>,
    ) -> Result<MirValue, MirDiagnostic> {
        let mut next_callback = 0;
        let mut plan = mir_parser_to_plan(parser, &mut next_callback)
            .map_err(|error| MirDiagnostic::new(error.code, error.message))?
            .ok_or_else(|| {
                MirDiagnostic::new(
                    "parse.stream.plan_required",
                    "streaming requires a canonical parser plan",
                )
            })?;
        if require_eof {
            plan = binary_mir_parser_plan(
                plan,
                primitive_mir_parser_plan(PlanNode::Eof),
                |left, right| PlanNode::SkipRight { left, right },
            );
        }
        let mut capabilities = self.options.capabilities.clone();
        if !plan.closures.is_empty() {
            capabilities.insert("parse.callback.mir_closure".into());
        }
        let verify_limits = PlanVerifyLimits {
            capabilities,
            ..PlanVerifyLimits::default()
        };
        let execution_limits = PlanExecutionLimits {
            max_input_bytes: usize::try_from(config.max_total_bytes).unwrap_or(usize::MAX),
            max_steps: self
                .options
                .budget
                .max_steps
                .saturating_sub(self.usage.steps),
            max_call_depth: self.options.budget.max_call_depth,
            max_diagnostics: 256,
            max_repeat_items: 1_000_000,
            max_expected_items: 128,
            max_context_depth: 64,
            max_recovery_scan: PlanExecutionLimits::default().max_recovery_scan,
            recovery_enabled: true,
            ascii_whitespace_only: ascii_whitespace_only.unwrap_or_default(),
            ..Default::default()
        };
        let Ok(session) =
            PlanStreamV2Session::new_owned(plan.plan, verify_limits, execution_limits, config)
        else {
            return self.parse_stream_v2_outcome_to_mir(
                reml_parse_plan::stream::unsupported_stream_v2_plan(ascii_whitespace_only),
                None,
            );
        };
        let mut state = MirParseStreamV2Session {
            session,
            closures: plan.closures,
            byte_input,
        };
        let mut host = MirPlanCallbackHost {
            machine: self,
            closures: std::mem::take(&mut state.closures),
        };
        let mut outcome = state.session.feed(initial, &mut host).map_err(|_| {
            MirDiagnostic::new("parse.stream.state_invalid", "stream session is terminal")
        })?;
        state.closures = std::mem::take(&mut host.closures);
        drop(host);
        if finished && matches!(outcome, PlanStreamV2Outcome::NeedMore { .. }) {
            let mut host = MirPlanCallbackHost {
                machine: self,
                closures: std::mem::take(&mut state.closures),
            };
            outcome = state.session.finish(&mut host).map_err(|_| {
                MirDiagnostic::new("parse.stream.state_invalid", "stream session is terminal")
            })?;
            state.closures = std::mem::take(&mut host.closures);
            drop(host);
        }
        let pending = matches!(
            outcome,
            PlanStreamV2Outcome::NeedMore { .. } | PlanStreamV2Outcome::Backpressure { .. }
        );
        let continuation = pending.then(|| mir_stream_continuation(MirParseStream::V2(state)));
        self.parse_stream_v2_outcome_to_mir(outcome, continuation)
    }

    fn resume_parse_stream_v2(
        &mut self,
        continuation: &MirParseContinuation,
        chunk: &[u8],
        byte_input: bool,
    ) -> Result<MirValue, MirDiagnostic> {
        use reml_contracts::stdlib::v3::StreamAccessErrorTag;
        let state = continuation.0.borrow_mut().take();
        let Some(MirParseStream::V2(mut state)) = state else {
            return Ok(mir_stream_operation_error(
                2,
                mir_stream_reason(StreamAccessErrorTag::StaleContinuation),
            ));
        };
        if state.byte_input != byte_input {
            *continuation.0.borrow_mut() = Some(MirParseStream::V2(state));
            return Ok(mir_stream_operation_error(
                2,
                mir_stream_reason(StreamAccessErrorTag::InputModeMismatch),
            ));
        }
        let mut host = MirPlanCallbackHost {
            machine: self,
            closures: std::mem::take(&mut state.closures),
        };
        let outcome = state.session.feed(chunk, &mut host).map_err(|_| {
            MirDiagnostic::new("parse.stream.state_invalid", "stream session is terminal")
        })?;
        state.closures = std::mem::take(&mut host.closures);
        drop(host);
        let pending = matches!(
            outcome,
            PlanStreamV2Outcome::NeedMore { .. } | PlanStreamV2Outcome::Backpressure { .. }
        );
        if pending {
            *continuation.0.borrow_mut() = Some(MirParseStream::V2(state));
        }
        self.parse_stream_v2_outcome_to_mir(outcome, None)
    }

    fn terminal_parse_stream_v2(
        &mut self,
        continuation: &MirParseContinuation,
        operation: &str,
    ) -> Result<MirValue, MirDiagnostic> {
        let state = continuation.0.borrow_mut().take();
        let Some(MirParseStream::V2(mut state)) = state else {
            return Ok(mir_stream_operation_error(
                2,
                mir_stream_reason(
                    reml_contracts::stdlib::v3::StreamAccessErrorTag::StaleContinuation,
                ),
            ));
        };
        let outcome = match operation {
            "finish" => {
                let mut host = MirPlanCallbackHost {
                    machine: self,
                    closures: std::mem::take(&mut state.closures),
                };
                state.session.finish(&mut host).map_err(|_| {
                    MirDiagnostic::new("parse.stream.state_invalid", "stream session is terminal")
                })?
            }
            "cancel" => state.session.cancel().map_err(|_| {
                MirDiagnostic::new("parse.stream.state_invalid", "stream session is terminal")
            })?,
            "feeder_error" => state.session.feeder_error().map_err(|_| {
                MirDiagnostic::new("parse.stream.state_invalid", "stream session is terminal")
            })?,
            _ => unreachable!(),
        };
        self.parse_stream_v2_outcome_to_mir(outcome, None)
    }

    fn parse_stream_v2_outcome_to_mir(
        &self,
        outcome: PlanStreamV2Outcome,
        continuation: Option<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let (status, result, rest, metrics) = match outcome {
            PlanStreamV2Outcome::NeedMore { metrics } => ("need_more", None, Vec::new(), metrics),
            PlanStreamV2Outcome::Complete {
                result,
                rest,
                metrics,
            } => {
                let reply = plan_envelope_to_parser_reply(result)?;
                let received_bytes = usize::try_from(metrics.received_bytes).map_err(|_| {
                    MirDiagnostic::new(
                        "parse.stream.offset_overflow",
                        "stream byte offset does not fit the MIR host address space",
                    )
                })?;
                (
                    "complete",
                    Some(self.parser_reply_to_result_with_position(
                        reply,
                        "",
                        received_bytes,
                        metrics.text_end,
                    )?),
                    rest,
                    metrics,
                )
            }
            PlanStreamV2Outcome::Backpressure { metrics, .. } => {
                ("backpressure", None, Vec::new(), metrics)
            }
            PlanStreamV2Outcome::Cancelled { metrics } => ("cancelled", None, Vec::new(), metrics),
            PlanStreamV2Outcome::Failed { result, metrics } => {
                let reply = plan_envelope_to_parser_reply(result)?;
                let received_bytes = usize::try_from(metrics.received_bytes).map_err(|_| {
                    MirDiagnostic::new(
                        "parse.stream.offset_overflow",
                        "stream byte offset does not fit the MIR host address space",
                    )
                })?;
                (
                    "failed",
                    Some(self.parser_reply_to_result_with_input_len(reply, "", received_bytes)?),
                    Vec::new(),
                    metrics,
                )
            }
        };
        let continuation = continuation.unwrap_or_else(none_value);
        let result = result.map_or(
            MirValue::Constructor {
                name: "None".into(),
                args: Vec::new(),
            },
            |value| MirValue::Constructor {
                name: "Some".into(),
                args: vec![value],
            },
        );
        let rest = MirValue::ByteBuffer(rest.into());
        let metrics = MirValue::Record(BTreeMap::from([
            (
                "received_bytes".into(),
                MirValue::UInt(metrics.received_bytes.into()),
            ),
            (
                "reclaimed_bytes".into(),
                MirValue::UInt(metrics.reclaimed_bytes.into()),
            ),
            (
                "peak_retained_bytes".into(),
                MirValue::UInt(metrics.peak_retained_bytes as u128),
            ),
        ]));
        Ok(MirValue::Record(BTreeMap::from([
            ("continuation".into(), continuation),
            ("generation".into(), MirValue::Int(2)),
            ("metrics".into(), metrics),
            ("rest".into(), rest),
            ("result".into(), result),
            ("status".into(), MirValue::String(status.into())),
        ])))
    }

    fn public_parse_limits(&self, config: &[MirValue]) -> PlanExecutionLimits {
        decode_public_parse_execution_limits(
            config,
            usize::try_from(self.options.budget.max_allocation_bytes).unwrap_or(usize::MAX),
            self.options
                .budget
                .max_steps
                .saturating_sub(self.usage.steps),
            self.options.budget.max_call_depth,
        )
    }

    pub(super) fn run_parser_reply_configured(
        &mut self,
        parser: &ParserValue,
        source: &str,
        config: &[MirValue],
        require_eof: bool,
    ) -> Result<ParserReplyValue, MirDiagnostic> {
        let profile = decode_parser_recovery_profile(config);
        let previous_profile = std::mem::replace(&mut self.parser_recovery_profile, profile);
        let mut next_callback = 0;
        let parsed = match mir_parser_to_plan(parser, &mut next_callback) {
            Ok(Some(mut plan)) => {
                if require_eof {
                    plan.plan.require_eof();
                }
                self.execute_public_parser_plan(plan, source, config)
            }
            Ok(None) => match mir_recursive_parser_to_rule_plan(parser, &mut next_callback) {
                Ok(Some(mut plan)) => {
                    if require_eof {
                        plan.plan.require_eof();
                    }
                    self.execute_public_rule_parser_plan(plan, source, config)
                }
                Ok(None) => self.run_parser_fallback(parser, source, config, require_eof),
                Err(error) => Err(MirDiagnostic::new(error.code, error.message)),
            },
            Err(error) => Err(MirDiagnostic::new(error.code, error.message)),
        };
        self.parser_recovery_profile = previous_profile;
        parsed
    }

    fn run_parser_fallback(
        &mut self,
        parser: &ParserValue,
        source: &str,
        config: &[MirValue],
        require_eof: bool,
    ) -> Result<ParserReplyValue, MirDiagnostic> {
        let limits = self.public_parse_limits(config);
        if let Some(failure) = limits
            .configuration_failure()
            .or_else(|| limits.input_failure(source.len()))
        {
            return plan_envelope_to_parser_reply(failure);
        }
        let previous = self.fallback_parser_budget.replace(FallbackParserBudget {
            limits,
            invocations: 0,
            depth: 0,
            backtracks: 0,
            recovered: 0,
            failure: None,
        });
        let reply = self.parse_parser_reply(parser, source);
        let budget = std::mem::replace(&mut self.fallback_parser_budget, previous)
            .expect("fallback parser budget is scoped to this invocation");
        if let Some(failure) = budget.failure {
            return plan_envelope_to_parser_reply(failure);
        }
        let mut reply = reply?;
        if require_eof && reply.is_success() && reply.offset != source.len() {
            reply.value = None;
            reply.expected = vec!["eof".into()];
            reply.recovery = None;
            reply.structured_diagnostics.clear();
        }
        if !reply.is_success()
            && reply.structured_diagnostics.is_empty()
            && !reply.expected.is_empty()
        {
            let offset = reply.offset;
            reply
                .structured_diagnostics
                .push(PlanDiagnostic::expected_text(
                    source.get(offset..).unwrap_or_default(),
                    offset,
                    reply.expected.iter().cloned(),
                ));
        }
        Ok(reply)
    }

    fn parser_reply_to_result(
        &self,
        parsed: ParserReplyValue,
        source: &str,
    ) -> Result<MirValue, MirDiagnostic> {
        self.parser_reply_to_result_with_input_len(parsed, source, source.len())
    }

    pub(super) fn parser_reply_to_result_with_input_len(
        &self,
        parsed: ParserReplyValue,
        retained_source: &str,
        logical_input_len: usize,
    ) -> Result<MirValue, MirDiagnostic> {
        self.parser_reply_to_result_with_position(parsed, retained_source, logical_input_len, None)
    }

    fn parser_reply_to_result_with_position(
        &self,
        parsed: ParserReplyValue,
        retained_source: &str,
        logical_input_len: usize,
        text_end: Option<reml_parse_plan::lexer::SourcePosition>,
    ) -> Result<MirValue, MirDiagnostic> {
        let offset = parsed.offset.min(logical_input_len);
        let mut retained_offset = parsed.offset.min(retained_source.len());
        while !retained_source.is_char_boundary(retained_offset) {
            retained_offset -= 1;
        }
        let recovery = parsed.recovery.clone();
        let value = parsed.value.map_or(
            MirValue::Constructor {
                name: "None".into(),
                args: Vec::new(),
            },
            |value| MirValue::Constructor {
                name: "Some".into(),
                args: vec![value],
            },
        );
        let success = matches!(&value, MirValue::Constructor { name, .. } if name == "Some");
        let position_source =
            (retained_source.len() == logical_input_len).then_some(retained_source);
        let span = if success {
            MirValue::Constructor {
                name: "Some".into(),
                args: vec![match text_end {
                    Some(end) => MirValue::Record(BTreeMap::from([
                        ("start".into(), mir_input_position(0, 1, 1)),
                        (
                            "end".into(),
                            mir_input_position(
                                end.byte as i128,
                                end.line as i128,
                                end.column as i128,
                            ),
                        ),
                    ])),
                    None => mir_parser_span(position_source, 0, offset),
                }],
            }
        } else {
            MirValue::Constructor {
                name: "None".into(),
                args: Vec::new(),
            }
        };
        let diagnostics = if !parsed.structured_diagnostics.is_empty() {
            parsed
                .structured_diagnostics
                .iter()
                .map(structured_diagnostic_to_mir)
                .collect()
        } else if let Some(recovery) = recovery.as_ref() {
            let fixits = match &recovery.action {
                RecoveryActionValue::Insert(token) => vec![MirValue::Record(BTreeMap::from([
                    ("kind".into(), MirValue::String("insert_token".into())),
                    ("token".into(), MirValue::String(token.clone())),
                ]))],
                _ => Vec::new(),
            };
            let recover = MirValue::Record(BTreeMap::from([
                (
                    "action".into(),
                    MirValue::String(recovery.action.name().into()),
                ),
                (
                    "context".into(),
                    match &recovery.action {
                        RecoveryActionValue::Context(context) => MirValue::String(context.clone()),
                        _ => MirValue::Unit,
                    },
                ),
                (
                    "inserted".into(),
                    match &recovery.action {
                        RecoveryActionValue::Insert(token) => MirValue::String(token.clone()),
                        _ => MirValue::Unit,
                    },
                ),
                ("mode".into(), MirValue::String("collect".into())),
                (
                    "sync".into(),
                    recovery
                        .sync
                        .clone()
                        .map(MirValue::String)
                        .unwrap_or(MirValue::Unit),
                ),
            ]));
            vec![MirValue::Record(BTreeMap::from([
                ("code".into(), MirValue::String("parse.recovered".into())),
                ("message".into(), MirValue::String(recovery.message.clone())),
                ("offset".into(), MirValue::Int(recovery.offset as i128)),
                ("recover".into(), recover),
                ("fixits".into(), MirValue::Array(fixits)),
            ]))]
        } else if success {
            Vec::new()
        } else {
            let message = if parsed.expected.is_empty() {
                "parse failed".to_string()
            } else {
                parsed.expected.join(" or ")
            };
            vec![MirValue::Record(BTreeMap::from([
                ("code".into(), MirValue::String("parse.expected".into())),
                ("message".into(), MirValue::String(message)),
                ("offset".into(), MirValue::Int(offset as i128)),
                ("consumed".into(), MirValue::Bool(parsed.consumed)),
                ("committed".into(), MirValue::Bool(parsed.committed)),
                (
                    "expected".into(),
                    MirValue::Array(parsed.expected.into_iter().map(MirValue::String).collect()),
                ),
            ]))]
        };
        Ok(MirValue::Record(BTreeMap::from([
            ("diagnostics".into(), MirValue::Array(diagnostics)),
            ("offset".into(), MirValue::Int(offset as i128)),
            (
                "rest".into(),
                MirValue::String(retained_source[retained_offset..].to_owned()),
            ),
            ("span".into(), span),
            ("recovered".into(), MirValue::Bool(recovery.is_some())),
            (
                "legacy_error".into(),
                MirValue::Constructor {
                    name: "None".into(),
                    args: Vec::new(),
                },
            ),
            ("value".into(), value),
        ])))
    }

    pub(super) fn execute_public_parser_plan(
        &mut self,
        plan: MirParserPlan,
        source: &str,
        config: &[MirValue],
    ) -> Result<ParserReplyValue, MirDiagnostic> {
        let mut capabilities = self.options.capabilities.clone();
        if !plan.closures.is_empty() {
            capabilities.insert("parse.callback.mir_closure".into());
        }
        if plan
            .plan
            .nodes
            .iter()
            .any(PlanNode::requires_dynamic_callback)
        {
            capabilities.insert("parse.callback.dynamic_closure".into());
        }
        let verify_limits = PlanVerifyLimits {
            capabilities,
            ..PlanVerifyLimits::default()
        };
        let execution_limits = self.public_parse_limits(config);
        let mut host = MirPlanCallbackHost {
            machine: self,
            closures: plan.closures,
        };
        let result = execute_parse_plan(
            &plan.plan,
            source,
            &verify_limits,
            &execution_limits,
            &mut host,
        );
        plan_envelope_to_parser_reply(result)
    }

    fn execute_public_rule_parser_plan(
        &mut self,
        plan: MirRuleParserPlan,
        source: &str,
        config: &[MirValue],
    ) -> Result<ParserReplyValue, MirDiagnostic> {
        let mut capabilities = self.options.capabilities.clone();
        if !plan.closures.is_empty() {
            capabilities.insert("parse.callback.mir_closure".into());
        }
        if plan.plan.plan.nodes.iter().any(PlanNode::requires_dynamic_callback) {
            capabilities.insert("parse.callback.dynamic_closure".into());
        }
        let verify_limits = PlanVerifyLimits {
            capabilities,
            ..PlanVerifyLimits::default()
        };
        let execution_limits = self.public_parse_limits(config);
        let mut host = MirPlanCallbackHost {
            machine: self,
            closures: plan.closures,
        };
        plan_envelope_to_parser_reply(reml_parse_plan::execute_rule_plan(
            &plan.plan,
            source,
            &verify_limits,
            &execution_limits,
            &mut host,
        ))
    }

    fn run_parser_tokens(
        &mut self,
        parser: &ParserValue,
        output: &LexerOutput,
        config: &[MirValue],
    ) -> Result<MirValue, MirDiagnostic> {
        let profile = decode_parser_recovery_profile(config);
        let previous_profile = std::mem::replace(&mut self.parser_recovery_profile, profile);
        let mut next_callback = 0;
        let parsed = match mir_parser_to_plan(parser, &mut next_callback) {
            Ok(Some(plan)) => self.execute_public_parser_token_plan(plan, output, config),
            Ok(None) => Err(MirDiagnostic::new(
                "parse.plan.input_kind_mismatch",
                "token input requires a canonical parser plan",
            )),
            Err(error) => Err(MirDiagnostic::new(error.code, error.message)),
        };
        self.parser_recovery_profile = previous_profile;
        self.parser_reply_to_result(parsed?, output.source())
    }

    fn run_parser_bytes(
        &mut self,
        parser: &ParserValue,
        input: &[u8],
        config: &[MirValue],
    ) -> Result<MirValue, MirDiagnostic> {
        let profile = decode_parser_recovery_profile(config);
        let previous_profile = std::mem::replace(&mut self.parser_recovery_profile, profile);
        let mut next_callback = 0;
        let parsed = match mir_parser_to_plan(parser, &mut next_callback) {
            Ok(Some(plan)) => self.execute_public_parser_byte_plan(plan, input, config),
            Ok(None) => Err(MirDiagnostic::new(
                "parse.plan.input_kind_mismatch",
                "byte input requires a canonical parser plan",
            )),
            Err(error) => Err(MirDiagnostic::new(error.code, error.message)),
        };
        self.parser_recovery_profile = previous_profile;
        let parsed = parsed?;
        let offset = parsed.offset.min(input.len());
        let placeholder = "\0".repeat(input.len());
        let mut result = self.parser_reply_to_result(parsed, &placeholder)?;
        if let MirValue::Record(fields) = &mut result {
            fields.insert(
                "rest".into(),
                MirValue::Array(
                    input[offset..]
                        .iter()
                        .map(|byte| MirValue::UInt(u128::from(*byte)))
                        .collect(),
                ),
            );
        }
        Ok(result)
    }

    fn observe_parser_text(
        &mut self,
        parser: &ParserValue,
        source: &str,
        config: &[MirValue],
    ) -> Result<String, MirDiagnostic> {
        let mut next_callback = 0;
        let plan = mir_parser_to_plan(parser, &mut next_callback)
            .map_err(|error| MirDiagnostic::new(error.code, error.message))?
            .ok_or_else(|| {
                MirDiagnostic::new(
                    "parse.observe.plan_required",
                    "observation requires a canonical parser plan",
                )
            })?;
        let mut capabilities = self.options.capabilities.clone();
        if !plan.closures.is_empty() {
            capabilities.insert("parse.callback.mir_closure".into());
        }
        if plan
            .plan
            .nodes
            .iter()
            .any(PlanNode::requires_dynamic_callback)
        {
            capabilities.insert("parse.callback.dynamic_closure".into());
        }
        let verify_limits = PlanVerifyLimits {
            capabilities,
            ..PlanVerifyLimits::default()
        };
        let execution_limits = self.public_parse_limits(config);
        let mut host = MirPlanCallbackHost {
            machine: self,
            closures: plan.closures,
        };
        let report = execute_observed_plan(
            &plan.plan,
            source,
            &verify_limits,
            &execution_limits,
            PlanObservationConfig {
                trace: true,
                rule_timing: true,
                max_trace_events: 10_000,
            },
            &mut host,
        )
        .map_err(|error| {
            MirDiagnostic::new("parse.observe.serialization_failed", error.to_string())
        })?;
        serde_json::to_string(&report).map_err(|error| {
            MirDiagnostic::new("parse.observe.serialization_failed", error.to_string())
        })
    }

    fn observe_parser_bytes(
        &mut self,
        parser: &ParserValue,
        input: &[u8],
        config: &[MirValue],
    ) -> Result<String, MirDiagnostic> {
        let mut next_callback = 0;
        let plan = mir_parser_to_plan(parser, &mut next_callback)
            .map_err(|error| MirDiagnostic::new(error.code, error.message))?
            .ok_or_else(|| {
                MirDiagnostic::new(
                    "parse.observe.plan_required",
                    "observation requires a canonical parser plan",
                )
            })?;
        let mut capabilities = self.options.capabilities.clone();
        if !plan.closures.is_empty() {
            capabilities.insert("parse.callback.mir_closure".into());
        }
        if plan
            .plan
            .nodes
            .iter()
            .any(PlanNode::requires_dynamic_callback)
        {
            capabilities.insert("parse.callback.dynamic_closure".into());
        }
        let verify_limits = PlanVerifyLimits {
            capabilities,
            ..PlanVerifyLimits::default()
        };
        let execution_limits = self.public_parse_limits(config);
        let mut host = MirPlanCallbackHost {
            machine: self,
            closures: plan.closures,
        };
        let report = execute_observed_byte_plan(
            &plan.plan,
            input,
            &verify_limits,
            &execution_limits,
            PlanObservationConfig {
                trace: true,
                rule_timing: true,
                max_trace_events: 10_000,
            },
            &mut host,
        )
        .map_err(|error| {
            MirDiagnostic::new("parse.observe.serialization_failed", error.to_string())
        })?;
        serde_json::to_string(&report).map_err(|error| {
            MirDiagnostic::new("parse.observe.serialization_failed", error.to_string())
        })
    }

    fn execute_public_parser_byte_plan(
        &mut self,
        plan: MirParserPlan,
        input: &[u8],
        config: &[MirValue],
    ) -> Result<ParserReplyValue, MirDiagnostic> {
        let mut capabilities = self.options.capabilities.clone();
        if !plan.closures.is_empty() {
            capabilities.insert("parse.callback.mir_closure".into());
        }
        if plan
            .plan
            .nodes
            .iter()
            .any(PlanNode::requires_dynamic_callback)
        {
            capabilities.insert("parse.callback.dynamic_closure".into());
        }
        let verify_limits = PlanVerifyLimits {
            capabilities,
            ..PlanVerifyLimits::default()
        };
        let execution_limits = self.public_parse_limits(config);
        let mut host = MirPlanCallbackHost {
            machine: self,
            closures: plan.closures,
        };
        plan_envelope_to_parser_reply(reml_parse_plan::execute_bytes(
            &plan.plan,
            input,
            &verify_limits,
            &execution_limits,
            &mut host,
        ))
    }

    fn execute_public_parser_token_plan(
        &mut self,
        plan: MirParserPlan,
        output: &LexerOutput,
        config: &[MirValue],
    ) -> Result<ParserReplyValue, MirDiagnostic> {
        let mut capabilities = self.options.capabilities.clone();
        if !plan.closures.is_empty() {
            capabilities.insert("parse.callback.mir_closure".into());
        }
        if plan
            .plan
            .nodes
            .iter()
            .any(PlanNode::requires_dynamic_callback)
        {
            capabilities.insert("parse.callback.dynamic_closure".into());
        }
        let verify_limits = PlanVerifyLimits {
            capabilities,
            ..PlanVerifyLimits::default()
        };
        let execution_limits = self.public_parse_limits(config);
        let mut host = MirPlanCallbackHost {
            machine: self,
            closures: plan.closures,
        };
        let result = execute_token_plan(
            &plan.plan,
            output,
            &verify_limits,
            &execution_limits,
            &mut host,
        );
        plan_envelope_to_parser_reply(result)
    }

    fn run_parser_with_cst(
        &mut self,
        parser: &ParserValue,
        source: &str,
        config: &[MirValue],
    ) -> Result<MirValue, MirDiagnostic> {
        let parsed = self.run_parser_reply_configured(parser, source, config, false)?;
        let green = GreenTree::from_source_and_diagnostics(
            "mir-input",
            Arc::from(source),
            &parsed.structured_diagnostics,
            GreenLimits::default(),
        )
        .map_err(|error| MirDiagnostic::new(error.code, format!("green event {}", error.event)))?;
        let mut result = self.parser_reply_to_result(parsed, source)?;
        let MirValue::Record(fields) = &mut result else {
            return Ok(result);
        };
        let Some(MirValue::Constructor { name, args }) = fields.get_mut("value") else {
            return Ok(result);
        };
        if name != "Some" {
            return Ok(result);
        }
        let Some(ast) = args.first().cloned() else {
            return Ok(result);
        };
        let cst = MirValue::Cst(Arc::new(green));
        *args = vec![MirValue::Record(BTreeMap::from([
            ("ast".into(), ast),
            ("cst".into(), cst),
        ]))];
        Ok(result)
    }

    pub(super) fn parse_parser_reply(
        &mut self,
        parser: &ParserValue,
        source: &str,
    ) -> Result<ParserReplyValue, MirDiagnostic> {
        self.parse_parser_reply_at(parser, source, 0)
    }

    fn parse_parser_reply_at(
        &mut self,
        parser: &ParserValue,
        original_source: &str,
        base: usize,
    ) -> Result<ParserReplyValue, MirDiagnostic> {
        if let Some(budget) = &mut self.fallback_parser_budget {
            budget.enter(base)?;
        }
        let result = self.parse_parser_reply_at_inner(parser, original_source, base);
        if let Some(budget) = &mut self.fallback_parser_budget {
            budget.depth -= 1;
        }
        result
    }

    fn record_fallback_backtrack(&mut self, offset: usize) -> Result<(), MirDiagnostic> {
        if let Some(budget) = &mut self.fallback_parser_budget {
            budget.backtracks = budget.backtracks.saturating_add(1);
            if budget.backtracks > budget.limits.max_backtracks {
                return Err(budget.exceeded(
                    "parser.budget.backtracks",
                    "max_backtracks",
                    budget.backtracks,
                    offset,
                ));
            }
        }
        Ok(())
    }

    fn parse_fallback_choice<'parser>(
        &mut self,
        alternatives: impl IntoIterator<Item = &'parser ParserValue>,
        source: &str,
        base: usize,
    ) -> Result<ParserReplyValue, MirDiagnostic> {
        let mut alternatives = alternatives.into_iter().peekable();
        let mut farthest: Option<ParserReplyValue> = None;
        let max_expected_items = self.fallback_parser_budget.as_ref().map_or(
            PlanExecutionLimits::default().max_expected_items,
            |budget| budget.limits.max_expected_items,
        );
        while let Some(alternative) = alternatives.next() {
            let reply = self.parse_parser_reply_at(alternative, source, base)?;
            if reply.is_success() || reply.consumed || reply.committed {
                return Ok(reply);
            }
            if alternatives.peek().is_some() {
                self.record_fallback_backtrack(base)?;
            }
            match &mut farthest {
                Some(previous) if previous.offset == reply.offset => {
                    previous.expected.extend(reply.expected);
                    previous.expected.sort_unstable();
                    previous.expected.dedup();
                    previous.expected.truncate(max_expected_items);
                    if let Some(diagnostic) = previous.structured_diagnostics.first_mut() {
                        diagnostic.expected =
                            previous.expected.iter().cloned().map(Into::into).collect();
                    }
                }
                Some(previous) if previous.offset > reply.offset => {}
                _ => farthest = Some(reply),
            }
        }
        Ok(farthest.unwrap_or_else(|| ParserReplyValue::failure("alternative")))
    }

    fn parse_parser_reply_at_inner(
        &mut self,
        parser: &ParserValue,
        original_source: &str,
        base: usize,
    ) -> Result<ParserReplyValue, MirDiagnostic> {
        let source = &original_source[base..];
        let parsed = match parser {
            ParserValue::Located(inner) => {
                let mut reply = self.parse_parser_reply_at(inner, original_source, base)?;
                if let Some(value) = reply.value.take() {
                    reply.value = Some(MirValue::Record(BTreeMap::from([
                        (
                            "span".into(),
                            mir_parser_span(Some(original_source), base, base + reply.offset),
                        ),
                        ("synthetic".into(), MirValue::Bool(false)),
                        ("value".into(), value),
                    ])));
                }
                reply
            }
            ParserValue::Recursive(cell) => {
                let target = cell.borrow().as_ref().map(|value| value.as_ref().clone());
                let Some(target) = target else {
                    return Err(MirDiagnostic::new(
                        "parser.recursive.uninitialized",
                        "recursive parser was executed before initialization",
                    ));
                };
                self.parse_parser_reply_at(&target, original_source, base)?
            }
            ParserValue::DoNotation(build) => {
                let id = self.next_parse_do_bind_id;
                self.next_parse_do_bind_id = self.next_parse_do_bind_id.saturating_add(1);
                self.parse_do_bind_states.insert(
                    id,
                    ParserDoBindState {
                        source: original_source.to_owned(),
                        base,
                        offset: 0,
                        failure: None,
                    },
                );
                let built = self.call_closure(
                    build.clone(),
                    vec![MirValue::Constructor {
                        name: "@ParseDoBind".into(),
                        args: vec![MirValue::UInt(id.into())],
                    }],
                );
                let state = self.parse_do_bind_states.remove(&id).ok_or_else(|| {
                    MirDiagnostic::new(
                        "parse.do.bind_state_missing",
                        "do-notation bind state disappeared during evaluation",
                    )
                })?;
                match built {
                    Err(error) if error.code.as_ref() == "parse.do.bind_failed" => {
                        state.failure.ok_or_else(|| {
                            MirDiagnostic::new(
                                "parse.do.bind_state_missing",
                                "failed do-notation bind did not preserve parser reply",
                            )
                        })?
                    }
                    Err(error) => return Err(error),
                    Ok(MirValue::Parser(next)) => {
                        let mut reply = self.parse_parser_reply_at(
                            &next,
                            original_source,
                            base + state.offset,
                        )?;
                        reply.offset += state.offset;
                        reply.consumed |= state.offset > 0;
                        reply
                    }
                    Ok(_) => {
                        return Err(MirDiagnostic::new(
                            "execution.mir.type_contract_missing",
                            "std.parse.do_notation builder must return Parser",
                        ))
                    }
                }
            }
            ParserValue::Value(value) => ParserReplyValue::success(value.as_ref().clone(), 0),
            ParserValue::Fail(diagnostic) => ParserReplyValue {
                value: None,
                offset: diagnostic
                    .primary_span
                    .as_ref()
                    .map(|span| span.start.min(source.len()))
                    .unwrap_or(0),
                consumed: false,
                committed: false,
                expected: diagnostic
                    .expected
                    .iter()
                    .map(ToString::to_string)
                    .collect(),
                recovery: None,
                structured_diagnostics: vec![diagnostic.as_ref().clone()],
            },
            ParserValue::Eof => {
                if source.is_empty() {
                    ParserReplyValue::success(MirValue::Unit, 0)
                } else {
                    ParserReplyValue::failure("<eof>")
                }
            }
            ParserValue::Literal(text) => source.strip_prefix(text).map_or_else(
                || ParserReplyValue::failure(text.clone()),
                |_| ParserReplyValue::success(MirValue::String(text.clone()), text.len()),
            ),
            ParserValue::CharSet { chars, negated } => match source.chars().next() {
                Some(ch) if chars.contains(ch) != *negated => {
                    ParserReplyValue::success(MirValue::Char(ch), ch.len_utf8())
                }
                _ => ParserReplyValue::failure(if *negated {
                    format!("character outside {chars:?}")
                } else {
                    format!("character in {chars:?}")
                }),
            },
            ParserValue::Boundary(TextBoundary::BeginningOfLine)
            | ParserValue::CaseInsensitiveLiteral(_)
            | ParserValue::Column
            | ParserValue::Indent { .. }
            | ParserValue::Layout(_)
            | ParserValue::LayoutToken { .. }
            | ParserValue::Chain { .. }
            | ParserValue::UnaryOperators { .. }
            | ParserValue::TernaryOperators { .. } => {
                return Err(MirDiagnostic::new(
                    "parse.plan.required",
                    "position-sensitive parser requires canonical plan execution",
                ));
            }
            ParserValue::Boundary(TextBoundary::EndOfLine) => {
                if source.is_empty() || source.starts_with('\n') || source.starts_with('\r') {
                    ParserReplyValue::success(MirValue::Unit, 0)
                } else {
                    ParserReplyValue::failure("end of line")
                }
            }
            ParserValue::LineEnding => {
                let length = if source.starts_with("\r\n") {
                    2
                } else if source.starts_with('\n') || source.starts_with('\r') {
                    1
                } else {
                    0
                };
                if length == 0 {
                    ParserReplyValue::failure("line ending")
                } else {
                    ParserReplyValue::success(MirValue::Unit, length)
                }
            }
            ParserValue::Peek => ParserReplyValue::success(
                source.chars().next().map_or(
                    MirValue::Constructor {
                        name: "None".into(),
                        args: Vec::new(),
                    },
                    |value| MirValue::Constructor {
                        name: "Some".into(),
                        args: vec![MirValue::Char(value)],
                    },
                ),
                0,
            ),
            ParserValue::WhitespaceClass { .. } | ParserValue::Whitespace => {
                let (class, min) = match parser {
                    ParserValue::WhitespaceClass { class, min } => (*class, *min),
                    _ => (WhitespaceClass::Any, 1),
                };
                let ascii_only = self
                    .fallback_parser_budget
                    .as_ref()
                    .is_some_and(|budget| budget.limits.ascii_whitespace_only);
                let mut end = 0;
                let mut count = 0_u32;
                for (offset, value) in source.char_indices() {
                    if !class.matches(value, ascii_only) {
                        break;
                    }
                    end = offset + value.len_utf8();
                    count = count.saturating_add(1);
                }
                if count < min {
                    ParserReplyValue::failure("whitespace")
                } else {
                    ParserReplyValue::success(MirValue::Unit, end)
                }
            }
            ParserValue::TakeText(bytes) => {
                let length = *bytes as usize;
                if length > source.len() {
                    ParserReplyValue::failure("text bytes")
                } else if !source.is_char_boundary(length) {
                    ParserReplyValue::failure("UTF-8 boundary")
                } else {
                    ParserReplyValue::success(
                        MirValue::Array(
                            source.as_bytes()[..length]
                                .iter()
                                .map(|byte| MirValue::UInt(u128::from(*byte)))
                                .collect(),
                        ),
                        length,
                    )
                }
            }
            ParserValue::TakeCodepoints(count) => {
                let mut end = 0;
                let mut seen = 0_u32;
                for (offset, value) in source.char_indices() {
                    end = offset + value.len_utf8();
                    seen = seen.saturating_add(1);
                    if seen == *count {
                        break;
                    }
                }
                if *count == 0 {
                    ParserReplyValue::success(MirValue::String(String::new()), 0)
                } else if seen < *count {
                    ParserReplyValue::failure("codepoints")
                } else {
                    ParserReplyValue::success(MirValue::String(source[..end].into()), end)
                }
            }
            ParserValue::TakeWhile { predicate, min } => {
                let mut end = 0;
                let mut count = 0_u32;
                for (offset, value) in source.char_indices() {
                    match self.call_closure(predicate.clone(), vec![MirValue::Char(value)])? {
                        MirValue::Bool(true) => {
                            end = offset + value.len_utf8();
                            count = count.saturating_add(1);
                        }
                        MirValue::Bool(false) => break,
                        _ => {
                            return Err(MirDiagnostic::new(
                                "execution.mir.type_contract_missing",
                                "std.parse.take_while predicate must return Bool",
                            ))
                        }
                    }
                }
                if count < *min {
                    ParserReplyValue::failure("matching character")
                } else {
                    ParserReplyValue::success(MirValue::String(source[..end].into()), end)
                }
            }
            ParserValue::TakeWhileFunction { symbol, min } => {
                let index = self
                    .program
                    .function_indices
                    .get(symbol)
                    .copied()
                    .ok_or_else(|| {
                        MirDiagnostic::new(
                            "execution.mir.function_unresolved",
                            format!("parser predicate is unresolved: {symbol}"),
                        )
                    })?;
                let mut end = 0;
                let mut count = 0_u32;
                for (offset, value) in source.char_indices() {
                    match self.call_function(index, vec![MirValue::Char(value)])? {
                        MirValue::Bool(true) => {
                            end = offset + value.len_utf8();
                            count = count.saturating_add(1);
                        }
                        MirValue::Bool(false) => break,
                        _ => {
                            return Err(MirDiagnostic::new(
                                "execution.mir.type_contract_missing",
                                "std.parse.take_while predicate must return Bool",
                            ))
                        }
                    }
                }
                if count < *min {
                    ParserReplyValue::failure("matching character")
                } else {
                    ParserReplyValue::success(MirValue::String(source[..end].into()), end)
                }
            }
            ParserValue::Till(end) => {
                let mut offset = 0;
                loop {
                    let ending = self.parse_parser_reply_at(end, original_source, base + offset)?;
                    if ending.is_success() {
                        break ParserReplyValue::success(
                            MirValue::String(source[..offset].into()),
                            offset,
                        );
                    }
                    let Some(value) = source[offset..].chars().next() else {
                        let mut failure = ParserReplyValue::failure("terminating parser");
                        failure.offset = offset;
                        failure.consumed = offset > 0;
                        break failure;
                    };
                    offset += value.len_utf8();
                }
            }
            ParserValue::Grapheme => match source.graphemes(true).next() {
                Some(value) => {
                    ParserReplyValue::success(MirValue::String(value.into()), value.len())
                }
                None => ParserReplyValue::failure("grapheme"),
            },
            ParserValue::UnicodeClass { value, ranges, .. } => {
                let Some(character) = source.chars().next() else {
                    return Ok(ParserReplyValue::failure(format!("Unicode class {value}")));
                };
                let scalar = character as u32;
                if ranges
                    .binary_search_by(|range| {
                        if range.end < scalar {
                            CmpOrdering::Less
                        } else if range.start > scalar {
                            CmpOrdering::Greater
                        } else {
                            CmpOrdering::Equal
                        }
                    })
                    .is_ok()
                {
                    ParserReplyValue::success(MirValue::Char(character), character.len_utf8())
                } else {
                    ParserReplyValue::failure(format!("Unicode class {value}"))
                }
            }
            ParserValue::ForbidBidiControls => {
                if source.chars().any(|character| {
                    matches!(
                        character as u32,
                        0x200E | 0x200F | 0x202A..=0x202E | 0x2066..=0x2069
                    )
                }) {
                    ParserReplyValue::failure("text without bidi controls")
                } else {
                    ParserReplyValue::success(MirValue::Unit, 0)
                }
            }
            ParserValue::ByteAny
            | ParserValue::ByteLiteral(_)
            | ParserValue::ByteRange { .. }
            | ParserValue::TakeBytes(_)
            | ParserValue::Unsigned { .. }
            | ParserValue::Signed { .. }
            | ParserValue::UnsignedWide { .. }
            | ParserValue::BitFields { .. }
            | ParserValue::BitPattern { .. }
            | ParserValue::Varint { .. }
            | ParserValue::ZigZag(_)
            | ParserValue::Magic(_)
            | ParserValue::Crc32 { .. }
            | ParserValue::RemainingBytes
            | ParserValue::LengthPrefixed { .. } => {
                return Err(MirDiagnostic::new(
                    "parse.plan.input_kind_mismatch",
                    "byte parser cannot execute on text input",
                ));
            }
            ParserValue::Satisfy(predicate) => match source.chars().next() {
                Some(ch) => match self.call_closure(predicate.clone(), vec![MirValue::Char(ch)])? {
                    MirValue::Bool(true) => {
                        ParserReplyValue::success(MirValue::Char(ch), ch.len_utf8())
                    }
                    MirValue::Bool(false) => ParserReplyValue::failure("satisfy predicate"),
                    _ => {
                        return Err(MirDiagnostic::new(
                            "execution.mir.type_contract_missing",
                            "std.parse.satisfy predicate must return Bool",
                        ))
                    }
                },
                None => ParserReplyValue::failure("satisfy predicate"),
            },
            ParserValue::SatisfyFunction(predicate) => match source.chars().next() {
                Some(ch) => {
                    let index = self
                        .program
                        .function_indices
                        .get(predicate)
                        .copied()
                        .ok_or_else(|| {
                            MirDiagnostic::new(
                                "execution.mir.function_unresolved",
                                format!("parser predicate is unresolved: {predicate}"),
                            )
                        })?;
                    match self.call_function(index, vec![MirValue::Char(ch)])? {
                        MirValue::Bool(true) => {
                            ParserReplyValue::success(MirValue::Char(ch), ch.len_utf8())
                        }
                        MirValue::Bool(false) => ParserReplyValue::failure("satisfy predicate"),
                        _ => {
                            return Err(MirDiagnostic::new(
                                "execution.mir.type_contract_missing",
                                "std.parse.satisfy predicate must return Bool",
                            ))
                        }
                    }
                }
                None => ParserReplyValue::failure("satisfy predicate"),
            },
            ParserValue::TokenAny
            | ParserValue::TokenKind(_)
            | ParserValue::TokenLexeme(_)
            | ParserValue::TokenViewAny
            | ParserValue::TokenViewKind(_)
            | ParserValue::TokenViewLexeme(_)
            | ParserValue::TokenDecode(_, _)
            | ParserValue::TokenDecodeFunction(_, _)
            | ParserValue::TokenPosition => {
                ParserReplyValue::failure("parse.plan.input_kind_mismatch")
            }
            ParserValue::Position => {
                ParserReplyValue::success(mir_parser_span(Some(original_source), base, base), 0)
            }
            ParserValue::Identifier => parse_identifier(source).map_or_else(
                || ParserReplyValue::failure("identifier"),
                |(value, offset)| ParserReplyValue::success(MirValue::String(value), offset),
            ),
            ParserValue::Int10
            | ParserValue::Integer(_)
            | ParserValue::IntegerAuto
            | ParserValue::Float
            | ParserValue::StringLiteral(_)
            | ParserValue::CharLiteral
            | ParserValue::ManyTill { .. }
            | ParserValue::SyncTo(_)
            | ParserValue::RecoverBlock { .. } => {
                let mut next_callback = 0;
                let plan = mir_parser_to_plan(parser, &mut next_callback)
                    .map_err(|error| MirDiagnostic::new(error.code, error.message))?
                    .ok_or_else(|| {
                        MirDiagnostic::new(
                            "parse.plan.required",
                            "literal parser requires a canonical parser plan",
                        )
                    })?;
                let mut reply = self.execute_public_parser_plan(plan, source, &[])?;
                for diagnostic in &mut reply.structured_diagnostics {
                    if let Some(span) = &mut diagnostic.primary_span {
                        span.start += base;
                        span.end += base;
                    }
                }
                reply
            }
            ParserValue::CommentLine(prefix) => source.strip_prefix(prefix).map_or_else(
                || ParserReplyValue::failure(prefix.clone()),
                |rest| {
                    let body = rest.find('\n').map_or(rest.len(), |offset| offset + 1);
                    ParserReplyValue::success(MirValue::Unit, prefix.len() + body)
                },
            ),
            ParserValue::CommentBlock { open, close, .. } => source
                .strip_prefix(open)
                .and_then(|rest| {
                    rest.find(close)
                        .map(|offset| open.len() + offset + close.len())
                })
                .map_or_else(
                    || ParserReplyValue::failure(format!("{open}...{close}")),
                    |offset| ParserReplyValue::success(MirValue::Unit, offset),
                ),
            ParserValue::Or(left, right) => {
                self.parse_fallback_choice([left.as_ref(), right.as_ref()], original_source, base)?
            }
            ParserValue::Choice(alternatives) => {
                self.parse_fallback_choice(alternatives, original_source, base)?
            }
            ParserValue::Optional(inner) => {
                let mut reply = self.parse_parser_reply_at(inner, original_source, base)?;
                if let Some(value) = reply.value.take() {
                    reply.value = Some(MirValue::Constructor {
                        name: "Some".into(),
                        args: vec![value],
                    });
                    reply
                } else if reply.consumed || reply.committed {
                    reply
                } else {
                    ParserReplyValue::success(
                        MirValue::Constructor {
                            name: "None".into(),
                            args: Vec::new(),
                        },
                        0,
                    )
                }
            }
            ParserValue::Lookahead(inner) => {
                let mut reply = self.parse_parser_reply_at(inner, original_source, base)?;
                reply.consumed = false;
                if reply.is_success() {
                    reply.offset = 0;
                    reply.committed = false;
                }
                reply
            }
            ParserValue::NotFollowedBy(inner) => {
                let reply = self.parse_parser_reply_at(inner, original_source, base)?;
                if reply.is_success() {
                    ParserReplyValue::failure("not followed by parser")
                } else if reply.committed {
                    reply
                } else {
                    ParserReplyValue::success(MirValue::Unit, 0)
                }
            }
            ParserValue::Attempt(inner) => {
                let mut reply = self.parse_parser_reply_at(inner, original_source, base)?;
                if !reply.is_success() && !reply.committed {
                    if reply.consumed {
                        self.record_fallback_backtrack(base)?;
                    }
                    reply.consumed = false;
                }
                reply
            }
            ParserValue::Cut(inner) => {
                let mut reply = self.parse_parser_reply_at(inner, original_source, base)?;
                if !reply.is_success() {
                    reply.committed = true;
                }
                reply
            }
            ParserValue::CutHere => {
                let mut reply = ParserReplyValue::success(MirValue::Unit, 0);
                reply.committed = true;
                reply
            }
            ParserValue::Label { name, parser } => {
                let mut reply = self.parse_parser_reply_at(parser, original_source, base)?;
                if !reply.is_success() {
                    reply.expected = vec![name.clone()];
                    if let Some(diagnostic) = reply.structured_diagnostics.first_mut() {
                        diagnostic.expected = [name.clone().into()].into_iter().collect();
                    }
                }
                reply
            }
            ParserValue::Spanned(inner) => {
                let mut reply = self.parse_parser_reply_at(inner, original_source, base)?;
                if let Some(value) = reply.value.take() {
                    reply.value = Some(MirValue::Tuple(vec![
                        value,
                        mir_parser_span(Some(original_source), base, base + reply.offset),
                    ]));
                }
                reply
            }
            ParserValue::Recover {
                parser,
                until,
                with,
                action,
            } => {
                let failure = self.parse_parser_reply_at(parser, original_source, base)?;
                if failure.is_success()
                    || !self.parser_recovery_profile.collect
                    || (self.fallback_parser_budget.is_none()
                        && self.parser_recovery_profile.max_diagnostics == 0)
                {
                    failure
                } else {
                    if let Some(budget) = &mut self.fallback_parser_budget {
                        if budget.recovered >= budget.limits.max_diagnostics as u64 {
                            return Err(budget.exceeded(
                                "parse.resource.diagnostic_limit",
                                "max_diagnostics",
                                budget.recovered.saturating_add(1),
                                base,
                            ));
                        }
                    }
                    let mut cursor = 0;
                    loop {
                        if let Some(budget) = &mut self.fallback_parser_budget {
                            if cursor > budget.limits.max_recovery_scan {
                                return Err(budget.exceeded(
                                    "parse.resource.recovery_scan_limit",
                                    "max_recovery_scan",
                                    cursor as u64,
                                    base + cursor,
                                ));
                            }
                        }
                        let sync_reply =
                            self.parse_parser_reply_at(until, original_source, base + cursor)?;
                        if sync_reply.is_success() {
                            if sync_reply.offset == 0 {
                                break failure;
                            }
                            let end = cursor + sync_reply.offset;
                            let consumed_sync = &source[cursor..end];
                            let sync = self
                                .parser_recovery_profile
                                .sync_tokens
                                .iter()
                                .find(|token| consumed_sync.starts_with(token.as_str()))
                                .cloned()
                                .or_else(|| Some(consumed_sync.to_owned()));
                            let message = if failure.expected.is_empty() {
                                "parse failed".to_string()
                            } else {
                                failure.expected.join(" or ")
                            };
                            let mut recovered =
                                ParserReplyValue::success(with.as_ref().clone(), end);
                            recovered.consumed = true;
                            recovered.expected = failure.expected;
                            recovered.recovery = Some(ParserRecoveryDiagnostic {
                                message,
                                offset: failure.offset,
                                action: action.clone(),
                                sync,
                            });
                            if let Some(budget) = &mut self.fallback_parser_budget {
                                budget.recovered = budget.recovered.saturating_add(1);
                            }
                            break recovered;
                        }
                        if sync_reply.consumed || sync_reply.committed || cursor == source.len() {
                            break failure;
                        }
                        let Some(ch) = source[cursor..].chars().next() else {
                            break failure;
                        };
                        cursor += ch.len_utf8();
                    }
                }
            }
            ParserValue::SkipMany(inner) => {
                let mut offset = 0;
                let mut committed = false;
                loop {
                    let reply =
                        self.parse_parser_reply_at(inner, original_source, base + offset)?;
                    if reply.value.is_some() {
                        if reply.offset == 0 {
                            break;
                        }
                        offset += reply.offset;
                        committed |= reply.committed;
                    } else if reply.consumed || reply.committed {
                        let mut failure = reply;
                        failure.offset += offset;
                        failure.consumed |= offset > 0;
                        return Ok(failure);
                    } else {
                        break;
                    }
                }
                let mut reply = ParserReplyValue::success(MirValue::Unit, offset);
                reply.committed = committed;
                reply
            }
            ParserValue::Many(inner) => {
                let mut values = Vec::new();
                let mut offset = 0;
                let mut committed = false;
                loop {
                    let reply =
                        self.parse_parser_reply_at(inner, original_source, base + offset)?;
                    if let Some(value) = reply.value {
                        if reply.offset == 0 {
                            break;
                        }
                        values.push(value);
                        offset += reply.offset;
                        committed |= reply.committed;
                    } else if reply.consumed || reply.committed {
                        let mut failure = reply;
                        failure.offset += offset;
                        failure.consumed |= offset > 0;
                        return Ok(failure);
                    } else {
                        break;
                    }
                }
                let mut reply = ParserReplyValue::success(MirValue::Array(values), offset);
                reply.committed = committed;
                reply
            }
            ParserValue::Repeat { parser, min, max } => {
                let mut values = Vec::new();
                let mut offset = 0;
                let mut committed = false;
                while max.is_none_or(|max| values.len() < max as usize) {
                    let reply =
                        self.parse_parser_reply_at(parser, original_source, base + offset)?;
                    if let Some(value) = reply.value {
                        if reply.offset == 0 {
                            return Ok(ParserReplyValue {
                                value: None,
                                offset,
                                consumed: offset > 0,
                                committed,
                                expected: vec!["parse.repeat.empty_success".into()],
                                recovery: None,
                                structured_diagnostics: Vec::new(),
                            });
                        }
                        values.push(value);
                        offset += reply.offset;
                        committed |= reply.committed;
                    } else if reply.consumed || reply.committed {
                        let mut failure = reply;
                        failure.offset += offset;
                        failure.consumed |= offset > 0;
                        return Ok(failure);
                    } else {
                        break;
                    }
                }
                if values.len() < *min as usize {
                    ParserReplyValue {
                        value: None,
                        offset,
                        consumed: offset > 0,
                        committed,
                        expected: vec![format!("at least {min} repetitions")],
                        recovery: None,
                        structured_diagnostics: Vec::new(),
                    }
                } else {
                    let mut reply = ParserReplyValue::success(MirValue::Array(values), offset);
                    reply.committed = committed;
                    reply
                }
            }
            ParserValue::SepBy {
                item,
                separator,
                at_least_one,
            } => {
                let first = self.parse_parser_reply_at(item, original_source, base)?;
                if let Some(value) = first.value {
                    let mut values = vec![value];
                    let mut offset = first.offset;
                    let mut committed = first.committed;
                    loop {
                        let separator_reply =
                            self.parse_parser_reply_at(separator, original_source, base + offset)?;
                        if separator_reply.is_success() {
                            if separator_reply.offset == 0 {
                                break;
                            }
                            let item_offset = offset + separator_reply.offset;
                            let mut item_reply = self.parse_parser_reply_at(
                                item,
                                original_source,
                                base + item_offset,
                            )?;
                            if let Some(value) = item_reply.value {
                                if item_reply.offset == 0 {
                                    break;
                                }
                                values.push(value);
                                offset = item_offset + item_reply.offset;
                                committed |= separator_reply.committed | item_reply.committed;
                            } else {
                                item_reply.offset += item_offset;
                                item_reply.consumed = true;
                                item_reply.committed |= separator_reply.committed | committed;
                                return Ok(item_reply);
                            }
                        } else if separator_reply.consumed || separator_reply.committed {
                            let mut failure = separator_reply;
                            failure.offset += offset;
                            failure.consumed |= offset > 0;
                            failure.committed |= committed;
                            return Ok(failure);
                        } else {
                            break;
                        }
                    }
                    let mut reply = ParserReplyValue::success(MirValue::Array(values), offset);
                    reply.committed = committed;
                    reply
                } else if first.consumed || first.committed || *at_least_one {
                    first
                } else {
                    ParserReplyValue::success(MirValue::Array(Vec::new()), 0)
                }
            }
            ParserValue::Keyword { trailing, text } => {
                if source.starts_with(text) {
                    let mut reply =
                        self.parse_parser_reply_at(trailing, original_source, base + text.len())?;
                    reply.offset += text.len();
                    reply.consumed = true;
                    if reply.is_success() {
                        reply.value = Some(MirValue::Unit);
                    }
                    reply
                } else {
                    ParserReplyValue::failure(text.clone())
                }
            }
            ParserValue::Token { value, trailing } => {
                let left = self.parse_parser_reply_at(value, original_source, base)?;
                let left_recovery = left.recovery.clone();
                if let Some(value) = left.value {
                    let mut right =
                        self.parse_parser_reply_at(trailing, original_source, base + left.offset)?;
                    right.offset += left.offset;
                    right.consumed |= left.consumed;
                    right.committed |= left.committed;
                    if right.is_success() {
                        right.value = Some(MirValue::Tuple(vec![value, MirValue::Unit]));
                    }
                    if right.recovery.is_none() {
                        right.recovery = left_recovery;
                    }
                    right
                } else {
                    left
                }
            }
            ParserValue::Then(left, right) => {
                let left = self.parse_parser_reply_at(left, original_source, base)?;
                let left_recovery = left.recovery.clone();
                if let Some(left_value) = left.value {
                    let mut right =
                        self.parse_parser_reply_at(right, original_source, base + left.offset)?;
                    right.offset += left.offset;
                    right.consumed |= left.consumed;
                    right.committed |= left.committed;
                    if let Some(right_value) = right.value.take() {
                        right.value = Some(MirValue::Tuple(vec![left_value, right_value]));
                    }
                    if right.recovery.is_none() {
                        right.recovery = left_recovery;
                    }
                    right
                } else {
                    left
                }
            }
            ParserValue::Map(inner, mapper) => {
                let mut reply = self.parse_parser_reply_at(inner, original_source, base)?;
                if let Some(value) = reply.value.take() {
                    reply.value = Some(self.call_closure(mapper.clone(), vec![value])?);
                }
                reply
            }
            ParserValue::MapFunction(inner, mapper) => {
                let mut reply = self.parse_parser_reply_at(inner, original_source, base)?;
                if let Some(value) = reply.value.take() {
                    let index = self
                        .program
                        .function_indices
                        .get(mapper)
                        .copied()
                        .ok_or_else(|| {
                            MirDiagnostic::new(
                                "execution.mir.function_unresolved",
                                format!("parser map function is unresolved: {mapper}"),
                            )
                        })?;
                    reply.value = Some(self.call_function(index, vec![value])?);
                }
                reply
            }
            ParserValue::AndThen(inner, mapper) => {
                let left = self.parse_parser_reply_at(inner, original_source, base)?;
                let left_recovery = left.recovery.clone();
                if let Some(value) = left.value {
                    match self.call_closure(mapper.clone(), vec![value])? {
                        MirValue::Parser(next) => {
                            let mut reply = self.parse_parser_reply_at(
                                &next,
                                original_source,
                                base + left.offset,
                            )?;
                            reply.offset += left.offset;
                            reply.consumed |= left.consumed;
                            reply.committed |= left.committed;
                            if reply.recovery.is_none() {
                                reply.recovery = left_recovery;
                            }
                            reply
                        }
                        _ => {
                            return Err(MirDiagnostic::new(
                                "execution.mir.type_contract_missing",
                                "parser and_then closure did not return Parser",
                            ))
                        }
                    }
                } else {
                    left
                }
            }
            ParserValue::AndThenFunction(inner, mapper) => {
                let left = self.parse_parser_reply_at(inner, original_source, base)?;
                let left_recovery = left.recovery.clone();
                if let Some(value) = left.value {
                    let index = self
                        .program
                        .function_indices
                        .get(mapper)
                        .copied()
                        .ok_or_else(|| {
                            MirDiagnostic::new(
                                "execution.mir.function_unresolved",
                                format!("parser and_then function is unresolved: {mapper}"),
                            )
                        })?;
                    match self.call_function(index, vec![value])? {
                        MirValue::Parser(next) => {
                            let mut reply = self.parse_parser_reply_at(
                                &next,
                                original_source,
                                base + left.offset,
                            )?;
                            reply.offset += left.offset;
                            reply.consumed |= left.consumed;
                            reply.committed |= left.committed;
                            if reply.recovery.is_none() {
                                reply.recovery = left_recovery;
                            }
                            reply
                        }
                        _ => {
                            return Err(MirDiagnostic::new(
                                "execution.mir.type_contract_missing",
                                "parser and_then function did not return Parser",
                            ))
                        }
                    }
                } else {
                    left
                }
            }
            ParserValue::Symbol { trailing, text } => {
                if source.starts_with(text) {
                    let mut reply =
                        self.parse_parser_reply_at(trailing, original_source, base + text.len())?;
                    reply.offset += text.len();
                    reply.consumed = true;
                    if reply.is_success() {
                        reply.value = Some(MirValue::Unit);
                    }
                    reply
                } else {
                    ParserReplyValue::failure(text.clone())
                }
            }
            ParserValue::SkipL(left, right) => {
                let left = self.parse_parser_reply_at(left, original_source, base)?;
                let left_recovery = left.recovery.clone();
                if left.is_success() {
                    let mut right =
                        self.parse_parser_reply_at(right, original_source, base + left.offset)?;
                    right.offset += left.offset;
                    right.consumed |= left.consumed;
                    right.committed |= left.committed;
                    if right.recovery.is_none() {
                        right.recovery = left_recovery;
                    }
                    right
                } else {
                    left
                }
            }
            ParserValue::SkipR(left, right) => {
                let left = self.parse_parser_reply_at(left, original_source, base)?;
                let left_recovery = left.recovery.clone();
                if let Some(value) = left.value {
                    let mut right =
                        self.parse_parser_reply_at(right, original_source, base + left.offset)?;
                    right.offset += left.offset;
                    right.consumed |= left.consumed;
                    right.committed |= left.committed;
                    if right.is_success() {
                        right.value = Some(value);
                    }
                    if right.recovery.is_none() {
                        right.recovery = left_recovery;
                    }
                    right
                } else {
                    left
                }
            }
        };
        Ok(parsed)
    }

    fn attach_stack(&self, diagnostic: &mut MirDiagnostic) {
        if diagnostic.stack.is_empty() {
            diagnostic.stack = self.stack().into_boxed_slice();
        }
    }
}
