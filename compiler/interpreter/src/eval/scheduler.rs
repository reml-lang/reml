//! MIRの継続を使い、タスクを待機点で交互に実行する。
use super::*;

#[derive(Default)]
pub(crate) struct Scheduler {
    pub(super) enabled: bool,
    current: Option<u64>,
    current_scope: Option<u64>,
    sites: HashMap<u64, TaskSite>,
    waiting: HashMap<u64, Suspension>,
    /// 後始末の中で待っているタスクと、その入れ子の数。
    cleanup_waits: HashMap<u64, usize>,
    results: HashMap<u64, Result<MirValue, MirDiagnostic>>,
    group_cancellations: HashSet<u64>,
    last_polled: u64,
}

struct TaskSite {
    function: usize,
    expression: usize,
    scope: Option<u64>,
    discard_result: bool,
    /// 言語の `scope` の子なら、その `scope` と役割。
    structure: Option<(u64, structured::TaskRole)>,
}

enum RaceObservation {
    Pending,
    Completed(u64),
    Invalid,
    Cancelled,
}

#[derive(Clone, Copy)]
enum RaceOutput {
    Task,
    Probe,
    TaskIndex,
}

struct FirstSuccess {
    remaining: Vec<u64>,
    input_positions: HashMap<u64, usize>,
    failures: BTreeMap<usize, MirValue>,
    cancellation: Rc<Cell<bool>>,
}

impl SuspensionRequest {
    fn deadline(&self) -> Option<i128> {
        match self {
            Self::Timer(target) | Self::ClockWait { deadline: target, .. } => Some(*target),
            Self::ActorReply(reply) => Some(reply.deadline),
            Self::ScopeJoin { deadline, .. } | Self::Sync { deadline, .. } => *deadline,
            _ => None,
        }
    }

    fn is_scheduler_request(&self) -> bool {
        matches!(
            self,
            Self::Schedule
                | Self::Timer(_)
                | Self::ClockWait { .. }
                | Self::Join(_)
                | Self::Race { .. }
                | Self::ChannelReceive { .. }
                | Self::ActorReply(_)
                | Self::ScopeJoin { .. }
                | Self::ScopeFinish(_)
                | Self::RaceWinner(_)
                | Self::Sync { .. }
        )
    }
}

impl Machine<'_> {
    pub(super) fn admit_task(
        &mut self,
        function: usize,
        expression: usize,
        work: MirValue,
        scope: Option<u64>,
    ) -> u64 {
        self.next_task_id = self.next_task_id.saturating_add(1);
        let id = self.next_task_id;
        self.pending_tasks.insert(id, work);
        let scope = scope.or(self.scheduler.current_scope);
        if let Some(tasks) = scope.and_then(|scope| self.task_scopes.get_mut(&scope)) {
            tasks.push(id);
        }
        if self.scheduler.enabled {
            self.scheduler.sites.insert(
                id,
                TaskSite {
                    function,
                    expression,
                    scope,
                    discard_result: false,
                    structure: None,
                },
            );
        }
        id
    }

    pub(super) fn admit_structured_task(
        &mut self,
        function: usize,
        expression: usize,
        work: MirValue,
        structure: (u64, structured::TaskRole),
    ) -> u64 {
        self.next_task_id = self.next_task_id.saturating_add(1);
        let id = self.next_task_id;
        self.pending_tasks.insert(id, work);
        self.scheduler.sites.insert(
            id,
            TaskSite {
                function,
                expression,
                scope: None,
                discard_result: false,
                structure: Some(structure),
            },
        );
        id
    }

    pub(super) fn running_task(&self) -> Option<u64> {
        self.scheduler.current
    }

    pub(super) fn task_is_known(&self, id: u64) -> bool {
        self.scheduler.sites.contains_key(&id)
    }

    pub(super) fn admit_actor_handler(
        &mut self,
        function: usize,
        expression: usize,
        work: MirValue,
    ) {
        let outer_scope = self.scheduler.current_scope.take();
        let id = self.admit_task(function, expression, work, None);
        self.scheduler.current_scope = outer_scope;
        if let Some(site) = self.scheduler.sites.get_mut(&id) {
            site.discard_result = true;
        }
    }

    pub(super) fn run_in_task_scope(
        &mut self,
        scope: u64,
        run: impl FnOnce(&mut Self) -> Evaluation,
    ) -> Evaluation {
        let outer = self.scheduler.current_scope.replace(scope);
        let result = run(self);
        self.scheduler.current_scope = outer;
        Self::finish_scoped_flow(scope, result)
    }

    fn finish_scoped_flow(scope: u64, result: Evaluation) -> Evaluation {
        match Self::normalize_flow(result) {
            Ok(Flow::Suspended(suspension)) => Ok(Flow::Suspended(suspension.wrap(
                move |machine, resume, input| {
                    machine.run_in_task_scope(scope, |machine| resume(machine, input))
                },
            ))),
            result => result,
        }
    }

    pub(super) fn pending_task_count(&self) -> usize {
        self.pending_tasks.len() + self.scheduler.waiting.len()
    }

    pub(super) fn task_is_pending(&self, id: u64) -> bool {
        self.pending_tasks.contains_key(&id) || self.scheduler.waiting.contains_key(&id)
    }

    pub(super) fn request_task_cancellation(&mut self, id: u64, reason: Option<String>) {
        if self.pending_tasks.remove(&id).is_some()
            || self.scheduler.waiting.contains_key(&id)
            || self.scheduler.current == Some(id)
        {
            if let std::collections::hash_map::Entry::Vacant(request) =
                self.cancelled_tasks.entry(id)
            {
                if reason.is_none() && self.scheduler.enabled {
                    self.scheduler.group_cancellations.insert(id);
                }
                request.insert(reason);
                self.cancel_awaited_task(id);
            }
        }
    }

    /// `join` で待っている子にも取消しを伝え、後始末を終えた子を回収してから戻る。
    pub(super) fn cancel_awaited_task(&mut self, owner: u64) {
        let child = self.scheduler.waiting.get(&owner).and_then(|suspended| {
            match suspended.request {
                SuspensionRequest::Join(child) if self.wait_is_interrupted(owner, suspended.cleanup_depth) =>
                {
                    Some(child)
                },
                _ => None,
            }
        });
        if let Some(child) = child {
            self.request_task_cancellation(child, None);
        }
    }

    pub(super) fn forget_task(&mut self, id: u64) {
        self.pending_tasks.remove(&id);
        self.scheduler.waiting.remove(&id);
        self.scheduler.cleanup_waits.remove(&id);
        self.scheduler.results.remove(&id);
        self.scheduler.sites.remove(&id);
        self.scheduler.group_cancellations.remove(&id);
        self.cancelled_tasks.remove(&id);
    }

    pub(super) fn scheduler_now(&self) -> i128 {
        match &self.options.host {
            HostMode::Deterministic { monotonic_ns, .. } => *monotonic_ns,
            _ => self.started.elapsed().as_nanos() as i128,
        }
    }

    pub(super) fn scheduler_should_yield(&self) -> bool {
        self.scheduler.enabled
            && self.cleanup_depth == 0
            && (self.scheduler.current.is_some() || self.pending_task_count() > 0)
    }

    /// 指定時間だけ待つ。スケジューラを使わない試験では待たない。
    pub(super) fn wait_for_timer(&mut self, duration: Duration) -> Result<MirValue, MirDiagnostic> {
        if !self.scheduler.enabled {
            return Ok(MirValue::Unit);
        }
        let target = self.scheduler_now().saturating_add(duration.as_nanos() as i128);
        Self::value_from_flow(Ok(Flow::Suspended(Suspension::new(SuspensionRequest::Timer(
            target,
        )))))
    }

    /// ほかのタスクを一つ進める。取消しは調べず、次の待機かループで打ち切る。
    pub(super) fn yield_to_tasks(&mut self) -> Result<MirValue, MirDiagnostic> {
        if !self.scheduler.enabled {
            return Ok(MirValue::Unit);
        }
        let wait = Ok(Flow::Suspended(Suspension::new(
            SuspensionRequest::Schedule,
        )));
        let result = self.after_evaluation(wait, |_, result| match result {
            Err(error) if error.code.as_ref() == structured::TASK_CANCELLED => {
                Ok(Flow::Continue(MirValue::Unit))
            }
            result => result,
        });
        Self::value_from_flow(result)
    }

    pub(super) fn schedule_join(&mut self, id: u64) -> Result<MirValue, MirDiagnostic> {
        if self.joined_task_ids.contains(&id)
            || self.scheduler.current == Some(id)
            || !self.scheduler.sites.contains_key(&id)
        {
            if let Some(event) = self.operation_events.last_mut() {
                if self.joined_task_ids.contains(&id) {
                    event.reason = Some("double_join".into());
                }
            }
            return self.allocate(mir_async_error(
                "InvalidTaskState",
                "タスクを回収できません",
                "task",
            ));
        }
        self.joined_task_ids.insert(id);
        if self.cleanup_depth == 0
            && self.scheduler.current.is_some_and(|task| self.cancelled_tasks.contains_key(&task))
        {
            self.request_task_cancellation(id, None);
        }
        let wait = Ok(Flow::Suspended(Suspension::new(SuspensionRequest::Join(id))));
        if !self.task_is_structured(id) {
            return Self::value_from_flow(wait);
        }
        let result = self.after_evaluation(wait, move |machine, flow| match flow {
            Ok(Flow::Continue(value)) => {
                machine.task_outcome(id, Ok(value)).map(Flow::Continue)
            }
            Err(error)
                if error.code.as_ref() == "execution.program.panic"
                    || !machine
                        .wait_is_interrupted(machine.structured_owner(), machine.cleanup_depth) =>
            {
                machine.task_outcome(id, Err(error)).map(Flow::Continue)
            }
            flow => flow,
        });
        Self::value_from_flow(result)
    }

    fn task_is_structured(&self, task: u64) -> bool {
        self.scheduler
            .sites
            .get(&task)
            .is_some_and(|site| site.structure.is_some())
    }

    /// 標準関数へ渡すために、タスクの結果を `Result` として取り出す。
    fn take_task_outcome(&mut self, task: u64) -> Result<MirValue, MirDiagnostic> {
        let structured = self.task_is_structured(task);
        let result = self.take_task_result(task);
        if structured {
            self.task_outcome(task, result)
        } else {
            result
        }
    }

    /// 言語の `spawn` の結果は、値そのものか、取消しと `panic` の失敗になっている。
    fn task_outcome(
        &self,
        task: u64,
        result: Result<MirValue, MirDiagnostic>,
    ) -> Result<MirValue, MirDiagnostic> {
        match result {
            Err(error) if error.code.as_ref() == structured::TASK_CANCELLED => {
                let reason = self.cancelled_tasks.get(&task).cloned().flatten();
                let message = reason.as_deref().unwrap_or(&error.message);
                Ok(mir_async_error("Cancelled", message, "task"))
            }
            result => Self::task_completion_value(result),
        }
    }

    pub(super) fn schedule_race(
        &mut self,
        tasks: Vec<u64>,
        cancellation: Option<Rc<Cell<bool>>>,
        cleanup_timeout: Option<Duration>,
    ) -> Result<MirValue, MirDiagnostic> {
        let output = if cancellation.is_none() { RaceOutput::Probe } else { RaceOutput::Task };
        self.schedule_race_with_output(tasks, cancellation, cleanup_timeout, output)
    }

    pub(super) fn schedule_race_index(
        &mut self,
        tasks: Vec<u64>,
        cancellation: Rc<Cell<bool>>,
    ) -> Result<MirValue, MirDiagnostic> {
        self.schedule_race_with_output(tasks, Some(cancellation), None, RaceOutput::TaskIndex)
    }

    fn schedule_race_with_output(
        &mut self,
        tasks: Vec<u64>,
        cancellation: Option<Rc<Cell<bool>>>,
        cleanup_timeout: Option<Duration>,
        output: RaceOutput,
    ) -> Result<MirValue, MirDiagnostic> {
        let observed = self.observe_race(&tasks, cancellation.as_deref(), self.scheduler.current, false);
        if let Some(cancellation) = cancellation.filter(|_| matches!(observed, RaceObservation::Pending)) {
            let wait = wait_for_race(&tasks, &cancellation);
            return Self::value_from_flow(self.after_evaluation(wait, move |machine, flow| {
                match flow {
                    Ok(Flow::Continue(_)) => {
                        let observed = machine.observe_race(
                            &tasks, Some(&cancellation), machine.scheduler.current, false,
                        );
                        machine.finish_race_call(observed, output, &tasks, cleanup_timeout)
                            .map(Flow::Continue)
                    }
                    Err(mut error) if error.code.as_ref() == structured::TASK_CANCELLED => {
                        if cleanup_timeout.is_some_and(|timeout| {
                            !machine.cancel_race_remaining(&tasks, None, timeout)
                        }) {
                            error = error.with_detail("race_cleanup_incomplete", true);
                        }
                        Err(error)
                    }
                    flow => flow,
                }
            }));
        }
        self.finish_race_call(observed, output, &tasks, cleanup_timeout)
    }

    fn finish_race_call(
        &mut self,
        observed: RaceObservation,
        output: RaceOutput,
        tasks: &[u64],
        cleanup_timeout: Option<Duration>,
    ) -> Result<MirValue, MirDiagnostic> {
        let selected = match observed {
            RaceObservation::Completed(task) => Some(task),
            _ => None,
        };
        let cleanup_timeout = cleanup_timeout.filter(|_| {
            matches!(observed, RaceObservation::Completed(_) | RaceObservation::Cancelled)
        });
        let result = self.finish_race(observed, output, tasks);
        let incomplete = cleanup_timeout.is_some_and(|timeout| {
            !self.cancel_race_remaining(tasks, selected, timeout)
        });
        if incomplete {
            return match result {
                Ok(value) => self.allocate(race_result_with_incomplete_cleanup(value)),
                Err(error) => Err(error.with_detail("race_cleanup_incomplete", true)),
            };
        }
        result
    }

    fn cancel_race_remaining(&mut self, tasks: &[u64], selected: Option<u64>, timeout: Duration) -> bool {
        let deadline = self.scheduler_now().saturating_add(timeout.as_nanos() as i128);
        let mut seen = HashSet::new();
        let remaining = tasks.iter().copied()
            .filter(|id| Some(*id) != selected && seen.insert(*id)).collect::<Vec<_>>();
        for &task in &remaining {
            self.request_task_cancellation(task, None);
        }
        let mut complete = true;
        for task in remaining {
            if !matches!(self.wait_scoped_task(task, Some(deadline)), Ok(Some(_)))
                && self.scheduler.sites.contains_key(&task)
            {
                complete = false;
            }
        }
        complete
    }

    pub(super) fn schedule_first_success(
        &mut self,
        mut tasks: Vec<u64>,
        cancellation: Rc<Cell<bool>>,
    ) -> Result<MirValue, MirDiagnostic> {
        let mut seen = HashSet::new();
        tasks.retain(|task| seen.insert(*task));
        let input_positions = tasks.iter().copied().enumerate()
            .map(|(index, task)| (task, index)).collect();
        let state = FirstSuccess {
            remaining: tasks,
            input_positions,
            failures: BTreeMap::new(),
            cancellation,
        };
        Self::value_from_flow(self.continue_first_success(state))
    }

    fn continue_first_success(&mut self, mut state: FirstSuccess) -> Evaluation {
        loop {
            let observed = self.observe_race(
                &state.remaining, Some(&state.cancellation), self.scheduler.current, true,
            );
            match observed {
                RaceObservation::Pending => {
                    let wait = wait_for_race(&state.remaining, &state.cancellation);
                    return self.after_value(wait, move |machine, _| machine.continue_first_success(state));
                }
                RaceObservation::Completed(task) => {
                    self.joined_task_ids.insert(task);
                    let outcome = self.take_task_outcome(task)?;
                    let Some(Some(failure)) = adt_payload(&outcome, "Err") else {
                        return self.allocate(outcome).map(Flow::Continue);
                    };
                    state.failures.insert(state.input_positions[&task], failure);
                    state.remaining.retain(|id| *id != task);
                    if state.remaining.is_empty() {
                        return self.allocate(first_success_failure(state.failures)).map(Flow::Continue);
                    }
                }
                _ => return self.finish_race(observed, RaceOutput::Task, &[]).map(Flow::Continue),
            }
        }
    }

    fn observe_race(
        &self,
        tasks: &[u64],
        cancellation: Option<&Cell<bool>>,
        owner: Option<u64>,
        prefer_success: bool,
    ) -> RaceObservation {
        if tasks.is_empty()
            || tasks.iter().any(|task| {
                self.joined_task_ids.contains(task)
                    || owner == Some(*task)
                    || !self.scheduler.sites.contains_key(task)
            })
        {
            return RaceObservation::Invalid;
        }
        if cancellation.is_some_and(Cell::get) {
            return RaceObservation::Cancelled;
        }
        let success = if prefer_success {
            tasks.iter().copied().find(|task| match self.scheduler.results.get(task) {
                Some(Ok(_)) if self.task_is_structured(*task) => true,
                Some(Ok(MirValue::Constructor { name, .. })) => constructor_leaf(name) == "Ok",
                _ => false,
            })
        } else {
            None
        };
        success.or_else(|| tasks.iter().copied().find(|task| self.task_has_completed(*task)))
            .map_or(RaceObservation::Pending, RaceObservation::Completed)
    }

    fn finish_race(
        &mut self,
        observed: RaceObservation,
        output: RaceOutput,
        tasks: &[u64],
    ) -> Result<MirValue, MirDiagnostic> {
        let result = match observed {
            RaceObservation::Pending => adt("Ok", vec![adt("None", Vec::new())]),
            RaceObservation::Invalid => {
                mir_async_error("InvalidTaskState", "タスクの候補が空または無効です", "task")
            }
            RaceObservation::Cancelled => {
                mir_async_error("Cancelled", "完了の待機が取り消されました", "task")
            }
            RaceObservation::Completed(task) if matches!(output, RaceOutput::TaskIndex) => {
                let index = tasks
                    .iter()
                    .position(|id| *id == task)
                    .expect("selected Task is registered");
                adt("Ok", vec![MirValue::Int(index as i128)])
            }
            RaceObservation::Completed(task) => {
                self.joined_task_ids.insert(task);
                let result = self.take_task_outcome(task)?;
                match (output, adt_payload(&result, "Ok")) {
                    (RaceOutput::Probe, Some(value)) => adt("Ok", vec![adt(
                        "Some", vec![value.unwrap_or(MirValue::Unit)],
                    )]),
                    _ => result,
                }
            }
        };
        self.allocate(result)
    }

    pub(super) fn task_has_completed(&self, task: u64) -> bool {
        self.scheduler.results.contains_key(&task)
            || (self.cancelled_tasks.contains_key(&task)
                && !self.task_is_pending(task)
                && self.scheduler.current != Some(task))
    }

    pub(super) fn take_task_result(&mut self, task: u64) -> Result<MirValue, MirDiagnostic> {
        let site = self.scheduler.sites.remove(&task);
        self.scheduler.group_cancellations.remove(&task);
        if let Some(result) = self.scheduler.results.remove(&task) {
            result
        } else if let Some(reason) = self.cancelled_tasks.remove(&task) {
            if site.is_some_and(|site| site.structure.is_some()) {
                return Err(MirDiagnostic::new(
                    structured::TASK_CANCELLED,
                    reason.unwrap_or_else(|| "task is cancelled".into()),
                ));
            }
            Ok(mir_async_error(
                "Cancelled",
                reason.as_deref().unwrap_or("task is cancelled"),
                "task",
            ))
        } else {
            unreachable!("回収可能なタスクを確認済み")
        }
    }

    pub(super) fn suspend_scope_join(&self, scope: u64, timeout: Option<Duration>) -> Evaluation {
        let deadline = timeout.map(|limit| self.scheduler_now() + limit.as_nanos() as i128);
        Ok(Flow::Suspended(Suspension::new(
            SuspensionRequest::ScopeJoin { scope, deadline },
        )))
    }

    pub(super) fn wait_scoped_task(
        &mut self,
        id: u64,
        deadline: Option<i128>,
    ) -> Result<Option<MirValue>, MirDiagnostic> {
        let request = SuspensionRequest::Join(id);
        while self.scheduler.sites.contains_key(&id) {
            if self.request_is_ready(&request, None) {
                let group_cancelled = self.scheduler.group_cancellations.remove(&id);
                if self.joined_task_ids.contains(&id) {
                    // 個別回収を要求したタスクに結果を渡せる状態を保つ。
                    return match self.scheduler.results.get(&id) {
                        Some(Err(error)) => Err(error.clone()),
                        Some(Ok(result))
                            if !group_cancelled && adt_payload(result, "Err").is_some() =>
                        {
                            Ok(Some(result.clone()))
                        }
                        _ => Ok(Some(adt("Ok", vec![MirValue::Unit]))),
                    };
                }
                self.joined_task_ids.insert(id);
                let value = Self::value_from_flow(self.scheduler_input(&request, None))?;
                return Ok(Some(if group_cancelled {
                    adt("Ok", vec![MirValue::Unit])
                } else {
                    value
                }));
            }
            if deadline.is_some_and(|target| target <= self.scheduler_now()) {
                return Ok(None);
            }
            if !self.schedule_step(deadline, |machine| machine.request_is_ready(&request, None))? {
                return Err(MirDiagnostic::new(
                    "execution.mir.task_deadlock",
                    "スコープ内のタスクが相互に待機しています",
                ));
            }
        }
        Ok(Some(adt("Ok", vec![MirValue::Unit])))
    }

    fn wait_task_scope(
        &mut self,
        scope: u64,
        deadline: Option<i128>,
    ) -> Result<ScopeJoin, MirDiagnostic> {
        let mut observed = HashSet::new();
        loop {
            let tasks = self.task_scopes.get(&scope).cloned().unwrap_or_default();
            let mut pending = Vec::new();
            for id in tasks {
                if observed.contains(&id) {
                    continue;
                }
                if self.scheduler.sites.contains_key(&id)
                    && !self.request_is_ready(&SuspensionRequest::Join(id), None)
                {
                    pending.push(id);
                    continue;
                }
                observed.insert(id);
                if let Some(value) = self.wait_scoped_task(id, deadline)? {
                    if adt_payload(&value, "Err").is_some() {
                        return Ok(ScopeJoin::Failed(value));
                    }
                }
            }
            if pending.is_empty() {
                return Ok(ScopeJoin::Complete);
            }
            if deadline.is_some_and(|at| at <= self.scheduler_now()) {
                return Ok(ScopeJoin::TimedOut);
            }
            if !self.schedule_step(deadline, |machine| {
                pending
                    .iter()
                    .any(|id| machine.request_is_ready(&SuspensionRequest::Join(*id), None))
            })? {
                return Err(MirDiagnostic::new(
                    "execution.mir.task_deadlock",
                    "スコープ内のタスクが相互に待機しています",
                ));
            }
        }
    }

    pub(super) fn drive_scheduler(&mut self, mut flow: Evaluation) -> Evaluation {
        loop {
            let suspension = match Self::normalize_flow(flow) {
                Ok(Flow::Suspended(suspension)) => suspension,
                result => return result,
            };
            if !suspension.request.is_scheduler_request() {
                return Ok(Flow::Suspended(suspension));
            }
            let owner = self.scheduler.current.unwrap_or(structured::MAIN);
            if suspension.cleanup_depth > 0 {
                self.scheduler.cleanup_waits.insert(owner, suspension.cleanup_depth);
            }
            let input = self.dispatch_until_ready(&suspension.request);
            self.scheduler.cleanup_waits.remove(&owner);
            flow = suspension.resume(self, input);
        }
    }

    /// `main` が正常に終わった後、回収されていないタスクを進められるところまで実行して報告する。
    pub(super) fn finish_spawned_tasks(&mut self) -> Result<(), MirDiagnostic> {
        while self.schedule_step(None, |_| false)? {}
        let (mut completed, mut pending) = (0_usize, 0_usize);
        for (id, site) in &self.scheduler.sites {
            if site.discard_result || self.joined_task_ids.contains(id) {
                continue;
            }
            if self.task_is_pending(*id) {
                pending += 1;
            } else {
                completed += 1;
            }
        }
        let total = completed + pending;
        if total == 0 {
            return Ok(());
        }
        self.emitted_diagnostics.push(serde_json::json!({
            "code": "effects.async.task_unjoined",
            "severity": "warning",
            "message": format!("unjoined async tasks detected: total={total} completed={completed} pending={pending}"),
            "extensions": {"total": total, "completed": completed, "pending_count": pending},
        }));
        // 最後のタスクが実行の上限で止まったときも、上限の超過として終わる。
        self.safe_point()
    }

    fn dispatch_until_ready(&mut self, request: &SuspensionRequest) -> Evaluation {
        if matches!(request, SuspensionRequest::Schedule) {
            self.schedule_step(None, |_| false)?;
            return Ok(Flow::Continue(MirValue::Unit));
        }
        let owner = Some(self.scheduler.current.unwrap_or(structured::MAIN));
        loop {
            if let SuspensionRequest::Join(task) = request {
                if self.wait_is_cancelled(owner) {
                    self.request_task_cancellation(*task, None);
                }
            }
            if self.request_is_ready(request, owner) {
                return self.scheduler_input(request, owner);
            }
            if self.schedule_step(request.deadline(), |machine| {
                machine.request_is_ready(request, owner)
            })? {
                continue;
            }
            return Err(MirDiagnostic::new(
                "execution.mir.task_deadlock",
                "待機を解除できる実行可能タスクも期限もありません",
            ));
        }
    }

    fn schedule_step(
        &mut self,
        deadline: Option<i128>,
        ready: impl FnOnce(&Self) -> bool,
    ) -> Result<bool, MirDiagnostic> {
        match self.poll_task()? {
            None => self.advance_scheduler_clock(deadline),
            Some(next_round) => {
                if next_round
                    && matches!(self.options.host, HostMode::Deterministic { .. })
                    && !ready(self)
                    && !self.scheduler.waiting.values().any(|suspension| {
                        matches!(
                            &suspension.request,
                            SuspensionRequest::ClockWait { cancellation, .. } if cancellation.get()
                        )
                    })
                {
                    // 実行可能なタスクが一巡したら、最も近い仮想時刻の期限へ進む。
                    self.advance_scheduler_clock(deadline)?;
                }
                Ok(true)
            }
        }
    }

    fn poll_task(&mut self) -> Result<Option<bool>, MirDiagnostic> {
        let Some(id) = self
            .pending_tasks
            .keys()
            .copied()
            .chain(
                self.scheduler
                    .waiting
                    .iter()
                    .filter_map(|(&id, suspended)| {
                        self.request_is_ready(&suspended.request, Some(id))
                            .then_some(id)
                    }),
            )
            .min_by_key(|id| (*id <= self.scheduler.last_polled, *id))
        else {
            return Ok(None);
        };
        self.safe_point()?;
        let next_round = id <= self.scheduler.last_polled;
        self.scheduler.last_polled = id;
        let frames = std::mem::take(&mut self.frames);
        self.update_profile_stack();
        let handlers = std::mem::take(&mut self.effect_handlers);
        let generator_depth = std::mem::take(&mut self.source_generator_depth);
        let cleanup_depth = std::mem::take(&mut self.cleanup_depth);
        let current = self.scheduler.current.replace(id);
        let scope = std::mem::replace(
            &mut self.scheduler.current_scope,
            self.scheduler.sites[&id].scope,
        );
        let flow = if let Some(suspended) = self.scheduler.waiting.remove(&id) {
            let input = self.scheduler_input(&suspended.request, Some(id));
            self.scheduler.cleanup_waits.remove(&id);
            suspended.resume(self, input)
        } else {
            let TaskSite {
                function,
                expression,
                ..
            } = self.scheduler.sites[&id];
            let work = self
                .pending_tasks
                .remove(&id)
                .expect("実行可能なタスクがある");
            match self.expr(function, expression).cloned() {
                Ok(expr) => self
                    .run_task_work(function, &expr, work)
                    .map(Flow::Continue),
                Err(error) => Err(error),
            }
        };
        self.frames = frames;
        self.update_profile_stack();
        self.effect_handlers = handlers;
        self.source_generator_depth = generator_depth;
        self.cleanup_depth = cleanup_depth;
        self.scheduler.current = current;
        self.scheduler.current_scope = scope;
        match Self::normalize_flow(flow) {
            Ok(Flow::Suspended(suspended)) if suspended.request.is_scheduler_request() => {
                if suspended.cleanup_depth > 0 {
                    self.scheduler.cleanup_waits.insert(id, suspended.cleanup_depth);
                }
                self.scheduler.waiting.insert(id, suspended);
            }
            flow => {
                let structure = self.scheduler.sites.get(&id).and_then(|site| site.structure);
                let cancelled = self.cancelled_tasks.remove(&id);
                let result = if let Some(structure) = structure {
                    let result = Self::value_from_flow(flow);
                    self.complete_structured_task(id, structure, result)
                } else if let Some(reason) = cancelled {
                    let cancelled = mir_async_error(
                        "Cancelled",
                        reason.as_deref().unwrap_or("task is cancelled"),
                        "task",
                    );
                    let incomplete = matches!(&flow, Err(error)
                        if error.details.get("race_cleanup_incomplete") == Some(&JsonValue::Bool(true)));
                    Ok(if incomplete { race_result_with_incomplete_cleanup(cancelled) } else { cancelled })
                } else {
                    Self::task_completion_value(Self::value_from_flow(flow))
                };
                if self.scheduler.sites.get(&id).is_some_and(|site| site.discard_result) {
                    self.forget_task(id);
                } else {
                    self.scheduler.results.insert(id, result);
                }
            }
        }
        Ok(Some(next_round))
    }

    /// 待っているタスクが取り消され、待機を打ち切るべきかを返す。
    fn wait_is_cancelled(&self, owner: Option<u64>) -> bool {
        owner.is_some_and(|task| {
            let depth = self.scheduler.cleanup_waits.get(&task).copied().unwrap_or(0);
            self.wait_is_interrupted(task, depth)
        })
    }

    /// タスクが取り消されたか、入っている `scope` の子が失敗し、この深さの待機を打ち切るか。
    pub(super) fn wait_is_interrupted(&self, task: u64, cleanup_depth: usize) -> bool {
        cleanup_depth == 0 && self.cancelled_tasks.contains_key(&task)
            || self.structured.interrupted(task, cleanup_depth)
    }

    fn request_is_ready(&self, request: &SuspensionRequest, owner: Option<u64>) -> bool {
        if (self.wait_is_cancelled(owner) && !matches!(request, SuspensionRequest::Join(_)))
            || request
                .deadline()
                .is_some_and(|target| target <= self.scheduler_now())
        {
            return true;
        }
        match request {
            SuspensionRequest::Schedule => true,
            SuspensionRequest::ClockWait { cancellation, .. } => cancellation.get(),
            SuspensionRequest::Join(task) => self.task_has_completed(*task),
            SuspensionRequest::Race { tasks, cancellation } => !matches!(
                self.observe_race(tasks, Some(cancellation), owner, false),
                RaceObservation::Pending,
            ),
            SuspensionRequest::ChannelReceive { receiver, cancellation, .. } => {
                Self::channel_receive_is_ready(receiver, cancellation)
            }
            SuspensionRequest::ActorReply(reply) => reply.is_ready(),
            SuspensionRequest::ScopeJoin { scope, .. } => {
                let mut all_ready = true;
                for &task in self.task_scopes.get(scope).into_iter().flatten() {
                    if self.scheduler.sites.contains_key(&task)
                        && !self.request_is_ready(&SuspensionRequest::Join(task), None)
                    {
                        all_ready = false;
                    }
                    if !self.scheduler.group_cancellations.contains(&task)
                        && (self.scheduler.results.get(&task).is_some_and(
                            |outcome| match outcome {
                                Ok(value) => adt_payload(value, "Err").is_some(),
                                Err(_) => true,
                            },
                        ) || (self.cancelled_tasks.get(&task).is_some_and(Option::is_some)
                            && !self.task_is_pending(task)
                            && self.scheduler.current != Some(task)))
                    {
                        return true;
                    }
                }
                all_ready
            }
            SuspensionRequest::ScopeFinish(scope) => self
                .structured
                .tasks(*scope)
                .iter()
                .all(|task| !self.task_is_known(*task) || self.task_has_completed(*task)),
            SuspensionRequest::RaceWinner(scope) => self.structured.winner(*scope).is_some(),
            SuspensionRequest::Sync { request, .. } => request.is_ready(),
            _ => false,
        }
    }

    fn scheduler_input(&mut self, request: &SuspensionRequest, owner: Option<u64>) -> Evaluation {
        if self.wait_is_cancelled(owner) {
            if let SuspensionRequest::ActorReply(reply) = request {
                reply.cancel();
            }
            if let SuspensionRequest::Sync { request, .. } = request {
                request.cancel();
                return self
                    .allocate(mir_async_error(
                        "Cancelled",
                        "同期資源の待機が取り消されました",
                        "scheduler",
                    ))
                    .map(Flow::Continue);
            }
            if let SuspensionRequest::Join(task) = request {
                let _ = self.take_task_result(*task);
            }
            return Err(MirDiagnostic::new(
                structured::TASK_CANCELLED,
                "task is cancelled",
            ));
        }
        let value = match request {
            SuspensionRequest::Schedule
            | SuspensionRequest::Timer(_)
            | SuspensionRequest::ScopeFinish(_)
            | SuspensionRequest::RaceWinner(_) => {
                return Ok(Flow::Continue(MirValue::Unit));
            }
            SuspensionRequest::ClockWait { deadline, .. } => {
                if self.scheduler_now() >= *deadline {
                    adt("Ok", vec![MirValue::Unit])
                } else {
                    mir_async_error("Cancelled", "時計の待機が取り消されました", "timer")
                }
            }
            SuspensionRequest::Join(task) => self.take_task_result(*task)?,
            SuspensionRequest::Race { .. } => return Ok(Flow::Continue(MirValue::Unit)),
            SuspensionRequest::ChannelReceive { receiver, cancellation, started } => {
                return self.finish_channel_receive(receiver, cancellation, *started).map(Flow::Continue);
            }
            SuspensionRequest::ActorReply(reply) => reply.take_result(),
            SuspensionRequest::ScopeJoin { scope, deadline } => {
                match self.wait_task_scope(*scope, *deadline)? {
                    ScopeJoin::Complete => {
                        if let Some(tasks) = self.task_scopes.get_mut(scope) {
                            tasks.clear();
                        }
                        adt("Ok", vec![MirValue::Unit])
                    }
                    ScopeJoin::TimedOut => adt("@ScopeJoin.Timeout", Vec::new()),
                    ScopeJoin::Failed(error) => error,
                }
            }
            SuspensionRequest::Sync { request, deadline } => {
                if deadline.is_some_and(|target| target <= self.scheduler_now()) {
                    request.cancel();
                    mir_async_error("Timeout", "同期資源の取得期限が過ぎました", "scheduler")
                } else {
                    let guard = request.claim().expect("同期資源を取得可能と確認済み");
                    adt("Ok", vec![MirValue::SyncGuard(guard)])
                }
            }
            _ => unreachable!("スケジューラの待機点を確認済み"),
        };
        self.allocate(value).map(Flow::Continue)
    }

    pub(super) fn advance_scheduler_clock(&mut self, deadline: Option<i128>) -> Result<bool, MirDiagnostic> {
        let Some(next) = deadline
            .into_iter()
            .chain(
                self.scheduler
                    .waiting
                    .values()
                    .filter_map(|suspended| suspended.request.deadline()),
            )
            .min()
        else {
            return Ok(false);
        };
        self.safe_point()?;
        let elapsed = next
            .saturating_sub(self.scheduler_now())
            .clamp(0, 5_000_000) as u64;
        match &mut self.options.host {
            HostMode::Deterministic { monotonic_ns, unix_time_ns, .. } => {
                let delta = next.saturating_sub(*monotonic_ns).max(0);
                *unix_time_ns = unix_time_ns.checked_add(delta).ok_or_else(|| {
                    MirDiagnostic::new("execution.mir.clock_unavailable", "仮想壁時計の範囲を超えました")
                })?;
                *monotonic_ns = (*monotonic_ns).max(next);
            }
            _ if elapsed > 0 => std::thread::sleep(Duration::from_nanos(elapsed)),
            _ => {}
        }
        Ok(true)
    }
}

fn wait_for_race(tasks: &[u64], cancellation: &Rc<Cell<bool>>) -> Evaluation {
    Ok(Flow::Suspended(Suspension::new(SuspensionRequest::Race {
        tasks: tasks.to_vec(),
        cancellation: cancellation.clone(),
    })))
}

fn race_result_with_incomplete_cleanup(result: MirValue) -> MirValue {
    const MESSAGE: &str = "task race cleanup did not complete";
    let Some(Some(MirValue::Record(mut primary))) = adt_payload(&result, "Err") else {
        return mir_async_error("CleanupIncomplete", MESSAGE, "task");
    };
    let link = MirValue::Record(BTreeMap::from([
        ("kind".into(), adt("CleanupIncomplete", Vec::new())),
        ("message".into(), MirValue::String(MESSAGE.into())),
        ("metadata".into(), MirValue::Map(Vec::new())),
        ("origin".into(), adt("Task", Vec::new())),
        ("span".into(), adt("None", Vec::new())),
    ]));
    let cause = primary.entry("cause".into()).or_insert_with(|| MirValue::Array(Vec::new()));
    if let MirValue::Array(causes) = cause {
        causes.push(link);
    }
    adt("Err", vec![MirValue::Record(primary)])
}

fn first_success_failure(failures: BTreeMap<usize, MirValue>) -> MirValue {
    let mut causes = Vec::new();
    for failure in failures.into_values() {
        let MirValue::Record(mut link) = failure else {
            return mir_async_error("InvalidTaskState", "タスクの失敗結果が無効です", "task");
        };
        let nested = link.remove("cause");
        link.insert("origin".into(), adt("Task", Vec::new()));
        causes.push(MirValue::Record(link));
        if let Some(MirValue::Array(nested)) = nested {
            causes.extend(nested);
        }
    }
    mir_async_error_with_causes("TaskFailure", "all task candidates failed", "task", causes)
}
