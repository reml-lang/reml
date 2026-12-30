//! 言語の `scope`・`spawn`・`race`・`join` を、協調スケジューラの上で実行する。
use super::*;

/// タスクの外（`main` と初期化）を表す番号。タスクの番号は1から始まる。
pub(super) const MAIN: u64 = 0;

pub(super) const TASK_CANCELLED: &str = "execution.mir.task_cancelled";

pub(crate) const SCOPE_ENTER: EffectOpId =
    EffectOpId::from_manifest_key("effect.async.scope_enter.v1");
pub(crate) const SCOPE_FINISH: EffectOpId =
    EffectOpId::from_manifest_key("effect.async.scope_finish.v1");
pub(crate) const SCOPE_CLOSE: EffectOpId =
    EffectOpId::from_manifest_key("effect.async.scope_close.v1");
pub(crate) const SPAWN_TRY: EffectOpId = EffectOpId::from_manifest_key("effect.async.spawn_try.v1");
pub(crate) const JOIN: EffectOpId = EffectOpId::from_manifest_key("effect.async.join.v1");
pub(crate) const RACE_ARM: EffectOpId = EffectOpId::from_manifest_key("effect.async.race_arm.v1");
pub(crate) const RACE_WAIT: EffectOpId = EffectOpId::from_manifest_key("effect.async.race_wait.v1");
pub(crate) const RACE_TAKE: EffectOpId = EffectOpId::from_manifest_key("effect.async.race_take.v1");

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TaskRole {
    /// `spawn`。`panic` を `scope` へ知らせる。
    Spawned,
    /// `try spawn`。`Err` も `scope` へ知らせる。
    SpawnedTry,
    /// `race` の枝。最初の完了を `race` へ知らせる。
    RaceArm,
}

/// `race_works` の結果。
pub(super) enum Raced {
    /// 選んだ計算の番号と値。
    Finished(usize, MirValue),
    /// すべての計算が返した `Err` の中身。入力順に並ぶ。
    Failed(Vec<MirValue>),
}

enum ScopeFailure {
    Panic(MirDiagnostic),
    Return(MirValue),
}

struct Scope {
    owner: u64,
    frame_depth: usize,
    /// 始めたときの後始末の入れ子の数。
    cleanup_depth: usize,
    tasks: Vec<u64>,
    failure: Option<ScopeFailure>,
    winner: Option<u64>,
}

/// 後始末の中で閉じた `scope` の失敗。その関数の後始末が終わるところで結果に反映する。
struct ClosedFailure {
    owner: u64,
    frame_depth: usize,
    failure: ScopeFailure,
    owner_cancelled: bool,
}

#[derive(Default)]
pub(crate) struct StructuredScopes {
    scopes: HashMap<u64, Scope>,
    /// タスクごとの、開いている `scope`。末尾が最も内側。
    open: HashMap<u64, Vec<u64>>,
    closed: Vec<ClosedFailure>,
    selected: HashMap<u64, Result<MirValue, MirDiagnostic>>,
}

impl StructuredScopes {
    /// タスクが入っている `scope` のどれかで子が失敗し、この深さの処理を中断するか。
    ///
    /// 後始末は中断しない。ただし、その後始末の中で始めた `scope` なら中断する。
    pub(super) fn interrupted(&self, owner: u64, cleanup_depth: usize) -> bool {
        self.open
            .get(&owner)
            .into_iter()
            .flatten()
            .map(|scope| &self.scopes[scope])
            .any(|scope| scope.failure.is_some() && scope.cleanup_depth >= cleanup_depth)
    }

    pub(super) fn winner(&self, scope: u64) -> Option<u64> {
        self.scopes.get(&scope)?.winner
    }

    pub(super) fn tasks(&self, scope: u64) -> &[u64] {
        self.scopes.get(&scope).map_or(&[], |scope| &scope.tasks)
    }
}

fn cancelled() -> MirDiagnostic {
    MirDiagnostic::new(TASK_CANCELLED, "task is cancelled")
}

impl Machine<'_> {
    pub(super) fn structured_owner(&self) -> u64 {
        self.running_task().unwrap_or(MAIN)
    }

    /// `effect.async` の操作を実行する。ほかの操作なら None を返す。
    pub(super) fn eval_structured_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        operation: EffectOpId,
        argument: &MirValue,
    ) -> Option<Evaluation> {
        let scope = || mir_opaque_id(argument, "@TaskScope").expect("TaskScope の値を受け取る");
        Some(match operation {
            SCOPE_ENTER => self.enter_scope(),
            SCOPE_FINISH => self.finish_scope(scope()),
            SCOPE_CLOSE => self.close_scope(scope()),
            ASYNC_SPAWN => self.spawn_in_scope(function, expr, argument, TaskRole::Spawned),
            SPAWN_TRY => self.spawn_in_scope(function, expr, argument, TaskRole::SpawnedTry),
            RACE_ARM => self
                .spawn_in_scope(function, expr, argument, TaskRole::RaceArm)
                .map(|_| Flow::Continue(MirValue::Unit)),
            RACE_WAIT => self.wait_race(scope()),
            RACE_TAKE => {
                let owner = self.structured_owner();
                self.structured
                    .selected
                    .remove(&owner)
                    .expect("race_wait が選んだ枝の結果がある")
                    .map(Flow::Continue)
            }
            JOIN => self.join_structured(function, expr.id, argument),
            _ => return None,
        })
    }

    fn enter_scope(&mut self) -> Evaluation {
        self.next_task_scope_id = self.next_task_scope_id.saturating_add(1);
        let id = self.next_task_scope_id;
        let owner = self.structured_owner();
        self.structured.scopes.insert(
            id,
            Scope {
                owner,
                frame_depth: self.frames.len(),
                cleanup_depth: self.cleanup_depth,
                tasks: Vec::new(),
                failure: None,
                winner: None,
            },
        );
        self.structured.open.entry(owner).or_default().push(id);
        self.task_scope_tokens.insert(id, Rc::new(Cell::new(false)));
        self.allocate(adt("@TaskScope", vec![MirValue::UInt(id as u128)]))
            .map(Flow::Continue)
    }

    fn spawn_in_scope(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        work: &MirValue,
        role: TaskRole,
    ) -> Evaluation {
        let scope = self
            .structured
            .open
            .get(&self.structured_owner())
            .and_then(|open| open.last().copied())
            .ok_or_else(|| {
                self.expr_error(
                    function,
                    expr.id,
                    "execution.mir.type_contract_missing",
                    "spawn requires an enclosing scope",
                )
            })?;
        self.admit_scope_child(function, expr, work, (scope, role))
            .map(Flow::Continue)
    }

    fn admit_scope_child(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        work: &MirValue,
        (scope, role): (u64, TaskRole),
    ) -> Result<MirValue, MirDiagnostic> {
        let id = self.admit_structured_task(function, expr.id, work.clone(), (scope, role));
        self.structured
            .scopes
            .get_mut(&scope)
            .expect("開いている scope")
            .tasks
            .push(id);
        self.allocate(adt("@Task", vec![MirValue::UInt(id as u128)]))
    }

    /// 言語の `scope` が渡した `TaskScope` へ、子を起動する。標準関数のスコープなら None を返す。
    pub(super) fn spawn_into_scope(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        scope: u64,
        work: &MirValue,
    ) -> Result<Option<MirValue>, MirDiagnostic> {
        if !self.structured.scopes.contains_key(&scope) {
            return Ok(None);
        }
        self.admit_scope_child(function, expr, work, (scope, TaskRole::Spawned))
            .map(Some)
    }

    /// 言語の `scope` の子が終わるまで待つ。結果と失敗は `join` と `scope` が受け取る。
    pub(super) fn wait_scope_children(&mut self, scope: u64) -> Option<Evaluation> {
        self.structured.scopes.contains_key(&scope).then(|| {
            let wait = Ok(Flow::Suspended(Suspension::new(SuspensionRequest::ScopeFinish(scope))));
            self.after_value(wait, |machine, _| {
                machine
                    .allocate(adt("Ok", vec![MirValue::Unit]))
                    .map(Flow::Continue)
            })
        })
    }

    fn join_structured(&mut self, function: usize, expression: usize, task: &MirValue) -> Evaluation {
        let id = mir_opaque_id(task, "@Task").expect("Task の値を受け取る");
        if !self.joined_task_ids.insert(id) || !self.task_is_known(id) {
            return self.panicked(function, expression, "task was already joined".into());
        }
        if self.wait_is_interrupted(self.structured_owner(), self.cleanup_depth) {
            self.request_task_cancellation(id, None);
        }
        let wait = Ok(Flow::Suspended(Suspension::new(SuspensionRequest::Join(id))));
        self.after_evaluation(wait, move |machine, flow| match flow {
            // 待つ側は中断されていない。取り消されたのは、待っていたタスクである。
            Err(error)
                if error.code.as_ref() == TASK_CANCELLED
                    && !machine
                        .wait_is_interrupted(machine.structured_owner(), machine.cleanup_depth) =>
            {
                machine.panicked(function, expression, "joined task was cancelled".into())
            }
            flow => flow,
        })
    }

    /// 終わったタスクの結果を `scope` に反映し、`join` へ渡す結果を返す。
    pub(super) fn complete_structured_task(
        &mut self,
        id: u64,
        (scope, role): (u64, TaskRole),
        result: Result<MirValue, MirDiagnostic>,
    ) -> Result<MirValue, MirDiagnostic> {
        let Some(state) = self.structured.scopes.get_mut(&scope) else {
            return result;
        };
        if role == TaskRole::RaceArm {
            state.winner.get_or_insert(id);
            return result;
        }
        let (result, failure) = match result {
            Ok(value) if role == TaskRole::SpawnedTry => match adt_payload(&value, "Ok") {
                Some(payload) => (Ok(payload.unwrap_or(MirValue::Unit)), None),
                None => (Err(cancelled()), Some(ScopeFailure::Return(value))),
            },
            Err(error) if error.code.as_ref() != TASK_CANCELLED => {
                (Err(error.clone()), Some(ScopeFailure::Panic(error)))
            }
            result => (result, None),
        };
        // `scope` が引き取った失敗は、`join` では重ねて伝えない。
        let taken = failure.is_some() && state.failure.is_none();
        let result = if taken { Err(cancelled()) } else { result };
        if taken {
            state.failure = failure;
            let owner = state.owner;
            self.cancel_scope_children(scope);
            self.cancel_awaited_task(owner);
        }
        result
    }

    fn cancel_scope_children(&mut self, scope: u64) {
        self.task_scope_tokens[&scope].set(true);
        for task in self.structured.tasks(scope).to_vec() {
            self.request_task_cancellation(task, None);
        }
    }

    fn finish_scope(&mut self, scope: u64) -> Evaluation {
        if !self.structured.scopes.contains_key(&scope) {
            return Ok(Flow::Continue(MirValue::Unit));
        }
        let wait = Ok(Flow::Suspended(Suspension::new(SuspensionRequest::ScopeFinish(scope))));
        self.after_evaluation(wait, move |machine, flow| {
            if machine.structured.scopes[&scope].failure.is_none() {
                // 失敗は外側の `scope` かこのタスクの取消し。後始末の `scope_close` が閉じる。
                flow?;
                machine.dismantle_scope(scope);
                return Ok(Flow::Continue(MirValue::Unit));
            }
            let drained = machine.drain_scope(scope);
            machine.after_value(drained, move |machine, _| match machine.dismantle_scope(scope) {
                None => Ok(Flow::Continue(MirValue::Unit)),
                Some(closed) => closed.failure.into_flow(),
            })
        })
    }

    /// 残りの子を取り消し、後始末を待って閉じる。失敗は、続く `defer` を飛ばさないよう後で伝える。
    fn close_scope(&mut self, scope: u64) -> Evaluation {
        if !self.structured.scopes.contains_key(&scope) {
            return Ok(Flow::Continue(MirValue::Unit));
        }
        let drained = self.drain_scope(scope);
        self.after_value(drained, move |machine, _| {
            let closed = machine.dismantle_scope(scope);
            machine.structured.closed.extend(closed);
            Ok(Flow::Continue(MirValue::Unit))
        })
    }

    fn drain_scope(&mut self, scope: u64) -> Evaluation {
        self.cancel_scope_children(scope);
        Ok(Flow::Suspended(
            Suspension::new(SuspensionRequest::ScopeFinish(scope)).during_cleanup(),
        ))
    }

    fn dismantle_scope(&mut self, id: u64) -> Option<ClosedFailure> {
        let scope = self.structured.scopes.remove(&id).expect("開いている scope");
        self.task_scope_tokens.remove(&id);
        for task in scope.tasks {
            self.forget_task(task);
            self.joined_task_ids.insert(task);
        }
        if let Some(open) = self.structured.open.get_mut(&scope.owner) {
            open.retain(|open| *open != id);
            if open.is_empty() {
                self.structured.open.remove(&scope.owner);
            }
        }
        Some(ClosedFailure {
            owner: scope.owner,
            frame_depth: scope.frame_depth,
            failure: scope.failure?,
            owner_cancelled: scope.cleanup_depth == 0
                && self.cancelled_tasks.contains_key(&scope.owner),
        })
    }

    fn wait_race(&mut self, scope: u64) -> Evaluation {
        let wait = Ok(Flow::Suspended(Suspension::new(SuspensionRequest::RaceWinner(scope))));
        self.after_value(wait, move |machine, _| {
            let winner = machine.structured.winner(scope).expect("終わった枝がある");
            let index = machine
                .structured
                .tasks(scope)
                .iter()
                .position(|task| *task == winner)
                .expect("枝は scope のタスクである");
            let result = machine.take_task_result(winner);
            let drained = machine.drain_scope(scope);
            machine.after_value(drained, move |machine, _| {
                machine.dismantle_scope(scope);
                let owner = machine.structured_owner();
                machine.structured.selected.insert(owner, result);
                Ok(Flow::Continue(MirValue::Int(index as i128)))
            })
        })
    }

    /// 計算を同時に始め、残りの後始末を終えてから結果を `finish` で値にする。
    ///
    /// `first_ok` なら、`Err` で終わった計算を除いて選ぶ。
    pub(super) fn race_works(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        works: Vec<MirValue>,
        first_ok: bool,
        finish: impl FnOnce(Raced) -> MirValue + 'static,
    ) -> Evaluation {
        if works.is_empty() {
            return self.allocate(finish(Raced::Failed(Vec::new()))).map(Flow::Continue);
        }
        let scope = Self::value_from_flow(self.enter_scope())?;
        let scope = mir_opaque_id(&scope, "@TaskScope").expect("始めた scope");
        for work in &works {
            self.spawn_in_scope(function, expr, work, TaskRole::RaceArm)?;
        }
        let raced = self.select_work(scope, first_ok, vec![None; works.len()], finish);
        self.after_evaluation(raced, move |machine, flow| {
            if !machine.structured.scopes.contains_key(&scope) {
                return flow;
            }
            // 計算が `panic` したか、待っている側が中断された。
            let drained = machine.drain_scope(scope);
            machine.after_value(drained, move |machine, _| {
                machine.dismantle_scope(scope);
                flow
            })
        })
    }

    fn select_work(
        &mut self,
        scope: u64,
        first_ok: bool,
        mut failures: Vec<Option<MirValue>>,
        finish: impl FnOnce(Raced) -> MirValue + 'static,
    ) -> Evaluation {
        let wait = Ok(Flow::Suspended(Suspension::new(SuspensionRequest::RaceWinner(scope))));
        self.after_value(wait, move |machine, _| {
            let winner = machine.structured.winner(scope).expect("終わった計算がある");
            let tasks = machine.structured.tasks(scope).to_vec();
            let index = tasks
                .iter()
                .position(|task| *task == winner)
                .expect("計算は scope のタスクである");
            let value = machine.take_task_result(winner)?;
            let raced = match adt_payload(&value, "Err").filter(|_| first_ok) {
                Some(error) => {
                    failures[index] = Some(error.unwrap_or(MirValue::Unit));
                    if failures.iter().any(Option::is_none) {
                        let next = tasks.iter().zip(&failures).find_map(|(task, failure)| {
                            (failure.is_none() && machine.task_has_completed(*task))
                                .then_some(*task)
                        });
                        machine
                            .structured
                            .scopes
                            .get_mut(&scope)
                            .expect("開いている scope")
                            .winner = next;
                        return machine.select_work(scope, first_ok, failures, finish);
                    }
                    Raced::Failed(failures.into_iter().flatten().collect())
                }
                None => Raced::Finished(index, value),
            };
            let drained = machine.drain_scope(scope);
            machine.after_value(drained, move |machine, _| {
                machine.dismantle_scope(scope);
                machine.allocate(finish(raced)).map(Flow::Continue)
            })
        })
    }

    /// 後始末の間に閉じた `scope` の失敗を、この関数の結果に反映する。
    ///
    /// 本体が自分で `panic` したときと、`scope` を持つタスク自身が取り消されたときは、そちらを残す。
    pub(super) fn merge_closed_scopes(&mut self, outcome: &mut Evaluation) {
        let owner = self.structured_owner();
        let depth = self.frames.len();
        while let Some(index) = self
            .structured
            .closed
            .iter()
            .position(|closed| closed.owner == owner && closed.frame_depth == depth)
        {
            let closed = self.structured.closed.remove(index);
            let carried = match outcome {
                Err(error) if error.code.as_ref() != TASK_CANCELLED || closed.owner_cancelled => {
                    continue;
                }
                Err(error) => error.details.remove("cleanup_failures"),
                Ok(_) => None,
            };
            *outcome = closed.failure.into_flow();
            for failure in carried.as_ref().and_then(JsonValue::as_array).into_iter().flatten() {
                let message = failure["message"].as_str().unwrap_or_default().to_owned();
                let error = MirDiagnostic::new("execution.program.panic", message);
                Self::merge_cleanup_result(outcome, Err(error), true);
            }
        }
    }
}

impl ScopeFailure {
    fn into_flow(self) -> Evaluation {
        match self {
            Self::Panic(error) => Err(error),
            Self::Return(value) => Ok(Flow::Return(value)),
        }
    }
}
