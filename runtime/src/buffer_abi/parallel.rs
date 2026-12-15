//! 添字付きワーカーの完了と所有値の回収。

use super::{reserve_items, CapacityError, OwnedValue, Value};
use crate::native_value_codec::BorrowedIntSlice;
use reml_contracts::stdlib::v3::{ParallelErrorKind, ParallelRangeChunks};
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::thread;

unsafe extern "C" {
    fn reml_panic_take_task_failure(include_cancellation: bool) -> Value;
    fn reml_panic_restore_task_failure(failure: Value);
    fn reml_panic_dispose_task_failure(failure: Value);
}

/// 呼び出し中に参照する不変なキャプチャだけを持つコールバック。
struct Callback(Value);

// スコープの終了までクロージャ所有者が生存する。型検査が許す捕捉は
// スカラー値と不変の整数リストで、リストのネイティブ ARC はアトミック。
unsafe impl Sync for Callback {}

impl Callback {
    unsafe fn call(&self, args: &mut [Value]) -> OwnedValue {
        OwnedValue(unsafe {
            crate::reml_call_propagating(self.0, args.len() as i64, args.as_mut_ptr())
        })
    }
}

struct Failure(Value);

// ワーカーのスレッドローカル状態から切り離した失敗を一度だけ移す。
unsafe impl Send for Failure {}

impl Failure {
    fn restore(mut self) -> Value {
        unsafe { reml_panic_restore_task_failure(self.0) };
        self.0 = ptr::null_mut();
        ptr::null_mut()
    }
}

impl Drop for Failure {
    fn drop(&mut self) {
        unsafe { reml_panic_dispose_task_failure(self.0) };
    }
}

enum RunError<E> {
    Capacity(CapacityError),
    Worker,
    Callback(E),
}

struct WorkerBudget {
    limit: usize,
    active: Mutex<usize>,
    available: Condvar,
}

impl WorkerBudget {
    fn new(limit: usize) -> Self {
        Self {
            limit,
            active: Mutex::new(0),
            available: Condvar::new(),
        }
    }

    fn acquire(&self) -> WorkerPermit<'_> {
        let active = self.active.lock().expect("ワーカー枠のロック");
        let mut active = self
            .available
            .wait_while(active, |count| *count >= self.limit)
            .expect("ワーカー枠のロック");
        *active += 1;
        WorkerPermit(self)
    }
}

struct WorkerPermit<'a>(&'a WorkerBudget);

impl Drop for WorkerPermit<'_> {
    fn drop(&mut self) {
        *self.0.active.lock().expect("ワーカー枠のロック") -= 1;
        self.0.available.notify_one();
    }
}

fn worker_budget() -> &'static WorkerBudget {
    static WORKERS: OnceLock<WorkerBudget> = OnceLock::new();
    WORKERS.get_or_init(|| {
        let available = thread::available_parallelism().map_or(1, usize::from);
        let limit = ["REML_PARALLEL_WORKERS", "REML_PARALLEL_CPU_SLOTS"]
            .into_iter()
            .filter_map(|name| std::env::var(name).ok())
            .map(|value| value.parse::<usize>().unwrap_or(1).max(1))
            .fold(available, usize::min);
        WorkerBudget::new(limit)
    })
}

fn run_ordered<T: Send, E: Send>(
    length: usize,
    budget: &WorkerBudget,
    init: impl Fn(usize) -> Result<T, E> + Sync,
) -> Result<Vec<T>, RunError<E>> {
    let mut values = Vec::new();
    reserve_items(&mut values, length).map_err(RunError::Capacity)?;
    if length == 0 {
        return Ok(values);
    }

    let mut slots = Vec::new();
    reserve_items(&mut slots, length).map_err(RunError::Capacity)?;
    slots.resize_with(length, || None);
    let width = length.div_ceil(length.min(budget.limit));
    let stop = AtomicUsize::new(length);
    thread::scope(|scope| {
        for (worker, range) in slots.chunks_mut(width).enumerate() {
            let init = &init;
            let stop = &stop;
            if thread::Builder::new()
                .spawn_scoped(scope, move || {
                    let _permit = budget.acquire();
                    for (offset, slot) in range.iter_mut().enumerate() {
                        let index = worker * width + offset;
                        if index >= stop.load(Ordering::Acquire) {
                            break;
                        }
                        let value = init(index);
                        if value.is_err() {
                            stop.fetch_min(index, Ordering::AcqRel);
                        }
                        *slot = Some(value);
                    }
                })
                .is_err()
            {
                stop.store(0, Ordering::Release);
                return Err(RunError::Worker);
            }
        }
        Ok(())
    })?;

    // 最初の失敗より前の添字はすべて処理済み。スコープ離脱後に回収する。
    for slot in slots {
        values.push(
            slot.expect("失敗前の添字はすべて実行される")
                .map_err(RunError::Callback)?,
        );
    }
    Ok(values)
}

fn error_value(error: ParallelErrorKind) -> Value {
    unsafe { crate::reml_result_err_payload(crate::reml_adt_new(error as i32, ptr::null_mut())) }
}

fn capacity_error(error: CapacityError) -> Value {
    error_value(match error {
        CapacityError::Overflow => ParallelErrorKind::InvalidSize,
        CapacityError::Allocation => ParallelErrorKind::OutOfMemory,
    })
}

fn run_error(error: RunError<Failure>) -> Value {
    match error {
        RunError::Capacity(error) => capacity_error(error),
        RunError::Worker => error_value(ParallelErrorKind::RuntimeUnavailable),
        RunError::Callback(failure) => failure.restore(),
    }
}

unsafe fn worker_call(callback: &Callback, args: &mut [Value]) -> Result<OwnedValue, Failure> {
    let value = unsafe { callback.call(args) };
    let failure = unsafe { reml_panic_take_task_failure(true) };
    if failure.is_null() {
        Ok(value)
    } else {
        Err(Failure(failure))
    }
}

#[no_mangle]
pub unsafe extern "C" fn reml_std_concurrency_parallel_generate_v1(
    count: i64,
    init: Value,
) -> Value {
    let Ok(length) = usize::try_from(count) else {
        return error_value(ParallelErrorKind::InvalidSize);
    };
    let callback = Callback(init);
    match run_ordered(length, worker_budget(), |index| {
        let argument = OwnedValue(unsafe { crate::reml_box_i64(index as i64) });
        unsafe { worker_call(&callback, &mut [argument.0]) }
    }) {
        Ok(items) => {
            let buffer = super::box_buffer(super::StorageHandle::new(super::Items::Values(items)));
            if buffer.is_null() {
                error_value(ParallelErrorKind::OutOfMemory)
            } else {
                crate::ok_result(buffer)
            }
        }
        Err(error) => run_error(error),
    }
}

#[no_mangle]
pub unsafe extern "C" fn reml_std_concurrency_parallel_reduce_chunks_v1(
    input: Value,
    chunk_size: i64,
    identity: Value,
    map: Value,
    merge: Value,
) -> Value {
    let Ok(size) = usize::try_from(chunk_size) else {
        return error_value(ParallelErrorKind::InvalidSize);
    };
    if size == 0 {
        return error_value(ParallelErrorKind::InvalidSize);
    }
    let Some(values) = (unsafe { BorrowedIntSlice::read(input) }) else {
        return error_value(ParallelErrorKind::InvalidSize);
    };
    let length = values.len();
    let map = Callback(map);
    reduce_ordered(length.div_ceil(size), identity, merge, |index| {
        let start = index * size;
        let chunk = &values[start..start.saturating_add(size).min(length)];
        let mut descriptor = BorrowedIntSlice {
            length: chunk.len() as i64,
            data: chunk.as_ptr(),
        };
        unsafe { worker_call(&map, &mut [ptr::from_mut(&mut descriptor).cast()]) }
    })
}

#[no_mangle]
pub unsafe extern "C" fn reml_std_concurrency_parallel_reduce_range_v1(
    range: Value,
    chunk_size: i64,
    identity: Value,
    map: Value,
    merge: Value,
) -> Value {
    // LLVM の Range<int> は二つの整数を保持する共通のタプル表現。
    let start = unsafe { crate::reml_tuple_get(range, 0) };
    let end = unsafe { crate::reml_tuple_get(range, 1) };
    if start.is_null() || end.is_null() {
        return error_value(ParallelErrorKind::InvalidSize);
    }
    let Some(chunks) = ParallelRangeChunks::new(
        unsafe { crate::reml_unbox_i64(start) },
        unsafe { crate::reml_unbox_i64(end) },
        chunk_size,
    ) else {
        return error_value(ParallelErrorKind::InvalidSize);
    };
    let map = Callback(map);
    reduce_ordered(chunks.count(), identity, merge, |index| {
        let (lo, hi) = chunks.bounds(index);
        let lo = OwnedValue(unsafe { crate::reml_box_i64(lo) });
        let hi = OwnedValue(unsafe { crate::reml_box_i64(hi) });
        unsafe { worker_call(&map, &mut [lo.0, hi.0]) }
    })
}

fn reduce_ordered(
    count: usize,
    identity: Value,
    merge: Value,
    map: impl Fn(usize) -> Result<OwnedValue, Failure> + Sync,
) -> Value {
    let budget = worker_budget();
    let partials = match run_ordered(count, budget, map) {
        Ok(partials) => partials,
        Err(error) => return run_error(error),
    };
    let merge = Callback(merge);
    let mut accum = unsafe { OwnedValue::retain(identity) };
    let _permit = (!partials.is_empty()).then(|| budget.acquire());
    let before = unsafe { crate::reml_panic_generation() };
    for partial in partials {
        accum = unsafe { merge.call(&mut [accum.0, partial.0]) };
        if unsafe { crate::reml_panic_generation() } != before {
            return ptr::null_mut();
        }
    }
    crate::ok_result(accum.into_raw())
}

#[cfg(test)]
mod tests {
    use super::{run_ordered, RunError, WorkerBudget};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Barrier;

    #[test]
    fn ordered_workers_overlap_under_the_cap() {
        let first = Barrier::new(2);
        let active = AtomicUsize::new(0);
        let peak = AtomicUsize::new(0);
        let output = run_ordered(8, &WorkerBudget::new(2), |index| {
            let count = active.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(count, Ordering::SeqCst);
            if index == 0 || index == 4 {
                first.wait();
            }
            active.fetch_sub(1, Ordering::SeqCst);
            Ok::<_, ()>(index)
        });
        assert!(matches!(output, Ok(values) if values == (0..8).collect::<Vec<_>>()));
        assert_eq!(peak.load(Ordering::SeqCst), 2);
        assert_eq!(active.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn simultaneous_calls_share_the_worker_budget() {
        use std::thread;
        use std::time::Duration;

        let budget = WorkerBudget::new(2);
        let callers = Barrier::new(2);
        let active = AtomicUsize::new(0);
        let peak = AtomicUsize::new(0);
        thread::scope(|scope| {
            let run = || {
                callers.wait();
                run_ordered(8, &budget, |_| {
                    let count = active.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(count, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(2));
                    active.fetch_sub(1, Ordering::SeqCst);
                    Ok::<_, ()>(())
                })
            };
            let first = scope.spawn(run);
            let second = run();
            assert!(first.join().expect("並列呼び出しを回収").is_ok());
            assert!(second.is_ok());
        });
        assert!(peak.load(Ordering::SeqCst) <= 2);
        assert_eq!(active.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn earliest_index_failure_joins_workers_and_drops_partial_values() {
        struct Value<'a>(&'a AtomicUsize);
        impl Drop for Value<'_> {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }

        let first = Barrier::new(2);
        let produced = AtomicUsize::new(0);
        let dropped = AtomicUsize::new(0);
        let result = run_ordered(4, &WorkerBudget::new(2), |index| {
            if index == 0 || index == 2 {
                first.wait();
            }
            if index == 1 || index == 2 {
                return Err(index);
            }
            produced.fetch_add(1, Ordering::SeqCst);
            Ok(Value(&dropped))
        });
        assert!(matches!(result, Err(RunError::Callback(1))));
        assert_eq!(produced.load(Ordering::SeqCst), 1);
        assert_eq!(dropped.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn native_generate_releases_produced_values_on_panic() {
        use super::{reml_panic_dispose_task_failure, reml_panic_take_task_failure};
        use super::{reml_std_concurrency_parallel_generate_v1, OwnedValue, Value};
        use std::ptr;

        static PRODUCED: AtomicUsize = AtomicUsize::new(0);
        static RELEASED: AtomicUsize = AtomicUsize::new(0);
        use super::super::tests::reml_closure_new;
        unsafe extern "C" fn release(value: Value) {
            unsafe { drop(Box::from_raw(value.cast::<u8>())) };
            RELEASED.fetch_add(1, Ordering::SeqCst);
        }
        unsafe extern "C" fn initializer(_: Value, _: i64, arguments: *mut Value) -> Value {
            if unsafe { crate::reml_unbox_i64(*arguments) } == 1 {
                let message = "初期化の失敗";
                unsafe {
                    super::super::reml_panic_raise_storage_v1(
                        b"\0".as_ptr(),
                        message.as_ptr(),
                        message.len() as i64,
                    );
                }
                return ptr::null_mut();
            }
            PRODUCED.fetch_add(1, Ordering::SeqCst);
            unsafe {
                crate::reml_foreign_owner_new(
                    Box::into_raw(Box::new(0_u8)).cast(),
                    release as *mut std::ffi::c_void,
                )
            }
        }
        let init = OwnedValue(unsafe {
            reml_closure_new(ptr::null_mut(), initializer as *const std::ffi::c_void)
        });
        assert!(unsafe { reml_std_concurrency_parallel_generate_v1(12, init.0) }.is_null());
        let failure = unsafe { reml_panic_take_task_failure(true) };
        assert!(!failure.is_null());
        unsafe { reml_panic_dispose_task_failure(failure) };
        assert!(PRODUCED.load(Ordering::SeqCst) >= 1);
        assert_eq!(
            PRODUCED.load(Ordering::SeqCst),
            RELEASED.load(Ordering::SeqCst)
        );
    }
}
