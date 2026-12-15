//! Minimal implementation of `std.dsl.vm`.
//!
//! Builds bytecode, maintains VM state, and runs single steps or complete programs.
//! Exposes execution through audit logs and trace hooks.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use serde_json::{Map as JsonMap, Value as JsonValue};

use crate::dsl::{emit_audit, AuditPayload, AUDIT_DSL_VM_EXECUTE};
use crate::prelude::ensure::{DiagnosticSeverity, GuardDiagnostic, IntoDiagnostic};

/// Bytecode containing an instruction sequence.
#[derive(Debug, Clone)]
pub struct Bytecode<Op> {
    /// Instruction sequence.
    pub ops: Vec<Op>,
}

/// VM execution state.
#[derive(Debug, Clone)]
pub struct VmState<Slot> {
    /// Operand stack.
    pub stack: Vec<Slot>,
    /// Call stack.
    pub frames: Vec<CallFrame>,
}

/// Call frame.
#[derive(Debug, Clone, Copy)]
pub struct CallFrame {
    /// Current instruction pointer.
    pub ip: usize,
}

/// VM execution error.
#[derive(Debug, Clone)]
pub struct VmError {
    /// Error kind.
    pub kind: VmErrorKind,
    /// Error description.
    pub message: String,
    /// Identity of the failing callback.
    pub callback_identity: Option<String>,
    /// Policy applied after a panic.
    pub callback_policy: Option<String>,
}

impl VmError {
    /// Creates a VM error from a kind and message.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::dsl::vm::{VmError, VmErrorKind};
    ///
    /// let err = VmError::new(VmErrorKind::InvalidOpcode, "unknown opcode");
    /// assert_eq!(err.kind, VmErrorKind::InvalidOpcode);
    /// ```
    pub fn new(kind: VmErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            callback_identity: None,
            callback_policy: None,
        }
    }

    fn callback_panic(identity: &str, message: &str) -> Self {
        Self {
            kind: VmErrorKind::RuntimeFailure,
            message: message.into(),
            callback_identity: Some(identity.into()),
            callback_policy: Some("abort-operation".into()),
        }
    }
}

/// VM error kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VmErrorKind {
    /// The VM reached a halted state.
    Halted,
    /// The instruction was unknown.
    InvalidOpcode,
    /// The stack contained too few values.
    StackUnderflow,
    /// An unrecoverable failure occurred during execution.
    RuntimeFailure,
    /// The execution step limit was reached.
    ResourceExhausted,
    /// The caller cancelled execution.
    Cancelled,
}

/// Limits for a VM execution run.
#[derive(Debug, Clone)]
pub struct VmRunOptions {
    /// Maximum number of instructions to execute.
    pub max_steps: usize,
    /// Shared flag indicating execution cancellation.
    pub cancelled: Arc<AtomicBool>,
}

impl Default for VmRunOptions {
    fn default() -> Self {
        Self {
            max_steps: 1_000_000,
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }
}

/// Result of VM execution.
pub type VmResult<T> = Result<T, VmError>;

/// Bytecode builder.
#[derive(Debug, Clone)]
pub struct BytecodeBuilder<Op> {
    /// Instructions collected so far.
    ops: Vec<Op>,
}

impl<Op> Default for BytecodeBuilder<Op> {
    fn default() -> Self {
        Self::new()
    }
}

impl<Op> BytecodeBuilder<Op> {
    /// Creates an empty bytecode builder.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::dsl::vm::BytecodeBuilder;
    ///
    /// let _builder = BytecodeBuilder::<u8>::new();
    /// ```
    pub fn new() -> Self {
        Self { ops: Vec::new() }
    }

    /// Appends an instruction.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::dsl::vm::BytecodeBuilder;
    ///
    /// #[derive(Clone, Debug)]
    /// enum Op {
    ///     Noop,
    /// }
    ///
    /// let code = BytecodeBuilder::new().emit(Op::Noop).build();
    /// assert_eq!(code.ops.len(), 1);
    /// ```
    pub fn emit(mut self, op: Op) -> Self {
        self.ops.push(op);
        self
    }

    /// Builds the bytecode.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::dsl::vm::BytecodeBuilder;
    ///
    /// #[derive(Clone, Debug)]
    /// enum Op {
    ///     Noop,
    /// }
    ///
    /// let code = BytecodeBuilder::new().emit(Op::Noop).build();
    /// assert_eq!(code.ops.len(), 1);
    /// ```
    pub fn build(self) -> Bytecode<Op> {
        Bytecode { ops: self.ops }
    }
}

/// VM trace event.
#[derive(Debug, Clone)]
pub struct VmTraceEvent<Op> {
    /// Instruction pointer for the operation.
    pub ip: usize,
    /// Instruction being executed.
    pub op: Op,
}

/// VM execution core with a fetch-decode-execute loop.
pub struct VmCore;

/// Namespace for the `std.dsl.vm` facade.
pub struct Vm;

impl VmCore {
    /// Executes one VM step.
    ///
    /// Passes the fetched instruction to `exec` and emits audit and trace events.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::dsl::vm::{Bytecode, VmCore, VmState, VmResult};
    ///
    /// #[derive(Clone, Debug)]
    /// enum Op {
    ///     Noop,
    /// }
    ///
    /// let code = Bytecode { ops: vec![Op::Noop] };
    /// let state = VmState { stack: Vec::<i32>::new(), frames: Vec::new() };
    /// let mut exec = |state: VmState<i32>, _op: Op| -> VmResult<VmState<i32>> { Ok(state) };
    /// let (_next_state, advanced) = VmCore::step(&code, state, &mut exec, None).unwrap();
    /// assert!(advanced);
    /// ```
    ///
    /// # Errors
    ///
    /// Propagates an error returned by `exec`.
    /// Converts a panic in `exec` into `VmErrorKind::RuntimeFailure`.
    ///
    /// # Notes
    ///
    /// - Emits a `dsl.vm.execute` audit event.
    /// - Uses the trace pointer provided by `VmCore::run`.
    pub fn step<'a, Op: Clone, Slot>(
        code: &Bytecode<Op>,
        mut state: VmState<Slot>,
        exec: &mut impl FnMut(VmState<Slot>, Op) -> VmResult<VmState<Slot>>,
        trace: Option<&mut (dyn FnMut(VmTraceEvent<Op>) + 'a)>,
    ) -> VmResult<(VmState<Slot>, bool)> {
        let ip = state.frames.last().map(|frame| frame.ip).unwrap_or(0);
        let op = match code.ops.get(ip).cloned() {
            Some(op) => op,
            None => return Ok((state, false)),
        };
        if let Some(frame) = state.frames.last_mut() {
            frame.ip = ip + 1;
        } else {
            state.frames.push(CallFrame { ip: ip + 1 });
        }

        if let Some(trace_fn) = trace {
            catch_unwind(AssertUnwindSafe(|| {
                trace_fn(VmTraceEvent { ip, op: op.clone() });
            }))
            .map_err(|_| VmError::callback_panic("vm.trace", "vm trace callback panicked"))?;
        }

        let mut payload = AuditPayload::new(AUDIT_DSL_VM_EXECUTE);
        payload.insert("dsl.vm.ip", JsonValue::from(ip as u64));
        emit_audit(payload).map_err(|error| VmError {
            kind: VmErrorKind::RuntimeFailure,
            message: error.message,
            callback_identity: error.callback_identity,
            callback_policy: Some("abort-operation".into()),
        })?;

        let state = catch_unwind(AssertUnwindSafe(|| exec(state, op))).unwrap_or_else(|_| {
            Err(VmError::callback_panic(
                "vm.exec",
                "vm execute callback panicked",
            ))
        })?;
        Ok((state, true))
    }

    /// Runs the bytecode until completion.
    ///
    /// Repeats `VmCore::step` until there are no more instructions.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use reml_runtime::dsl::vm::{Bytecode, VmCore, VmError, VmErrorKind, VmState, VmResult};
    ///
    /// #[derive(Clone, Debug)]
    /// enum Op {
    ///     Push(i32),
    ///     Halt,
    /// }
    ///
    /// let code = Bytecode { ops: vec![Op::Push(1), Op::Halt] };
    /// let state = VmState { stack: Vec::new(), frames: Vec::new() };
    /// let exec = |mut state: VmState<i32>, op: Op| -> VmResult<VmState<i32>> {
    ///     match op {
    ///         Op::Push(value) => {
    ///             state.stack.push(value);
    ///             Ok(state)
    ///         }
    ///         Op::Halt => Err(VmError::new(VmErrorKind::Halted, "halted")),
    ///     }
    /// };
    ///
    /// let result = VmCore::run(code, state, exec, None);
    /// assert!(result.is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// Propagates an error returned by `exec`.
    /// Converts a panic in `exec` into `VmErrorKind::RuntimeFailure`.
    ///
    /// # Notes
    ///
    /// - Returns the current state when there are no instructions left.
    /// - Emits a trace event for each step when `trace` is provided.
    pub fn run<Op: Clone, Slot>(
        code: Bytecode<Op>,
        state: VmState<Slot>,
        exec: impl FnMut(VmState<Slot>, Op) -> VmResult<VmState<Slot>>,
        trace: Option<&mut dyn FnMut(VmTraceEvent<Op>)>,
    ) -> VmResult<VmState<Slot>> {
        Self::run_with_options(code, state, exec, trace, VmRunOptions::default())
    }

    /// Runs bytecode with a step limit and cancellation flag.
    pub fn run_with_options<Op: Clone, Slot>(
        code: Bytecode<Op>,
        mut state: VmState<Slot>,
        mut exec: impl FnMut(VmState<Slot>, Op) -> VmResult<VmState<Slot>>,
        mut trace: Option<&mut dyn FnMut(VmTraceEvent<Op>)>,
        options: VmRunOptions,
    ) -> VmResult<VmState<Slot>> {
        let max_steps = options.max_steps.max(1);
        let mut steps = 0usize;
        loop {
            if options.cancelled.load(Ordering::Acquire) {
                return Err(VmError::new(
                    VmErrorKind::Cancelled,
                    "vm execution cancelled",
                ));
            }
            if steps >= max_steps {
                return Err(VmError::new(
                    VmErrorKind::ResourceExhausted,
                    format!("vm step budget exhausted: {max_steps}"),
                ));
            }
            let (next_state, advanced) =
                VmCore::step(&code, state, &mut exec, trace.as_deref_mut())?;
            state = next_state;
            if !advanced {
                break;
            }
            steps += 1;
        }
        Ok(state)
    }
}

impl Vm {
    /// Creates a bytecode builder.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::dsl::vm::Vm;
    ///
    /// let _builder = Vm::bytecode_builder::<u8>();
    /// ```
    pub fn bytecode_builder<Op>() -> BytecodeBuilder<Op> {
        BytecodeBuilder::new()
    }

    /// Runs bytecode without tracing.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use reml_runtime::dsl::vm::{Bytecode, Vm, VmError, VmErrorKind, VmState, VmResult};
    ///
    /// #[derive(Clone, Debug)]
    /// enum Op {
    ///     Push(i32),
    ///     Halt,
    /// }
    ///
    /// let code = Bytecode { ops: vec![Op::Push(1), Op::Halt] };
    /// let state = VmState { stack: Vec::new(), frames: Vec::new() };
    /// let exec = |mut state: VmState<i32>, op: Op| -> VmResult<VmState<i32>> {
    ///     match op {
    ///         Op::Push(value) => {
    ///             state.stack.push(value);
    ///             Ok(state)
    ///         }
    ///         Op::Halt => Err(VmError::new(VmErrorKind::Halted, "halted")),
    ///     }
    /// };
    ///
    /// let result = Vm::run(code, state, exec);
    /// assert!(result.is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// Propagates an error returned by `exec`.
    pub fn run<Op: Clone, Slot>(
        code: Bytecode<Op>,
        state: VmState<Slot>,
        exec: impl FnMut(VmState<Slot>, Op) -> VmResult<VmState<Slot>>,
    ) -> VmResult<VmState<Slot>> {
        VmCore::run(code, state, exec, None)
    }
}

impl IntoDiagnostic for VmError {
    fn into_diagnostic(self) -> GuardDiagnostic {
        let code = match self.kind {
            VmErrorKind::Halted => "dsl.vm.halted",
            VmErrorKind::InvalidOpcode => "dsl.vm.invalid_opcode",
            VmErrorKind::StackUnderflow => "dsl.vm.stack_underflow",
            VmErrorKind::RuntimeFailure => "dsl.vm.runtime_error",
            VmErrorKind::ResourceExhausted => "dsl.vm.resource_exhausted",
            VmErrorKind::Cancelled => "dsl.vm.cancelled",
        };
        GuardDiagnostic {
            code,
            domain: "dsl",
            severity: DiagnosticSeverity::Error,
            message: self.message,
            notes: Vec::new(),
            extensions: {
                let mut extensions = JsonMap::new();
                if let Some(identity) = self.callback_identity {
                    extensions.insert("callback.identity".into(), JsonValue::String(identity));
                }
                if let Some(policy) = self.callback_policy {
                    extensions.insert("callback.policy".into(), JsonValue::String(policy));
                }
                extensions
            },
            audit_metadata: JsonMap::new(),
        }
    }
}

#[cfg(test)]
mod callback_tests {
    use super::*;
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };

    #[derive(Clone, Debug)]
    enum Op {
        Noop,
    }

    #[test]
    fn trace_callback_panic_aborts_before_exec_and_keeps_identity() {
        let code = Bytecode {
            ops: vec![Op::Noop],
        };
        let state = VmState::<i32> {
            stack: Vec::new(),
            frames: Vec::new(),
        };
        let executed = Arc::new(AtomicBool::new(false));
        let executed_by_callback = Arc::clone(&executed);
        let mut exec = move |state, _| {
            executed_by_callback.store(true, Ordering::SeqCst);
            Ok(state)
        };
        let mut trace = |_: VmTraceEvent<Op>| panic!("trace fixture");
        let error = VmCore::step(&code, state, &mut exec, Some(&mut trace)).unwrap_err();
        assert_eq!(error.kind, VmErrorKind::RuntimeFailure);
        assert_eq!(error.callback_identity.as_deref(), Some("vm.trace"));
        assert_eq!(error.callback_policy.as_deref(), Some("abort-operation"));
        assert!(!executed.load(Ordering::SeqCst));

        let recovered = VmCore::step(
            &code,
            VmState::<i32> {
                stack: Vec::new(),
                frames: Vec::new(),
            },
            &mut exec,
            None,
        );
        assert!(recovered.is_ok());
        assert!(executed.load(Ordering::SeqCst));
    }

    #[test]
    fn run_enforces_step_budget_and_cancellation() {
        let code = Bytecode {
            ops: vec![Op::Noop],
        };
        let state = VmState::<i32> {
            stack: vec![],
            frames: vec![],
        };
        let error = VmCore::run_with_options(
            code.clone(),
            state.clone(),
            |mut state, _| {
                state.frames[0].ip = 0;
                Ok(state)
            },
            None,
            VmRunOptions {
                max_steps: 3,
                ..VmRunOptions::default()
            },
        )
        .unwrap_err();
        assert_eq!(error.kind, VmErrorKind::ResourceExhausted);

        let cancelled = Arc::new(AtomicBool::new(true));
        let error = VmCore::run_with_options(
            code,
            state,
            |state, _| Ok(state),
            None,
            VmRunOptions {
                max_steps: 3,
                cancelled,
            },
        )
        .unwrap_err();
        assert_eq!(error.kind, VmErrorKind::Cancelled);
    }
}
