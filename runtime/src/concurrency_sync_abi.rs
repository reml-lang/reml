//! Private synchronization state, claim and release, and native guard ownership.
use super::{
    dec_ref, inc_ref, p50_foreign_payload, p50_receive_error, p50_sync_deadline_error,
    reml_adt_payload, reml_box_i64, reml_call_propagating, reml_foreign_owner_new,
    reml_is_ctor_tag, reml_result_ok_payload,
};
use crate::runtime::async_scheduler::worker_for_sync_wait;
use std::{
    collections::VecDeque,
    ffi::c_void,
    sync::{
        atomic::{AtomicPtr, Ordering},
        Condvar, Mutex,
    },
    time::Duration,
};
const P50_SEMAPHORE_MAGIC: u64 = 0x5245_4d4c_5345_4d41;
const P50_PERMIT_MAGIC: u64 = 0x5245_4d4c_5045_524d;
const P50_BARRIER_MAGIC: u64 = 0x5245_4d4c_4241_5252;
const P50_MUTEX_MAGIC: u64 = 0x5245_4d4c_4d55_5445;
const P50_MUTEX_GUARD_MAGIC: u64 = 0x5245_4d4c_4d47_5244;
const P50_ONCE_MAGIC: u64 = 0x5245_4d4c_4f4e_4345;
const P50_RW_LOCK_MAGIC: u64 = 0x5245_4d4c_5257_4c4b;
const P50_READ_GUARD_MAGIC: u64 = 0x5245_4d4c_5247_5244;
const P50_WRITE_GUARD_MAGIC: u64 = 0x5245_4d4c_5747_5244;
const SYNC_CAPTURE_MAGIC: u64 = 0x5245_4d4c_5343_4150;

unsafe extern "C" {
    fn reml_native_task_cancel_requested_v1() -> bool;
}

#[derive(Clone, Copy)]
enum Acquisition {
    Wait(*mut c_void),
    Immediate,
}

impl Acquisition {
    fn check(self, operation: &str) -> Result<(), *mut c_void> {
        if let Self::Wait(deadline) = self {
            if unsafe { reml_native_task_cancel_requested_v1() } {
                return Err(unsafe { p50_receive_error(1, &format!("{operation} cancelled")) });
            }
            if let Some(error) = p50_sync_deadline_error(deadline, operation) {
                return Err(error);
            }
        }
        Ok(())
    }
}

struct WaitState<T> {
    value: T,
    waiting: VecDeque<u64>,
    next_ticket: u64,
}

struct WaitQueue<T> {
    state: Mutex<WaitState<T>>,
    changed: Condvar,
}

impl<T> WaitQueue<T> {
    fn new(value: T) -> Self {
        Self {
            state: Mutex::new(WaitState {
                value,
                waiting: VecDeque::new(),
                next_ticket: 0,
            }),
            changed: Condvar::new(),
        }
    }

    fn acquire(
        &self,
        mode: Acquisition,
        operation: &str,
        mut claim: impl FnMut(&mut T) -> bool,
    ) -> Result<bool, *mut c_void> {
        let mut state = self
            .state
            .lock()
            .expect("Reml synchronization state poisoned");
        mode.check(operation)?;
        if state.waiting.is_empty() && claim(&mut state.value) {
            return Ok(true);
        }
        if matches!(mode, Acquisition::Immediate) {
            return Ok(false);
        }

        let _worker = worker_for_sync_wait().map_err(|_| unsafe {
            p50_receive_error(
                12,
                "could not leave a scheduling slot available while waiting",
            )
        })?;
        let ticket = state.next_ticket;
        state.next_ticket = ticket.wrapping_add(1);
        state.waiting.push_back(ticket);
        loop {
            if let Err(error) = mode.check(operation) {
                state.waiting.retain(|queued| *queued != ticket);
                self.changed.notify_all();
                return Err(error);
            }
            if state.waiting.front() == Some(&ticket) && claim(&mut state.value) {
                state.waiting.pop_front();
                self.changed.notify_all();
                return Ok(true);
            }
            // Release wakes waiters directly. The interval also observes task cancellation
            // and monotonic clock providers that advance independently of the resource.
            (state, _) = self
                .changed
                .wait_timeout(state, Duration::from_millis(5))
                .expect("Reml synchronization state poisoned");
        }
    }

    fn release(&self, release: impl FnOnce(&mut T)) {
        let mut state = self
            .state
            .lock()
            .expect("Reml synchronization state poisoned");
        release(&mut state.value);
        self.changed.notify_all();
    }
}

struct RuntimeP50Semaphore {
    magic: u64,
    available: WaitQueue<usize>,
}

struct RuntimeP50Permit {
    _magic: u64,
    semaphore: usize,
    permits: usize,
}

impl Drop for RuntimeP50Permit {
    fn drop(&mut self) {
        let owner = self.semaphore as *mut c_void;
        if let Some(semaphore) = p50_semaphore_from_value(owner) {
            semaphore.available.release(|available| {
                *available += self.permits;
            });
        }
        unsafe { dec_ref(owner) };
    }
}

struct RuntimeP50BarrierInner {
    arrived: usize,
    generation: i64,
}

struct RuntimeP50Barrier {
    magic: u64,
    parties: usize,
    inner: Mutex<RuntimeP50BarrierInner>,
}

struct RuntimeP50MutexInner {
    value: usize,
    locked: bool,
}

struct RuntimeP50Mutex {
    magic: u64,
    inner: WaitQueue<RuntimeP50MutexInner>,
}

impl Drop for RuntimeP50Mutex {
    fn drop(&mut self) {
        let state = self.inner.state.get_mut().expect("P50 mutex poisoned");
        unsafe { dec_ref(state.value.value as *mut c_void) };
    }
}

struct RuntimeP50MutexGuard {
    _magic: u64,
    mutex: usize,
}

impl Drop for RuntimeP50MutexGuard {
    fn drop(&mut self) {
        let owner = self.mutex as *mut c_void;
        if let Some(mutex) = p50_mutex_from_value(owner) {
            mutex.inner.release(|inner| inner.locked = false);
        }
        unsafe { dec_ref(owner) };
    }
}

struct RuntimeP50Once {
    _magic: u64,
    value: usize,
}

impl Drop for RuntimeP50Once {
    fn drop(&mut self) {
        unsafe { dec_ref(self.value as *mut c_void) };
    }
}

struct RuntimeP50RwLockInner {
    value: usize,
    readers: usize,
    writer: bool,
}

struct RuntimeP50RwLock {
    magic: u64,
    inner: WaitQueue<RuntimeP50RwLockInner>,
}

impl Drop for RuntimeP50RwLock {
    fn drop(&mut self) {
        let state = self.inner.state.get_mut().expect("P50 rw-lock poisoned");
        unsafe { dec_ref(state.value.value as *mut c_void) };
    }
}

struct RuntimeP50ReadGuard {
    _magic: u64,
    lock: usize,
}

struct RuntimeP50WriteGuard {
    _magic: u64,
    lock: usize,
}

#[repr(C)]
struct SyncCapture {
    magic: u64,
    owner: AtomicPtr<c_void>,
}

extern "C" fn release_sync_capture(payload: *mut c_void) {
    let capture = unsafe { Box::from_raw(payload.cast::<SyncCapture>()) };
    unsafe { dec_ref(capture.owner.into_inner()) };
}

#[export_name = "reml_sync_capture_new_v1"]
pub extern "C" fn sync_capture_new(owner: *mut c_void) -> *mut c_void {
    let capture = Box::new(SyncCapture {
        magic: SYNC_CAPTURE_MAGIC,
        owner: AtomicPtr::new(owner),
    });
    unsafe {
        reml_foreign_owner_new(
            Box::into_raw(capture).cast(),
            release_sync_capture as *const () as *mut c_void,
        )
    }
}

#[export_name = "reml_sync_capture_take_v1"]
pub extern "C" fn sync_capture_take(capture: *mut c_void) -> *mut c_void {
    let Some(payload) = p50_foreign_payload(capture) else {
        return std::ptr::null_mut();
    };
    let capture = payload.cast::<SyncCapture>();
    if unsafe { (*capture).magic } != SYNC_CAPTURE_MAGIC {
        return std::ptr::null_mut();
    }
    unsafe {
        (*capture)
            .owner
            .swap(std::ptr::null_mut(), Ordering::AcqRel)
    }
}

impl Drop for RuntimeP50WriteGuard {
    fn drop(&mut self) {
        let owner = self.lock as *mut c_void;
        if let Some(lock) = p50_rw_lock_from_value(owner) {
            lock.inner.release(|inner| inner.writer = false);
        }
        unsafe { dec_ref(owner) };
    }
}

impl Drop for RuntimeP50ReadGuard {
    fn drop(&mut self) {
        let owner = self.lock as *mut c_void;
        if let Some(lock) = p50_rw_lock_from_value(owner) {
            lock.inner.release(|inner| inner.readers -= 1);
        }
        unsafe { dec_ref(owner) };
    }
}

extern "C" fn release_p50_semaphore(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeP50Semaphore) });
    }
}

extern "C" fn release_p50_permit(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeP50Permit) });
    }
}

extern "C" fn release_p50_barrier(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeP50Barrier) });
    }
}

extern "C" fn release_p50_mutex(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeP50Mutex) });
    }
}

extern "C" fn release_p50_mutex_guard(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeP50MutexGuard) });
    }
}

extern "C" fn release_p50_once(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeP50Once) });
    }
}

extern "C" fn release_p50_rw_lock(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeP50RwLock) });
    }
}

extern "C" fn release_p50_read_guard(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeP50ReadGuard) });
    }
}

extern "C" fn release_p50_write_guard(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeP50WriteGuard) });
    }
}

fn p50_semaphore_from_value(value: *mut c_void) -> Option<&'static RuntimeP50Semaphore> {
    let payload = p50_foreign_payload(value)? as *mut RuntimeP50Semaphore;
    (unsafe { (*payload).magic } == P50_SEMAPHORE_MAGIC).then(|| unsafe { &*payload })
}

fn p50_mutex_from_value(value: *mut c_void) -> Option<&'static RuntimeP50Mutex> {
    let payload = p50_foreign_payload(value)? as *mut RuntimeP50Mutex;
    (unsafe { (*payload).magic } == P50_MUTEX_MAGIC).then(|| unsafe { &*payload })
}

fn p50_barrier_from_value(value: *mut c_void) -> Option<&'static RuntimeP50Barrier> {
    let payload = p50_foreign_payload(value)? as *mut RuntimeP50Barrier;
    (unsafe { (*payload).magic } == P50_BARRIER_MAGIC).then(|| unsafe { &*payload })
}

fn p50_rw_lock_from_value(value: *mut c_void) -> Option<&'static RuntimeP50RwLock> {
    let payload = p50_foreign_payload(value)? as *mut RuntimeP50RwLock;
    (unsafe { (*payload).magic } == P50_RW_LOCK_MAGIC).then(|| unsafe { &*payload })
}

#[cfg(all(test, not(feature = "metrics")))]
pub(super) fn p50_semaphore_owner(permits: usize) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimeP50Semaphore {
        magic: P50_SEMAPHORE_MAGIC,
        available: WaitQueue::new(permits),
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_p50_semaphore as *mut c_void) }
}

#[cfg(all(test, not(feature = "metrics")))]
pub(super) fn p50_rw_lock_owner(value: *mut c_void) -> *mut c_void {
    unsafe { inc_ref(value) };
    let payload = Box::into_raw(Box::new(RuntimeP50RwLock {
        magic: P50_RW_LOCK_MAGIC,
        inner: WaitQueue::new(RuntimeP50RwLockInner {
            value: value as usize,
            readers: 0,
            writer: false,
        }),
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_p50_rw_lock as *mut c_void) }
}

#[export_name = "reml_std_concurrency_sync_acquire"]
pub extern "C" fn reml_std_concurrency_sync_acquire(
    semaphore: *mut c_void,
    permits: i64,
    deadline: *mut c_void,
) -> *mut c_void {
    acquire_permits(semaphore, permits, Acquisition::Wait(deadline))
}

#[export_name = "reml_std_concurrency_sync_try_acquire"]
pub extern "C" fn reml_std_concurrency_sync_try_acquire(
    semaphore: *mut c_void,
    permits: i64,
) -> *mut c_void {
    acquire_permits(semaphore, permits, Acquisition::Immediate)
}

fn acquire_permits(semaphore: *mut c_void, permits: i64, mode: Acquisition) -> *mut c_void {
    let Ok(permits) = usize::try_from(permits) else {
        return unsafe {
            p50_receive_error(4, "semaphore permits must be positive and representable")
        };
    };
    if permits == 0 {
        return unsafe { p50_receive_error(4, "semaphore permits must be positive") };
    }
    if let Err(error) = mode.check("semaphore acquire") {
        return error;
    }
    let Some(state) = p50_semaphore_from_value(semaphore) else {
        return unsafe { p50_receive_error(9, "invalid semaphore") };
    };
    let acquired = state
        .available
        .acquire(mode, "semaphore acquire", |available| {
            if *available < permits {
                return false;
            }
            *available -= permits;
            true
        });
    acquisition_result(acquired, || permit_owner(semaphore, permits))
}

#[export_name = "reml_std_concurrency_sync_barrier"]
pub extern "C" fn reml_std_concurrency_sync_barrier(parties: i64) -> *mut c_void {
    if parties <= 0 {
        return std::ptr::null_mut();
    }
    let payload = Box::into_raw(Box::new(RuntimeP50Barrier {
        magic: P50_BARRIER_MAGIC,
        parties: parties as usize,
        inner: Mutex::new(RuntimeP50BarrierInner {
            arrived: 0,
            generation: 0,
        }),
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_p50_barrier as *mut c_void) }
}

#[export_name = "reml_std_concurrency_sync_mutex"]
pub extern "C" fn reml_std_concurrency_sync_mutex(value: *mut c_void) -> *mut c_void {
    unsafe { inc_ref(value) };
    let payload = Box::into_raw(Box::new(RuntimeP50Mutex {
        magic: P50_MUTEX_MAGIC,
        inner: WaitQueue::new(RuntimeP50MutexInner {
            value: value as usize,
            locked: false,
        }),
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_p50_mutex as *mut c_void) }
}

#[export_name = "reml_std_concurrency_sync_lock"]
pub extern "C" fn reml_std_concurrency_sync_lock(
    mutex: *mut c_void,
    deadline: *mut c_void,
) -> *mut c_void {
    acquire_mutex(mutex, Acquisition::Wait(deadline))
}

#[export_name = "reml_std_concurrency_sync_try_lock"]
pub extern "C" fn reml_std_concurrency_sync_try_lock(mutex: *mut c_void) -> *mut c_void {
    acquire_mutex(mutex, Acquisition::Immediate)
}

fn acquire_mutex(mutex: *mut c_void, mode: Acquisition) -> *mut c_void {
    if let Err(error) = mode.check("mutex lock") {
        return error;
    }
    let Some(state) = p50_mutex_from_value(mutex) else {
        return unsafe { p50_receive_error(9, "invalid mutex") };
    };
    let acquired = state.inner.acquire(mode, "mutex lock", |inner| {
        if inner.locked {
            return false;
        }
        inner.locked = true;
        true
    });
    acquisition_result(acquired, || mutex_guard_owner(mutex))
}

#[export_name = "reml_std_concurrency_sync_once"]
pub extern "C" fn reml_std_concurrency_sync_once(init: *mut c_void) -> *mut c_void {
    crate::callback::propagating(|| {
        if init.is_null() {
            return std::ptr::null_mut();
        }
        let value = unsafe { crate::callback::call(init, &mut []) };
        if value.is_null() {
            return std::ptr::null_mut();
        }
        once_owned_value(value)
    })
}

#[export_name = "reml_std_concurrency_sync_read"]
pub extern "C" fn reml_std_concurrency_sync_read(
    lock: *mut c_void,
    deadline: *mut c_void,
) -> *mut c_void {
    acquire_rw_lock(lock, Acquisition::Wait(deadline), false)
}

#[export_name = "reml_std_concurrency_sync_try_read"]
pub extern "C" fn reml_std_concurrency_sync_try_read(lock: *mut c_void) -> *mut c_void {
    acquire_rw_lock(lock, Acquisition::Immediate, false)
}

#[export_name = "reml_std_concurrency_sync_rw_lock"]
pub extern "C" fn reml_std_concurrency_sync_rw_lock(value: *mut c_void) -> *mut c_void {
    if value.is_null() {
        return std::ptr::null_mut();
    }
    unsafe { inc_ref(value) };
    let payload = Box::into_raw(Box::new(RuntimeP50RwLock {
        magic: P50_RW_LOCK_MAGIC,
        inner: WaitQueue::new(RuntimeP50RwLockInner {
            value: value as usize,
            readers: 0,
            writer: false,
        }),
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_p50_rw_lock as *mut c_void) }
}

#[export_name = "reml_std_concurrency_sync_semaphore"]
pub extern "C" fn reml_std_concurrency_sync_semaphore(permits: i64) -> *mut c_void {
    let Ok(permits) = usize::try_from(permits) else {
        return unsafe { p50_receive_error(4, "semaphore permits must be non-negative") };
    };
    let payload = Box::into_raw(Box::new(RuntimeP50Semaphore {
        magic: P50_SEMAPHORE_MAGIC,
        available: WaitQueue::new(permits),
    })) as *mut c_void;
    let semaphore =
        unsafe { reml_foreign_owner_new(payload, release_p50_semaphore as *mut c_void) };
    unsafe { reml_result_ok_payload(semaphore) }
}

#[export_name = "reml_std_concurrency_sync_wait"]
pub extern "C" fn reml_std_concurrency_sync_wait(
    barrier: *mut c_void,
    deadline: *mut c_void,
) -> *mut c_void {
    if let Some(error) = p50_sync_deadline_error(deadline, "barrier wait") {
        return error;
    }
    let Some(state) = p50_barrier_from_value(barrier) else {
        return unsafe { p50_receive_error(9, "invalid barrier") };
    };
    let mut inner = state.inner.lock().expect("P50 barrier mutex poisoned");
    let generation = advance_barrier(&mut inner, state.parties);
    drop(inner);
    unsafe { reml_result_ok_payload(generation) }
}

#[export_name = "reml_std_concurrency_sync_write"]
pub extern "C" fn reml_std_concurrency_sync_write(
    lock: *mut c_void,
    deadline: *mut c_void,
) -> *mut c_void {
    acquire_rw_lock(lock, Acquisition::Wait(deadline), true)
}

#[export_name = "reml_std_concurrency_sync_try_write"]
pub extern "C" fn reml_std_concurrency_sync_try_write(lock: *mut c_void) -> *mut c_void {
    acquire_rw_lock(lock, Acquisition::Immediate, true)
}

fn acquire_rw_lock(lock: *mut c_void, mode: Acquisition, write: bool) -> *mut c_void {
    let operation = if write {
        "rw-lock write"
    } else {
        "rw-lock read"
    };
    if let Err(error) = mode.check(operation) {
        return error;
    }
    let Some(state) = p50_rw_lock_from_value(lock) else {
        return unsafe { p50_receive_error(9, "invalid rw-lock") };
    };
    let acquired = state.inner.acquire(mode, operation, |inner| {
        if inner.writer || (write && inner.readers != 0) {
            return false;
        }
        if write {
            inner.writer = true;
        } else {
            inner.readers += 1;
        }
        true
    });
    acquisition_result(acquired, || {
        if write {
            write_guard_owner(lock)
        } else {
            read_guard_owner(lock)
        }
    })
}

fn acquisition_result(
    acquired: Result<bool, *mut c_void>,
    owner: impl FnOnce() -> *mut c_void,
) -> *mut c_void {
    match acquired {
        Ok(true) => unsafe { reml_result_ok_payload(owner()) },
        Ok(false) => unsafe { reml_result_ok_payload(std::ptr::null_mut()) },
        Err(error) => error,
    }
}

#[export_name = "reml_std_concurrency_sync_with_lock"]
pub extern "C" fn reml_std_concurrency_sync_with_lock(
    mutex: *mut c_void,
    deadline: *mut c_void,
    body: *mut c_void,
) -> *mut c_void {
    with_acquired_owner(reml_std_concurrency_sync_lock(mutex, deadline), body)
}

#[export_name = "reml_std_concurrency_sync_with_permit"]
pub extern "C" fn reml_std_concurrency_sync_with_permit(
    semaphore: *mut c_void,
    permits: i64,
    deadline: *mut c_void,
    body: *mut c_void,
) -> *mut c_void {
    with_acquired_owner(
        reml_std_concurrency_sync_acquire(semaphore, permits, deadline),
        body,
    )
}

fn with_acquired_owner(acquired: *mut c_void, body: *mut c_void) -> *mut c_void {
    if unsafe { reml_is_ctor_tag(acquired, 1) } {
        return acquired;
    }
    let mut args = [unsafe { reml_adt_payload(acquired) }];
    let result = unsafe { reml_call_propagating(body, 1, args.as_mut_ptr()) };
    unsafe { dec_ref(acquired) };
    result
}

fn permit_owner(semaphore: *mut c_void, permits: usize) -> *mut c_void {
    unsafe { inc_ref(semaphore) };
    let payload = Box::into_raw(Box::new(RuntimeP50Permit {
        _magic: P50_PERMIT_MAGIC,
        semaphore: semaphore as usize,
        permits,
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_p50_permit as *mut c_void) }
}

fn mutex_guard_owner(mutex: *mut c_void) -> *mut c_void {
    unsafe { inc_ref(mutex) };
    let payload = Box::into_raw(Box::new(RuntimeP50MutexGuard {
        _magic: P50_MUTEX_GUARD_MAGIC,
        mutex: mutex as usize,
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_p50_mutex_guard as *mut c_void) }
}

fn read_guard_owner(lock: *mut c_void) -> *mut c_void {
    unsafe { inc_ref(lock) };
    let payload = Box::into_raw(Box::new(RuntimeP50ReadGuard {
        _magic: P50_READ_GUARD_MAGIC,
        lock: lock as usize,
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_p50_read_guard as *mut c_void) }
}

fn write_guard_owner(lock: *mut c_void) -> *mut c_void {
    unsafe { inc_ref(lock) };
    let payload = Box::into_raw(Box::new(RuntimeP50WriteGuard {
        _magic: P50_WRITE_GUARD_MAGIC,
        lock: lock as usize,
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_p50_write_guard as *mut c_void) }
}

fn advance_barrier(inner: &mut RuntimeP50BarrierInner, parties: usize) -> *mut c_void {
    inner.arrived += 1;
    if inner.arrived == parties {
        inner.arrived = 0;
        inner.generation = inner.generation.saturating_add(1);
    }
    unsafe { reml_box_i64(inner.generation) }
}

fn once_owned_value(value: *mut c_void) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimeP50Once {
        _magic: P50_ONCE_MAGIC,
        value: value as usize,
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_p50_once as *mut c_void) }
}

#[cfg(test)]
mod sync_boundary_tests {
    use super::*;
    use crate::{
        net_field_ptr, reml_adt_payload, reml_is_ctor_tag, reml_object_register_finalizer,
        reml_unbox_i64,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};
    static RELEASED: AtomicUsize = AtomicUsize::new(0);
    extern "C" fn count_release(context: *mut c_void) -> i32 {
        RELEASED.fetch_add(context as usize, Ordering::SeqCst);
        0
    }

    #[test]
    fn sync_capture_can_transfer_or_discard_its_owner_once() {
        let value = unsafe { reml_box_i64(7) };
        let mutex = reml_std_concurrency_sync_mutex(value);
        unsafe { dec_ref(value) };
        for invoke in [false, true] {
            let acquired = reml_std_concurrency_sync_lock(mutex, std::ptr::null_mut());
            let guard = unsafe { reml_adt_payload(acquired) };
            unsafe {
                inc_ref(guard);
                dec_ref(acquired);
            }
            let capture = sync_capture_new(guard);
            if invoke {
                let owner = sync_capture_take(capture);
                assert_eq!(owner, guard);
                assert!(sync_capture_take(capture).is_null());
                unsafe { dec_ref(owner) };
            }
            unsafe { dec_ref(capture) };
            let result = reml_std_concurrency_sync_try_lock(mutex);
            assert!(unsafe { reml_is_ctor_tag(result, 0) && !reml_adt_payload(result).is_null() });
            unsafe { dec_ref(result) };
        }
        unsafe { dec_ref(mutex) };
    }

    #[test]
    fn permit_retains_parent_and_returns_permits_and_releases_last_owner_once() {
        RELEASED.store(0, Ordering::SeqCst);
        let result = reml_std_concurrency_sync_semaphore(1);
        let semaphore = unsafe { reml_adt_payload(result) };
        assert!(unsafe {
            reml_object_register_finalizer(
                semaphore,
                std::ptr::dangling_mut::<c_void>(),
                count_release,
            )
        });
        let permit = reml_std_concurrency_sync_acquire(semaphore, 1, std::ptr::null_mut());
        assert!(unsafe { reml_is_ctor_tag(permit, 0) });
        assert_eq!(
            p50_semaphore_from_value(semaphore)
                .unwrap()
                .available
                .state
                .lock()
                .unwrap()
                .value,
            0
        );
        unsafe {
            inc_ref(semaphore);
            dec_ref(result);
            dec_ref(permit);
        }
        assert_eq!(
            p50_semaphore_from_value(semaphore)
                .unwrap()
                .available
                .state
                .lock()
                .unwrap()
                .value,
            1
        );
        assert_eq!(RELEASED.load(Ordering::SeqCst), 0);
        unsafe { dec_ref(semaphore) };
        assert_eq!(RELEASED.load(Ordering::SeqCst), 1);
        let result = reml_std_concurrency_sync_semaphore(1);
        let semaphore = unsafe { reml_adt_payload(result) };
        assert!(unsafe {
            reml_object_register_finalizer(semaphore, 2usize as *mut c_void, count_release)
        });
        let permit = reml_std_concurrency_sync_acquire(semaphore, 1, std::ptr::null_mut());
        unsafe { dec_ref(result) };
        assert_eq!(RELEASED.load(Ordering::SeqCst), 1);
        unsafe { dec_ref(permit) };
        assert_eq!(RELEASED.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn rw_guard_preserves_exclusivity_parent_lifetime_and_barrier_generation() {
        RELEASED.store(0, Ordering::SeqCst);
        let value = unsafe { reml_box_i64(10) };
        assert!(unsafe {
            reml_object_register_finalizer(value, 4usize as *mut c_void, count_release)
        });
        let lock = reml_std_concurrency_sync_rw_lock(value);
        unsafe { dec_ref(value) };
        let first = reml_std_concurrency_sync_read(lock, std::ptr::null_mut());
        let second = reml_std_concurrency_sync_read(lock, std::ptr::null_mut());
        assert_eq!(
            p50_rw_lock_from_value(lock)
                .unwrap()
                .inner
                .state
                .lock()
                .unwrap()
                .value
                .readers,
            2
        );
        let busy = reml_std_concurrency_sync_try_write(lock);
        assert!(unsafe { reml_is_ctor_tag(busy, 0) && reml_adt_payload(busy).is_null() });
        unsafe {
            dec_ref(busy);
            dec_ref(first)
        };
        assert_eq!(
            p50_rw_lock_from_value(lock)
                .unwrap()
                .inner
                .state
                .lock()
                .unwrap()
                .value
                .readers,
            1
        );
        unsafe { dec_ref(second) };
        let writer = reml_std_concurrency_sync_write(lock, std::ptr::null_mut());
        assert!(unsafe { reml_is_ctor_tag(writer, 0) });
        let blocked = reml_std_concurrency_sync_try_read(lock);
        assert!(unsafe { reml_is_ctor_tag(blocked, 0) && reml_adt_payload(blocked).is_null() });
        unsafe {
            dec_ref(blocked);
            dec_ref(writer)
        };
        let read_again = reml_std_concurrency_sync_read(lock, std::ptr::null_mut());
        assert!(unsafe { reml_is_ctor_tag(read_again, 0) });
        unsafe { dec_ref(lock) };
        assert_eq!(RELEASED.load(Ordering::SeqCst), 0);
        unsafe { dec_ref(read_again) };
        assert_eq!(RELEASED.load(Ordering::SeqCst), 4);
        let barrier = reml_std_concurrency_sync_barrier(2);
        for generation in [0, 1, 1, 2] {
            let result = reml_std_concurrency_sync_wait(barrier, std::ptr::null_mut());
            assert_eq!(
                unsafe { reml_unbox_i64(reml_adt_payload(result)) },
                generation
            );
            unsafe { dec_ref(result) };
        }
        unsafe { dec_ref(barrier) };
    }

    #[test]
    fn sync_acquire_checks_permits_deadline_and_handle_in_order_before_mutation() {
        let expired = crate::p50_deadline_owner(std::time::Duration::ZERO);
        for (permits, kind) in [(0, 4), (1, 2)] {
            let result = reml_std_concurrency_sync_acquire(std::ptr::null_mut(), permits, expired);
            assert!(unsafe { reml_is_ctor_tag(result, 1) });
            assert!(unsafe { reml_is_ctor_tag(net_field_ptr(reml_adt_payload(result), 0), kind) });
            unsafe { dec_ref(result) };
        }
        let result = reml_std_concurrency_sync_semaphore(1);
        let semaphore = unsafe { reml_adt_payload(result) };
        let full = reml_std_concurrency_sync_try_acquire(semaphore, 2);
        assert!(unsafe { reml_is_ctor_tag(full, 0) && reml_adt_payload(full).is_null() });
        assert_eq!(
            p50_semaphore_from_value(semaphore)
                .unwrap()
                .available
                .state
                .lock()
                .unwrap()
                .value,
            1
        );
        unsafe {
            dec_ref(full);
            dec_ref(result);
            dec_ref(expired)
        };
    }

    #[test]
    fn queued_semaphore_requests_and_immediate_acquisition_preserve_fifo() {
        use std::{sync::mpsc, thread, time::Instant};

        let queue = WaitQueue::new(0usize);
        let (send, receive) = mpsc::channel();
        let claim = |available: &mut usize, permits| {
            if *available < permits {
                return false;
            }
            *available -= permits;
            true
        };
        thread::scope(|scope| {
            for (permits, waiting) in [(2, 1), (1, 2)] {
                let send = send.clone();
                let queue = &queue;
                scope.spawn(move || {
                    let deadline = crate::p50_deadline_owner(Duration::from_secs(3));
                    let result = queue.acquire(Acquisition::Wait(deadline), "test", |available| {
                        claim(available, permits)
                    });
                    unsafe { dec_ref(deadline) };
                    assert!(result.unwrap());
                    send.send(permits).unwrap();
                });
                let until = Instant::now() + Duration::from_secs(1);
                while queue.state.lock().unwrap().waiting.len() != waiting {
                    assert!(Instant::now() < until, "request did not enter the queue");
                    thread::yield_now();
                }
            }
            queue.release(|available| *available += 1);
            assert!(!queue
                .acquire(Acquisition::Immediate, "test", |available| {
                    claim(available, 1)
                })
                .unwrap());
            assert!(receive.try_recv().is_err());
            queue.release(|available| *available += 1);
            assert_eq!(receive.recv_timeout(Duration::from_secs(1)).unwrap(), 2);
            queue.release(|available| *available += 1);
            assert_eq!(receive.recv_timeout(Duration::from_secs(1)).unwrap(), 1);
        });
    }
}
