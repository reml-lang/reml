use crate::value::type_bindings::TypeBindings;
use crate::*;

pub(crate) struct Frame {
    pub(crate) function: usize,
    pub(crate) locals: BTreeMap<String, Slot>,
    pub(crate) current_expr: Option<usize>,
    pub(crate) resumption: Option<Resumption>,
    pub(crate) types: TypeBindings,
}

#[derive(Clone)]
pub(crate) struct ActiveEffectHandler {
    pub(crate) id: u64,
    pub(crate) function: usize,
    pub(crate) handler: reml_mir::MirHandlerDecl,
    pub(crate) locals: BTreeMap<String, Slot>,
    pub(crate) types: TypeBindings,
}

#[derive(Clone)]
pub(crate) struct Resumption {
    pub(crate) handler: ActiveEffectHandler,
    pub(crate) continuation: Rc<RefCell<Option<Suspension>>>,
}

pub(crate) struct MirParseStreamSession {
    pub(crate) session: PlanStreamSession<'static>,
    pub(crate) closures: BTreeMap<String, ClosureValue>,
    pub(crate) byte_input: bool,
}

pub(crate) struct MirParseStreamV2Session {
    pub(crate) session: PlanStreamV2Session<'static>,
    pub(crate) closures: BTreeMap<String, ClosureValue>,
    pub(crate) byte_input: bool,
}

pub(crate) enum MirParseStream {
    V1(MirParseStreamSession),
    V2(MirParseStreamV2Session),
}

pub(crate) struct ParserDoBindState {
    pub(crate) source: String,
    pub(crate) base: usize,
    pub(crate) offset: usize,
    pub(crate) failure: Option<ParserReplyValue>,
}

#[derive(Clone, Copy)]
pub(crate) enum MirStreamPolicy {
    Block,
    DropNewest,
    DropOldest,
}

pub(crate) struct MirStreamState {
    pub(crate) source: VecDeque<MirValue>,
    pub(crate) buffer: VecDeque<MirValue>,
    pub(crate) policy: MirStreamPolicy,
    pub(crate) dropped: usize,
    pub(crate) max_buffered: usize,
    pub(crate) closed: bool,
    pub(crate) memory_limit_bytes: Result<Option<u64>, reml_contracts::resource_limits::ResourceLimitError>,
}

pub(crate) struct MirChannelState {
    pub(crate) capacity: usize,
    pub(crate) queue: VecDeque<MirValue>,
    pub(crate) closed: bool,
}

pub(crate) struct MirActorState {
    pub(crate) state: MirValue,
    pub(crate) handler: MirValue,
    pub(crate) stopped: bool,
    pub(crate) replies: Vec<std::rc::Weak<ActorReply>>,
}

pub(crate) enum Flow {
    Continue(MirValue),
    Loop(reml_mir::MirLoopAction),
    BreakValue(MirValue),
    Return(MirValue),
    Propagate(MirValue),
    EffectAbort { handler_id: u64, value: MirValue },
    Escape { handler_id: u64, control: Box<ControlTransfer> },
    Suspended(Suspension),
    Panic(MirDiagnostic),
}

pub(crate) type Evaluation = Result<Flow, MirDiagnostic>;
type ResumeAction = Box<dyn FnOnce(&mut Machine<'_>, Evaluation) -> Evaluation>;

#[derive(Clone)]
pub(crate) enum SuspensionRequest {
    Yield(MirValue),
    Schedule,
    Timer(i128),
    ClockWait { deadline: i128, cancellation: Rc<Cell<bool>> },
    Join(u64),
    Race { tasks: Vec<u64>, cancellation: Rc<Cell<bool>> },
    ChannelReceive { receiver: Rc<ChannelEndpoint>, cancellation: Rc<Cell<bool>>, started: i128 },
    ActorReply(Rc<ActorReply>),
    ScopeJoin { scope: u64, deadline: Option<i128> },
    /// 言語の `scope` のタスクがすべて終わるのを待つ。
    ScopeFinish(u64),
    /// `race` の最初の枝が終わるのを待つ。
    RaceWinner(u64),
    Sync { request: crate::value::sync::SyncRequest, deadline: Option<i128> },
    Effect {
        handler_id: u64,
        operation: usize,
        function: usize,
        expression: usize,
        argument: MirValue,
    },
}

#[derive(Clone)]
pub(crate) struct Suspension {
    pub(crate) request: SuspensionRequest,
    continuation: Rc<RefCell<Option<ResumeAction>>>,
    /// 待機を囲む後始末の数。タスクが取り消されても、後始末の待機は最後まで待つ。
    pub(crate) cleanup_depth: usize,
}

impl Suspension {
    pub(crate) fn new(request: SuspensionRequest) -> Self {
        Self {
            request,
            continuation: Rc::new(RefCell::new(Some(Box::new(|_, input| input)))),
            cleanup_depth: 0,
        }
    }

    pub(crate) fn during_cleanup(mut self) -> Self {
        self.cleanup_depth += 1;
        self
    }

    pub(crate) fn wrap(
        self,
        wrap: impl FnOnce(&mut Machine<'_>, ResumeAction, Evaluation) -> Evaluation + 'static,
    ) -> Self {
        let inner = self
            .continuation
            .take()
            .expect("中断中の継続には再開処理がある");
        self.continuation
            .replace(Some(Box::new(move |machine, input| {
                wrap(machine, inner, input)
            })));
        self
    }

    pub(crate) fn resume(self, machine: &mut Machine<'_>, input: Evaluation) -> Evaluation {
        let continuation = self.continuation.take().ok_or_else(|| {
            MirDiagnostic::new(
                "effects.handler.invalid_resume",
                "継続は既に再開されています",
            )
        })?;
        continuation(machine, input)
    }
}

impl std::fmt::Debug for Suspension {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Suspension").finish_non_exhaustive()
    }
}

impl PartialEq for Suspension {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.continuation, &other.continuation)
    }
}

pub(crate) struct Machine<'a> {
    pub(crate) program: &'a ExecutableMirProgram,
    pub(crate) options: InterpreterOptions,
    pub(crate) profiler: Option<ProfileRecorder>,
    pub(crate) frames: Vec<Frame>,
    pub(crate) globals: BTreeMap<String, Slot>,
    pub(crate) initializing_module_bindings: HashSet<String>,
    pub(crate) usage: ResourceUsage,
    pub(crate) operation_events: Vec<MirOperationEvent>,
    pub(crate) emitted_diagnostics: Vec<JsonValue>,
    pub(crate) resource_audit: Vec<JsonValue>,
    pub(crate) assertions: Vec<MirAssertionEvent>,
    pub(crate) advanced_test_events: Vec<JsonValue>,
    pub(crate) generated_test_groups: [usize; 2],
    pub(crate) report_child_cases: bool,
    pub(crate) on_child_test_start: Option<&'a mut dyn FnMut(&str)>,
    pub(crate) started: Instant,
    pub(crate) trace: Vec<TraceEvent>,
    pub(crate) breakpoints: Vec<BreakpointSnapshot>,
    pub(crate) stdout: Vec<u8>,
    pub(crate) stderr: Vec<u8>,
    pub(crate) stdout_failed: bool,
    pub(crate) closure_generation: u64,
    /// 実行中の後始末の入れ子の数。
    pub(crate) cleanup_depth: usize,
    pub(crate) cleanup_started: Option<Instant>,
    pub(crate) cleanup_exhausted: bool,
    pub(crate) effect_handlers: Vec<ActiveEffectHandler>,
    pub(crate) next_effect_handler_id: u64,
    pub(crate) source_generator_depth: usize,
    pub(crate) next_diagnostic_builder_id: u64,
    pub(crate) next_parse_do_bind_id: u64,
    pub(crate) parse_do_bind_states: HashMap<u64, ParserDoBindState>,
    pub(crate) finished_diagnostic_builders: HashSet<u64>,
    pub(crate) next_io_handle_id: u64,
    pub(crate) active_io_handles: HashMap<u64, crate::eval::scoped_io::ScopedIoHandle>,
    pub(crate) dropped_io_handles: Rc<RefCell<Vec<u64>>>,
    pub(crate) scoped_effect_io_handles: HashMap<u64, MirValue>,
    pub(crate) next_task_id: u64,
    pub(crate) pending_tasks: HashMap<u64, MirValue>,
    pub(crate) scheduler: crate::eval::scheduler::Scheduler,
    pub(crate) structured: crate::eval::structured::StructuredScopes,
    pub(crate) cancelled_tasks: HashMap<u64, Option<String>>,
    pub(crate) joined_task_ids: HashSet<u64>,
    pub(crate) next_task_scope_id: u64,
    pub(crate) task_scopes: HashMap<u64, Vec<u64>>,
    pub(crate) task_scope_tokens: HashMap<u64, Rc<Cell<bool>>>,
    pub(crate) next_stream_id: u64,
    pub(crate) streams: HashMap<u64, MirStreamState>,
    pub(crate) next_channel_id: u64,
    pub(crate) channel_owners: Vec<std::rc::Weak<crate::value::channel::Channel>>,
    pub(crate) channels: HashMap<u64, MirChannelState>,
    pub(crate) next_actor_system_id: u64,
    pub(crate) actor_systems: HashSet<u64>,
    pub(crate) next_actor_id: u64,
    pub(crate) actors: HashMap<u64, MirActorState>,
    pub(crate) next_actor_context_id: u64,
    pub(crate) actor_contexts: HashMap<u64, u64>,
    pub(crate) parser_recovery_profile: ParserRecoveryProfile,
    pub(crate) fallback_parser_budget: Option<crate::eval::FallbackParserBudget>,
    pub(crate) next_execution_graph_builder_id: u64,
    pub(crate) execution_graph_builders: HashMap<u64, ExecutionGraphBuilder>,
    pub(crate) dynamic_execution_graphs: HashMap<String, ValidatedExecutionGraph>,
}
