use reml_contracts::execution::ExecutionProfileId;
use reml_interpreter::{
    debug_session_with_history, BreakpointSnapshot, DebugHistoryEntry, DebugHistoryRecord,
    DebugOptions, DebugResumeAction, DebugStepMode, DebugStopEvent, HostMode, InterpreterOptions,
    MirValue, ReadOnlyCondition, ResourceBudget, ReverseDebugStep, SourceBreakpoint,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[derive(Clone)]
struct Launch {
    program: String,
    args: Vec<String>,
    stop_on_entry: bool,
    profile: ExecutionProfileId,
    capabilities: BTreeSet<String>,
    budget: ResourceBudget,
    deterministic_seed: u64,
    trace: bool,
    max_trace_events: usize,
}

impl Default for Launch {
    fn default() -> Self {
        Self {
            program: String::new(),
            args: Vec::new(),
            stop_on_entry: false,
            profile: ExecutionProfileId::Debug,
            capabilities: BTreeSet::new(),
            budget: ResourceBudget::default(),
            deterministic_seed: 0,
            trace: true,
            max_trace_events: 10_000,
        }
    }
}

struct Adapter {
    launch: Launch,
    breakpoints: Vec<SourceBreakpoint>,
    controller: Option<reml_interpreter::DebugController>,
    latest: Arc<Mutex<Option<DebugStopEvent>>>,
    historical: Option<DebugHistoryRecord>,
    output: Arc<Mutex<io::Stdout>>,
    next_seq: Arc<Mutex<u64>>,
}

pub(super) fn run_stdio() {
    let output = Arc::new(Mutex::new(io::stdout()));
    let next_seq = Arc::new(Mutex::new(1));
    let mut adapter = Adapter {
        launch: Launch::default(),
        breakpoints: Vec::new(),
        controller: None,
        latest: Arc::new(Mutex::new(None)),
        historical: None,
        output,
        next_seq,
    };
    let stdin = io::stdin();
    let mut reader = io::BufReader::new(stdin.lock());
    while let Ok(Some(request)) = read_message(&mut reader) {
        adapter.handle(request);
    }
    if let Some(controller) = &adapter.controller {
        controller.resume(DebugResumeAction::Terminate);
    }
}

impl Adapter {
    fn handle(&mut self, request: Value) {
        let request_seq = request.get("seq").and_then(Value::as_u64).unwrap_or(0);
        let command = request.get("command").and_then(Value::as_str).unwrap_or("");
        let arguments = request
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let result = self.dispatch(command, &arguments);
        let history_step = command == "stepBack" && result.is_ok()
            || result
                .as_ref()
                .is_ok_and(|body| body["remlHistoricalStep"] == true);
        match result {
            Ok(body) => self.respond(request_seq, command, true, None, body),
            Err(message) => self.respond(request_seq, command, false, Some(message), json!({})),
        }
        if command == "initialize" {
            self.event("initialized", json!({}));
        }
        if history_step {
            self.event("stopped", json!({"reason":"step","threadId":1,"allThreadsStopped":true,"remlHistorical":true}));
        }
    }

    fn dispatch(&mut self, command: &str, args: &Value) -> Result<Value, String> {
        match command {
            "initialize" => Ok(json!({
                "supportsConfigurationDoneRequest": true,
                "supportsEvaluateForHovers": true,
                "supportsConditionalBreakpoints": true,
                "supportsTerminateRequest": true,
                "supportsStepBack": true
            })),
            "launch" => {
                let profile = match args
                    .get("profile")
                    .and_then(Value::as_str)
                    .unwrap_or("debug")
                {
                    "normal" => ExecutionProfileId::Normal,
                    "deterministic" => ExecutionProfileId::Deterministic,
                    "debug" => ExecutionProfileId::Debug,
                    "const" => ExecutionProfileId::Const,
                    value => return Err(format!("unsupported execution profile: {value}")),
                };
                let capabilities: BTreeSet<String> = args
                    .get("capabilities")
                    .and_then(Value::as_array)
                    .map(|values| {
                        values
                            .iter()
                            .filter_map(Value::as_str)
                            .map(str::to_owned)
                            .collect()
                    })
                    .unwrap_or_default();
                if profile == ExecutionProfileId::Const && !capabilities.is_empty() {
                    return Err("const profile cannot grant effect capabilities".into());
                }
                let engine_options = args
                    .get("engineOptions")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let mut budget = ResourceBudget::default();
                budget.max_steps = engine_options
                    .get("maxSteps")
                    .and_then(Value::as_u64)
                    .unwrap_or(budget.max_steps);
                budget.max_call_depth = engine_options
                    .get("maxCallDepth")
                    .and_then(Value::as_u64)
                    .and_then(|value| usize::try_from(value).ok())
                    .unwrap_or(budget.max_call_depth);
                budget.max_allocation_bytes = engine_options
                    .get("maxAllocationBytes")
                    .and_then(Value::as_u64)
                    .unwrap_or(budget.max_allocation_bytes);
                budget.wall_time = Duration::from_millis(
                    args.get("timeoutMs")
                        .and_then(Value::as_u64)
                        .unwrap_or(30_000),
                );
                self.launch = Launch {
                    program: string_field(args, "program")?,
                    args: args
                        .get("args")
                        .and_then(Value::as_array)
                        .map(|values| {
                            values
                                .iter()
                                .filter_map(Value::as_str)
                                .map(str::to_owned)
                                .collect()
                        })
                        .unwrap_or_default(),
                    stop_on_entry: args
                        .get("stopOnEntry")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    profile,
                    capabilities,
                    budget,
                    deterministic_seed: engine_options
                        .get("deterministicSeed")
                        .and_then(Value::as_u64)
                        .unwrap_or(0),
                    trace: engine_options
                        .get("trace")
                        .and_then(Value::as_bool)
                        .unwrap_or(true),
                    max_trace_events: engine_options
                        .get("maxTraceEvents")
                        .and_then(Value::as_u64)
                        .and_then(|value| usize::try_from(value).ok())
                        .unwrap_or(10_000),
                };
                Ok(json!({}))
            }
            "setBreakpoints" => {
                let path = args
                    .pointer("/source/path")
                    .and_then(Value::as_str)
                    .ok_or("source.path is required")?;
                self.breakpoints.retain(|item| item.path != path);
                let requested = args
                    .get("breakpoints")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let mut response = Vec::new();
                for (index, item) in requested.iter().enumerate() {
                    let line =
                        item.get("line")
                            .and_then(Value::as_u64)
                            .ok_or("breakpoint line is required")? as u32;
                    self.breakpoints.push(SourceBreakpoint {
                        path: path.into(),
                        line,
                        condition: item
                            .get("condition")
                            .and_then(Value::as_str)
                            .map(parse_condition)
                            .transpose()?,
                    });
                    response.push(
                        json!({"id":index + 1,"verified":true,"line":line,"source":{"path":path}}),
                    );
                }
                Ok(json!({"breakpoints":response}))
            }
            "configurationDone" => {
                self.start_worker()?;
                Ok(json!({}))
            }
            "threads" => Ok(json!({"threads":[{"id":1,"name":"Reml MIR main"}]})),
            "stackTrace" => {
                let snapshot = self.snapshot()?;
                let frames: Vec<_> = snapshot.stack.iter().enumerate().map(|(index, frame)| {
                    let source = if index == 0 { snapshot.source.as_ref().map(|source| json!({"path":source.path,"name":Path::new(&source.path).file_name().and_then(|v| v.to_str()).unwrap_or(&source.path)})) } else { None };
                    json!({"id":index + 1,"name":frame.function,"source":source,"line":if index == 0 { snapshot.source.as_ref().map(|v| v.line).unwrap_or(1) } else { 1 },"column":if index == 0 { snapshot.source.as_ref().map(|v| v.column).unwrap_or(1) } else { 1 }})
                }).collect();
                Ok(json!({"stackFrames":frames,"totalFrames":frames.len()}))
            }
            "scopes" => {
                Ok(json!({"scopes":[{"name":"Locals","variablesReference":1,"expensive":false}]}))
            }
            "variables" => {
                let snapshot = self.snapshot()?;
                let reference = args
                    .get("variablesReference")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let locals = variable_children(&snapshot.locals, reference)?;
                Ok(
                    json!({"variables":locals.iter().enumerate().map(|(index, local)| json!({
                    "name":local.name,
                    "value":local.value,
                    "type":"MIR value",
                    "variablesReference":if local.children.is_empty() { 0 } else { reference.saturating_mul(1000).saturating_add(index as u64 + 1) }
                })).collect::<Vec<_>>() }),
                )
            }
            "evaluate" => {
                let expression = string_field(args, "expression")?;
                let snapshot = self.snapshot()?;
                let local = snapshot
                    .locals
                    .iter()
                    .find(|item| item.name == expression)
                    .ok_or_else(|| {
                        format!("read-only evaluation supports local names only: {expression}")
                    })?;
                Ok(json!({"result":local.value,"type":"MIR value","variablesReference":0}))
            }
            "continue" => self.resume(DebugResumeAction::Continue),
            "next" => self.step_forward(DebugResumeAction::StepOver),
            "stepIn" => self.step_forward(DebugResumeAction::StepInto),
            "stepOut" => self.step_forward(DebugResumeAction::StepOut),
            "stepBack" => self.step_back(),
            "remlHistory" => {
                let controller = self
                    .controller
                    .as_ref()
                    .ok_or("デバッグセッションがありません")?;
                let first = args["firstSequence"].as_u64().unwrap_or_default();
                let count = args["count"].as_u64().unwrap_or(100).min(256) as usize;
                Ok(json!({"records":controller.history(first, count)}))
            }
            "pause" => {
                self.controller
                    .as_ref()
                    .ok_or("debug session is not running")?
                    .request_pause();
                Ok(json!({}))
            }
            "disconnect" | "terminate" => self.resume(DebugResumeAction::Terminate),
            other => Err(format!("unsupported DAP request: {other}")),
        }
    }

    fn start_worker(&mut self) -> Result<(), String> {
        if self.controller.is_some() {
            return Err("debug session is already running".into());
        }
        let (bytes, mir_path) = compile_source_to_mir(&self.launch.program)?;
        self.event(
            "remlArtifacts",
            json!({"mirPath":mir_path.to_string_lossy()}),
        );
        let program = reml_execution::mir_run::load_native_mir_program(&bytes)
            .map_err(|error| String::from(error.message))?;
        let limit = if self.launch.trace {
            self.launch.max_trace_events
        } else {
            0
        };
        let (controller, stops) = debug_session_with_history(limit);
        self.controller = Some(controller.clone());
        let latest = Arc::clone(&self.latest);
        let output = Arc::clone(&self.output);
        let next_seq = Arc::clone(&self.next_seq);
        let trace_directory = tempfile::Builder::new()
            .prefix("reml-mir-dap-trace-")
            .tempdir()
            .map_err(|error| error.to_string())?
            .keep();
        let trace_path = trace_directory.join("trace.json");
        thread::spawn(move || {
            while let Ok(stop) = stops.recv() {
                let reason = format!("{:?}", stop.reason).to_lowercase();
                if let Ok(mut slot) = latest.lock() {
                    *slot = Some(stop);
                }
                send_event(
                    &output,
                    &next_seq,
                    "stopped",
                    json!({"reason":reason,"threadId":1,"allThreadsStopped":true}),
                );
            }
        });
        let breakpoints = self.breakpoints.clone();
        let launch = self.launch.clone();
        let output = Arc::clone(&self.output);
        let next_seq = Arc::clone(&self.next_seq);
        thread::spawn(move || {
            let arity = program.entry_arity("main");
            let program_args = if arity == Some(1) {
                vec![MirValue::Array(
                    launch.args.iter().cloned().map(MirValue::String).collect(),
                )]
            } else {
                Vec::new()
            };
            let host = match launch.profile {
                ExecutionProfileId::Deterministic => {
                    HostMode::deterministic(launch.deterministic_seed)
                }
                ExecutionProfileId::Const => HostMode::Deny,
                ExecutionProfileId::Normal | ExecutionProfileId::Debug => HostMode::Normal {
                    environment: BTreeMap::new(),
                },
            };
            let outcome = program.run(
                "main",
                program_args,
                InterpreterOptions {
                    profile: launch.profile,
                    capabilities: launch.capabilities,
                    budget: launch.budget,
                    debug: DebugOptions {
                        source_breakpoints: breakpoints,
                        step_mode: if launch.stop_on_entry {
                            DebugStepMode::Into
                        } else {
                            DebugStepMode::Continue
                        },
                        controller: Some(controller),
                        trace: launch.trace,
                        max_trace_events: launch.max_trace_events,
                        ..DebugOptions::default()
                    },
                    host,
                    ..InterpreterOptions::default()
                },
            );
            if !outcome.stdout.is_empty() {
                send_event(
                    &output,
                    &next_seq,
                    "output",
                    json!({"category":"stdout","output":outcome.stdout}),
                );
            }
            if !outcome.stderr.is_empty() {
                send_event(
                    &output,
                    &next_seq,
                    "output",
                    json!({"category":"stderr","output":outcome.stderr}),
                );
            }
            if launch.trace {
                if let Ok(encoded) = serde_json::to_vec_pretty(&outcome.trace) {
                    if std::fs::write(&trace_path, encoded).is_ok() {
                        send_event(
                            &output,
                            &next_seq,
                            "remlArtifacts",
                            json!({"mirPath":mir_path.to_string_lossy(),"tracePath":trace_path.to_string_lossy()}),
                        );
                    }
                }
            }
            let exit = outcome.exit_status.unwrap_or_else(|| {
                if outcome.diagnostic.is_some() {
                    1
                } else {
                    0
                }
            });
            send_event(&output, &next_seq, "exited", json!({"exitCode":exit}));
            send_event(&output, &next_seq, "terminated", json!({}));
        });
        Ok(())
    }

    fn resume(&mut self, action: DebugResumeAction) -> Result<Value, String> {
        let controller = self
            .controller
            .as_ref()
            .ok_or("デバッグセッションがありません")?;
        let mut latest = self.latest.lock().map_err(|_| "停止状態を取得できません")?;
        if latest.take().is_none() && action != DebugResumeAction::Terminate {
            return Err("プログラムが停止していません".into());
        }
        self.historical = None;
        controller.resume(action);
        Ok(json!({"allThreadsContinued":true}))
    }

    fn step_back(&mut self) -> Result<Value, String> {
        let controller = self
            .controller
            .as_ref()
            .ok_or("デバッグセッションがありません")?;
        let latest = self.latest.lock().map_err(|_| "停止状態を取得できません")?;
        let stopped = latest.as_ref().ok_or("プログラムが停止していません")?;
        let sequence = self
            .historical
            .as_ref()
            .map(|record| record.sequence)
            .or(stopped.history_sequence)
            .ok_or("逆方向に表示できる履歴がありません")?;
        match controller.reverse_step(sequence) {
            ReverseDebugStep::Checkpoint(record) => {
                let sequence = record.sequence;
                self.historical = Some(record);
                Ok(json!({"historySequence":sequence}))
            }
            ReverseDebugStep::ExternalEffect {
                operation,
                target: Some(target),
            } => Err(format!(
                "外部効果の境界で停止しました。{operation} の対象は {target} です"
            )),
            ReverseDebugStep::ExternalEffect {
                operation,
                target: None,
            } => Err(format!(
                "外部効果の境界で停止しました。操作は {operation} です"
            )),
            ReverseDebugStep::Unavailable => Err("逆方向に表示できる履歴がありません".into()),
        }
    }

    fn step_forward(&mut self, action: DebugResumeAction) -> Result<Value, String> {
        let Some(DebugHistoryRecord {
            sequence,
            entry: DebugHistoryEntry::Checkpoint { snapshot },
        }) = &self.historical
        else {
            return self.resume(action);
        };
        let controller = self
            .controller
            .as_ref()
            .ok_or("デバッグセッションがありません")?;
        let latest = self.latest.lock().map_err(|_| "停止状態を取得できません")?;
        let stopped = latest.as_ref().ok_or("プログラムが停止していません")?;
        let last = stopped
            .history_sequence
            .ok_or("実行位置の履歴がありません")?;
        let mut sequence = *sequence;
        let depth = snapshot.stack.len();
        let mut selected = None;
        while sequence < last {
            let Some(record) = controller.history(sequence + 1, 1).into_iter().next() else {
                break;
            };
            sequence = record.sequence;
            if let DebugHistoryEntry::Checkpoint { snapshot } = &record.entry {
                let candidate = snapshot.stack.len();
                if sequence == last
                    || match action {
                        DebugResumeAction::StepOver => candidate <= depth,
                        DebugResumeAction::StepOut => candidate < depth,
                        _ => true,
                    }
                {
                    selected = Some(record);
                    break;
                }
            }
        }
        let record = selected.ok_or("次の履歴を復元できません")?;
        let sequence = record.sequence;
        self.historical = (sequence < last).then_some(record);
        Ok(json!({"historySequence":sequence,"remlHistoricalStep":true}))
    }

    fn snapshot(&self) -> Result<BreakpointSnapshot, String> {
        if let Some(DebugHistoryRecord {
            entry: DebugHistoryEntry::Checkpoint { snapshot },
            ..
        }) = &self.historical
        {
            return Ok(snapshot.clone());
        }
        self.latest
            .lock()
            .map_err(|_| "debug snapshot lock poisoned".to_string())?
            .as_ref()
            .map(|stop| stop.snapshot.clone())
            .ok_or_else(|| "program is not stopped".into())
    }

    fn respond(
        &self,
        request_seq: u64,
        command: &str,
        success: bool,
        message: Option<String>,
        body: Value,
    ) {
        write_message(
            &self.output,
            json!({"seq":next_sequence(&self.next_seq),"type":"response","request_seq":request_seq,"success":success,"command":command,"message":message,"body":body}),
        );
    }

    fn event(&self, event: &str, body: Value) {
        send_event(&self.output, &self.next_seq, event, body);
    }
}

fn compile_source_to_mir(source: &str) -> Result<(Vec<u8>, PathBuf), String> {
    if source.ends_with(".mir.json") {
        let path = PathBuf::from(source);
        return std::fs::read(&path)
            .map(|bytes| (bytes, path))
            .map_err(|error| error.to_string());
    }
    let directory = tempfile::Builder::new()
        .prefix("reml-mir-dap-")
        .tempdir()
        .map_err(|error| error.to_string())?;
    let directory = directory.keep();
    let output = directory.join("module.mir.json");
    let frontend = reml_execution::mir_run::MirToolchain::discover().frontend;
    let result = Command::new(&frontend)
        .args([
            "--output",
            "json",
            "--emit-mir",
            &output.to_string_lossy(),
            source,
        ])
        .output()
        .map_err(|error| format!("frontend unavailable: {error}"))?;
    if !result.status.success() {
        return Err(format!(
            "frontend rejected source: {}",
            String::from_utf8_lossy(&result.stderr)
        ));
    }
    std::fs::read(&output)
        .map(|bytes| (bytes, output))
        .map_err(|error| error.to_string())
}

fn read_message(reader: &mut impl BufRead) -> io::Result<Option<Value>> {
    let mut content_length = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some(value) = trimmed.strip_prefix("Content-Length:") {
            content_length = value.trim().parse::<usize>().ok();
        }
    }
    let length = content_length
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Content-Length is required"))?;
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    serde_json::from_slice(&body)
        .map(Some)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

fn write_message(output: &Arc<Mutex<io::Stdout>>, value: Value) {
    let payload = value.to_string();
    if let Ok(mut writer) = output.lock() {
        let _ = write!(
            writer,
            "Content-Length: {}\r\n\r\n{}",
            payload.len(),
            payload
        );
        let _ = writer.flush();
    }
}

fn send_event(
    output: &Arc<Mutex<io::Stdout>>,
    next_seq: &Arc<Mutex<u64>>,
    event: &str,
    body: Value,
) {
    write_message(
        output,
        json!({"seq":next_sequence(next_seq),"type":"event","event":event,"body":body}),
    );
}

fn next_sequence(sequence: &Arc<Mutex<u64>>) -> u64 {
    sequence
        .lock()
        .map(|mut value| {
            let current = *value;
            *value += 1;
            current
        })
        .unwrap_or(0)
}

fn string_field(value: &Value, field: &str) -> Result<String, String> {
    value
        .get(field)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("{field} is required"))
}

fn parse_condition(source: &str) -> Result<ReadOnlyCondition, String> {
    let (local, equals) = source
        .split_once("==")
        .ok_or("conditional breakpoint must use the read-only form `local == value`")?;
    let local = local.trim();
    if local.is_empty()
        || !local
            .chars()
            .all(|character| character == '_' || character.is_alphanumeric())
    {
        return Err("conditional breakpoint local name is invalid".into());
    }
    let equals = equals.trim();
    if equals.is_empty() || equals.contains('=') {
        return Err("conditional breakpoint value is invalid".into());
    }
    Ok(ReadOnlyCondition {
        local: local.into(),
        equals: equals
            .strip_prefix('"')
            .and_then(|value| value.strip_suffix('"'))
            .unwrap_or(equals)
            .into(),
    })
}

fn variable_children(
    locals: &[reml_interpreter::LocalSnapshot],
    reference: u64,
) -> Result<&[reml_interpreter::LocalSnapshot], String> {
    if reference == 1 {
        return Ok(locals);
    }
    let mut encoded = reference;
    let mut path = Vec::new();
    while encoded > 1 {
        let digit = encoded % 1000;
        if digit == 0 {
            return Err("invalid variablesReference".into());
        }
        path.push((digit - 1) as usize);
        encoded /= 1000;
    }
    if encoded != 1 {
        return Err("invalid variablesReference".into());
    }
    path.reverse();
    let mut values = locals;
    for index in path {
        values = &values
            .get(index)
            .ok_or("variablesReference is out of range")?
            .children;
    }
    Ok(values)
}
