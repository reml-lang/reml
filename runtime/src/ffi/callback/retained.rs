//! 同じスレッドの C イベントループに保持されるコールバック。

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::ptr;
use std::sync::Mutex;
use std::thread::{self, ThreadId};

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Starting,
    Active,
    CloseRequested,
    Closed,
}

struct Registration {
    closure: usize,
    thread: ThreadId,
    state: State,
    in_flight: usize,
}

impl Drop for Registration {
    fn drop(&mut self) {
        unsafe { crate::dec_ref(ptr::with_exposed_provenance_mut(self.closure)) };
    }
}

struct Registry {
    next: usize,
    registrations: BTreeMap<usize, Registration>,
}

static REGISTRY: Mutex<Registry> = Mutex::new(Registry {
    next: 1,
    registrations: BTreeMap::new(),
});

fn with_registry<T>(apply: impl FnOnce(&mut Registry) -> T) -> T {
    apply(&mut REGISTRY.lock().unwrap_or_else(|error| error.into_inner()))
}

fn current(registry: &mut Registry, token: *mut c_void) -> Option<&mut Registration> {
    registry
        .registrations
        .get_mut(&token.addr())
        .filter(|entry| entry.thread == thread::current().id())
}

/// 受け入れを待つ登録を作る。C アダプターが使うトークンは逆参照できない。
pub(crate) unsafe fn prepare(owner: *mut c_void) -> *mut c_void {
    let Some(callback) = (unsafe { super::payload(owner).as_ref() }) else {
        return ptr::null_mut();
    };
    if callback.thread != thread::current().id()
        || callback.signature.result.is_some()
        || !callback.signature.params.is_empty()
    {
        return ptr::null_mut();
    }
    let state = callback.lock();
    let Some(callback) = state.as_ref() else {
        return ptr::null_mut();
    };
    with_registry(|registry| {
        let id = registry.next;
        let Some(next) = id.checked_add(1) else {
            return ptr::null_mut();
        };
        registry.next = next;
        unsafe { crate::inc_ref(callback.closure) };
        registry.registrations.insert(
            id,
            Registration {
                closure: callback.closure.expose_provenance(),
                thread: thread::current().id(),
                state: State::Starting,
                in_flight: 0,
            },
        );
        ptr::without_provenance_mut(id)
    })
}

pub(crate) fn finish_registration(token: *mut c_void) {
    let removed = with_registry(|registry| {
        if current(registry, token).is_some_and(|entry| entry.state == State::Starting) {
            registry.registrations.remove(&token.addr())
        } else {
            None
        }
    });
    drop(removed);
}

/// C 側の登録に成功し、以降トークンを保持する場合にだけ呼ぶ。
#[no_mangle]
pub extern "C" fn reml_retained_callback_accept_v1(token: *mut c_void) -> bool {
    with_registry(|registry| {
        let Some(entry) = current(registry, token).filter(|entry| entry.state == State::Starting)
        else {
            return false;
        };
        entry.state = State::Active;
        true
    })
}

/// 新規通知を止める。実行中の通知からも要求できる。
#[no_mangle]
pub extern "C" fn reml_retained_callback_request_close_v1(token: *mut c_void) -> bool {
    with_registry(|registry| {
        let Some(entry) = current(registry, token)
            .filter(|entry| matches!(entry.state, State::Active | State::CloseRequested))
        else {
            return false;
        };
        entry.state = State::CloseRequested;
        true
    })
}

#[no_mangle]
pub extern "C" fn reml_retained_callback_ready_to_close_v1(token: *mut c_void) -> bool {
    with_registry(|registry| {
        current(registry, token)
            .is_some_and(|entry| entry.state == State::CloseRequested && entry.in_flight == 0)
    })
}

/// C がトークンを手放したと確認できた時点で呼ぶ。完了は一度だけ受け付ける。
#[no_mangle]
pub extern "C" fn reml_retained_callback_closed_v1(token: *mut c_void) -> bool {
    let (closed, removed) = with_registry(|registry| {
        let Some(entry) =
            current(registry, token).filter(|entry| entry.state == State::CloseRequested)
        else {
            return (false, None);
        };
        entry.state = State::Closed;
        let removed = (entry.in_flight == 0)
            .then(|| registry.registrations.remove(&token.addr()))
            .flatten();
        (true, removed)
    });
    drop(removed);
    closed
}

/// 0 は通知を見送った場合、1 は正常に復帰、2 は panic を隔離して終了を要求した場合。
#[no_mangle]
pub extern "C" fn reml_retained_callback_invoke_v1(token: *mut c_void) -> i32 {
    let closure = with_registry(|registry| {
        let entry = current(registry, token).filter(|entry| entry.state == State::Active)?;
        entry.in_flight = entry.in_flight.checked_add(1)?;
        Some(ptr::with_exposed_provenance_mut(entry.closure))
    });
    let Some(closure) = closure else {
        return 0;
    };
    let mut returned = ptr::null_mut();
    let ok = unsafe {
        super::reml_callback_call_isolated_v1(closure, 0, ptr::null_mut(), &mut returned)
    };
    if ok {
        unsafe { crate::dec_ref(returned) };
    } else {
        unsafe { super::reml_std_system_audit_emit_effect(c"ffi.callback.call_failed".as_ptr()) };
    }
    let removed = with_registry(|registry| {
        let entry = current(registry, token).expect("実行中のコールバック登録");
        entry.in_flight -= 1;
        if !ok && entry.state == State::Active {
            entry.state = State::CloseRequested;
        }
        if entry.state == State::Closed && entry.in_flight == 0 {
            registry.registrations.remove(&token.addr())
        } else {
            None
        }
    });
    drop(removed);
    if ok {
        1
    } else {
        2
    }
}
