//! Caches top-level module values on first evaluation and releases their owned references at shutdown.

use super::*;
use reml_mir::{module_initialization_reentry, MirModuleBinding, MODULE_INITIALIZATION_CYCLE};

const STATE_TYPE: ScalarType = ScalarType::Int(INT64);
const INITIALIZING: i64 = 1;
const READY: i64 = 2;

impl ModuleLowering {
    pub(super) fn lower_module_bindings(
        &mut self,
        bindings: &[MirModuleBinding],
        main: usize,
    ) -> Result<usize, String> {
        if bindings.is_empty() {
            return Ok(main);
        }
        let mut entry = Function::new(Vec::new(), STATE_TYPE);
        let mut entry_block = 0;
        let mut owned = Vec::new();
        for binding in bindings {
            let error = |reason| format!("モジュール束縛 {}: {reason}", binding.name);
            let ty = self.types.parse(&binding.ty, 0)?;
            let initializer = self
                .signatures
                .get(&binding.function)
                .ok_or_else(|| error("初期化関数がありません"))?;
            if !initializer.params.is_empty() || initializer.result != ty {
                return Err(error("初期化関数のシグネチャが束縛型と一致しません"));
            }
            if self.bindings.contains_key(&binding.name)
                || self.signatures.contains_key(&binding.name)
            {
                return Err(error("名前が重複しています"));
            }
            let state = self.globals.len();
            let slot = state + 1;
            self.globals.extend([STATE_TYPE, ty]);
            let diagnostic = self.strings.len();
            self.strings.push(format!(
                "{MODULE_INITIALIZATION_CYCLE}: {}",
                module_initialization_reentry(&binding.name)
            ));
            let getter = self.generated.reserve();
            self.generated.define(
                getter,
                getter_body(
                    ty,
                    initializer.index,
                    state,
                    slot,
                    diagnostic,
                    self.has_panic,
                ),
            );
            self.bindings.insert(
                binding.name.clone(),
                Signature {
                    index: getter,
                    params: Vec::new(),
                    result: ty,
                },
            );
            let value = entry.value(ty);
            entry_block = call_from_entry(
                &mut entry,
                entry_block,
                value,
                getter,
                &owned,
                self.has_panic,
            );
            if ty.is_owned() {
                owned.push(value);
            }
        }
        let result = entry.value(STATE_TYPE);
        entry_block = call_from_entry(
            &mut entry,
            entry_block,
            result,
            main,
            &owned,
            self.has_panic,
        );
        let block = &mut entry.blocks[entry_block];
        block.operations.extend(
            owned
                .into_iter()
                .rev()
                .filter_map(|value| owner_operation(entry.values[value], value, false)),
        );
        block.terminator = Some(Terminator::Return(result));
        let index = self.generated.reserve();
        self.generated.define(index, entry);
        Ok(index)
    }
}

fn call_from_entry(
    entry: &mut Function,
    block: BlockId,
    value: Value,
    callee: usize,
    owned: &[Value],
    has_panic: bool,
) -> BlockId {
    let before = has_panic.then(|| entry.panic_generation(block));
    entry.blocks[block]
        .operations
        .push(Operation::Call(value, callee, Vec::new()));
    let Some(before) = before else { return block };
    let (continued, failed) = entry.branch_after_call(block, before);
    entry.blocks[failed].operations.extend(
        owned
            .iter()
            .rev()
            .filter_map(|&value| owner_operation(entry.values[value], value, false)),
    );
    entry.blocks[failed].terminator = Some(Terminator::PanicReturn);
    continued
}

fn getter_body(
    ty: ScalarType,
    initializer: usize,
    state: Slot,
    slot: Slot,
    diagnostic: usize,
    has_panic: bool,
) -> Function {
    let mut getter = Function::new(Vec::new(), ty);
    let current = getter.value(STATE_TYPE);
    let ready = getter.value(STATE_TYPE);
    let initialized = getter.value(ScalarType::Bool);
    let empty = getter.value(STATE_TYPE);
    let uninitialized = getter.value(ScalarType::Bool);
    let initializing = getter.value(STATE_TYPE);
    let new_value = getter.value(ty);
    let cached = getter.value(ty);

    let check = 1;
    let init = 2;
    let read = 3;
    let cycle = 4;
    getter.blocks = vec![
        Block {
            operations: vec![
                Operation::GlobalLoad(current, state),
                Operation::Constant(ready, READY),
                Operation::Compare(initialized, Comparison::Eq, current, ready),
            ],
            terminator: Some(Terminator::Branch(initialized, read, check)),
        },
        Block {
            operations: vec![
                Operation::Constant(empty, 0),
                Operation::Compare(uninitialized, Comparison::Eq, current, empty),
            ],
            terminator: Some(Terminator::Branch(uninitialized, init, cycle)),
        },
        Block {
            operations: vec![
                Operation::Constant(initializing, INITIALIZING),
                Operation::GlobalStore(state, initializing),
            ],
            terminator: None,
        },
        Block {
            operations: vec![Operation::GlobalLoad(cached, slot)],
            terminator: Some(Terminator::Return(cached)),
        },
        Block {
            operations: Vec::new(),
            terminator: Some(Terminator::InitializationCycle(diagnostic)),
        },
    ];
    let before = has_panic.then(|| getter.panic_generation(init));
    getter.blocks[init]
        .operations
        .push(Operation::Call(new_value, initializer, Vec::new()));
    let publish = if let Some(before) = before {
        let (continued, failed) = getter.branch_after_call(init, before);
        getter.blocks[failed]
            .operations
            .push(Operation::GlobalStore(state, empty));
        getter.blocks[failed].terminator = Some(Terminator::PanicReturn);
        continued
    } else {
        init
    };
    getter.blocks[publish].operations.extend([
        Operation::GlobalStore(slot, new_value),
        Operation::GlobalStore(state, ready),
    ]);
    getter.blocks[publish].terminator = Some(Terminator::Jump(read));
    getter
}

pub(super) fn owner_operation(ty: ScalarType, value: Value, retain: bool) -> Option<Operation> {
    match ty {
        ScalarType::Str => {
            let runtime = if retain {
                StringRuntime::Retain
            } else {
                StringRuntime::Release
            };
            Some(Operation::StringCall(None, runtime, vec![value]))
        }
        ty if ty.is_owned() => Some(Operation::Refcount(value, retain)),
        _ => None,
    }
}
