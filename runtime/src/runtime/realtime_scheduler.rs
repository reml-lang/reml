//! 現在のOSスレッドを対象にしたスケジューラー設定と復元。

use std::panic::{catch_unwind, AssertUnwindSafe};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SchedulingPolicy {
    Normal,
    Fifo,
    RoundRobin,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SchedulerError {
    Unsupported,
    PermissionDenied,
    InvalidPriority,
    System(i32),
}

#[derive(Debug, Eq, PartialEq)]
pub enum ScopeError<E> {
    Setup(SchedulerError),
    Body(E),
    Restore(SchedulerError),
    BodyAndRestore {
        body: E,
        restore: SchedulerError,
    },
    Panicked {
        message: String,
        restore: Option<SchedulerError>,
    },
}

pub fn with_scheduler<T, E>(
    policy: SchedulingPolicy,
    priority: i32,
    body: impl FnOnce() -> Result<T, E>,
) -> Result<T, ScopeError<E>> {
    scoped(|| platform::set_current(policy, priority), body)
}

fn scoped<T, E, Restore>(
    setup: impl FnOnce() -> Result<Restore, SchedulerError>,
    body: impl FnOnce() -> Result<T, E>,
) -> Result<T, ScopeError<E>>
where
    Restore: FnOnce() -> Result<(), SchedulerError>,
{
    let restore = setup().map_err(ScopeError::Setup)?;
    let result = catch_unwind(AssertUnwindSafe(body));
    let restored = restore();
    match (result, restored) {
        (Ok(Ok(value)), Ok(())) => Ok(value),
        (Ok(Err(body)), Ok(())) => Err(ScopeError::Body(body)),
        (Ok(Ok(_)), Err(restore)) => Err(ScopeError::Restore(restore)),
        (Ok(Err(body)), Err(restore)) => Err(ScopeError::BodyAndRestore { body, restore }),
        (Err(panic), restored) => Err(ScopeError::Panicked {
            message: panic
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| panic.downcast_ref::<&str>().copied())
                .unwrap_or("スケジューラー範囲の本体がpanicした")
                .to_owned(),
            restore: restored.err(),
        }),
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod platform {
    use super::{SchedulerError, SchedulingPolicy};

    pub(super) fn set_current(
        policy: SchedulingPolicy,
        priority: i32,
    ) -> Result<impl FnOnce() -> Result<(), SchedulerError>, SchedulerError> {
        if policy == SchedulingPolicy::Normal && priority != 0 {
            return Err(SchedulerError::InvalidPriority);
        }
        let policy = match policy {
            SchedulingPolicy::Normal => libc::SCHED_OTHER,
            SchedulingPolicy::Fifo => libc::SCHED_FIFO,
            SchedulingPolicy::RoundRobin => libc::SCHED_RR,
        };
        let thread = unsafe { libc::pthread_self() };
        let (original_policy, original) = snapshot(thread)?;
        let mut requested = original;
        requested.sched_priority = priority;
        check(unsafe { libc::pthread_setschedparam(thread, policy, &requested) })?;
        Ok(move || {
            check(unsafe { libc::pthread_setschedparam(thread, original_policy, &original) })
        })
    }

    pub(super) fn snapshot(
        thread: libc::pthread_t,
    ) -> Result<(i32, libc::sched_param), SchedulerError> {
        let mut original_policy = 0;
        let mut original = std::mem::MaybeUninit::<libc::sched_param>::uninit();
        check(unsafe {
            libc::pthread_getschedparam(thread, &mut original_policy, original.as_mut_ptr())
        })?;
        let original = unsafe { original.assume_init() };
        Ok((original_policy, original))
    }

    fn check(error: i32) -> Result<(), SchedulerError> {
        match error {
            0 => Ok(()),
            libc::EPERM | libc::EACCES => Err(SchedulerError::PermissionDenied),
            libc::EINVAL => Err(SchedulerError::InvalidPriority),
            libc::ENOTSUP | libc::ENOSYS => Err(SchedulerError::Unsupported),
            value => Err(SchedulerError::System(value)),
        }
    }
}

#[cfg(windows)]
mod platform {
    use super::{SchedulerError, SchedulingPolicy};
    use std::io;
    use std::os::windows::io::RawHandle;

    const THREAD_PRIORITY_NORMAL: i32 = 0;
    const THREAD_PRIORITY_ERROR_RETURN: i32 = i32::MAX;
    const ERROR_ACCESS_DENIED: i32 = 5;
    const ERROR_PRIVILEGE_NOT_HELD: i32 = 1314;
    const ERROR_GEN_FAILURE: i32 = 31;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> RawHandle;
        fn GetThreadPriority(thread: RawHandle) -> i32;
        fn SetThreadPriority(thread: RawHandle, priority: i32) -> i32;
    }

    pub(super) fn set_current(
        policy: SchedulingPolicy,
        priority: i32,
    ) -> Result<impl FnOnce() -> Result<(), SchedulerError>, SchedulerError> {
        if policy != SchedulingPolicy::Normal {
            return Err(SchedulerError::Unsupported);
        }
        if priority != 0 {
            return Err(SchedulerError::InvalidPriority);
        }
        let thread = unsafe { GetCurrentThread() };
        let original = snapshot(thread)?;
        set_priority(thread, THREAD_PRIORITY_NORMAL)?;
        Ok(move || set_priority(thread, original))
    }

    fn snapshot(thread: RawHandle) -> Result<i32, SchedulerError> {
        let priority = unsafe { GetThreadPriority(thread) };
        if priority == THREAD_PRIORITY_ERROR_RETURN {
            Err(last_error())
        } else {
            Ok(priority)
        }
    }

    fn set_priority(thread: RawHandle, priority: i32) -> Result<(), SchedulerError> {
        if unsafe { SetThreadPriority(thread, priority) } == 0 {
            Err(last_error())
        } else {
            Ok(())
        }
    }

    fn last_error() -> SchedulerError {
        match io::Error::last_os_error()
            .raw_os_error()
            .unwrap_or(ERROR_GEN_FAILURE)
        {
            ERROR_ACCESS_DENIED | ERROR_PRIVILEGE_NOT_HELD => SchedulerError::PermissionDenied,
            value => SchedulerError::System(value),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::super::{with_scheduler, ScopeError};
        use super::*;

        #[test]
        fn normal_policy_restores_the_windows_thread_priority() {
            const THREAD_PRIORITY_BELOW_NORMAL: i32 = -1;
            let thread = unsafe { GetCurrentThread() };
            let original = snapshot(thread).unwrap();
            set_priority(thread, THREAD_PRIORITY_BELOW_NORMAL).unwrap();

            assert_eq!(
                with_scheduler(SchedulingPolicy::Normal, 0, || {
                    assert_eq!(snapshot(thread).unwrap(), THREAD_PRIORITY_NORMAL);
                    with_scheduler(SchedulingPolicy::Normal, 0, || {
                        assert_eq!(snapshot(thread).unwrap(), THREAD_PRIORITY_NORMAL);
                        Ok::<_, ()>(())
                    })
                    .unwrap();
                    assert_eq!(snapshot(thread).unwrap(), THREAD_PRIORITY_NORMAL);
                    Err::<(), _>("本体の失敗")
                }),
                Err(ScopeError::Body("本体の失敗"))
            );
            assert_eq!(snapshot(thread).unwrap(), THREAD_PRIORITY_BELOW_NORMAL);
            assert_eq!(
                with_scheduler(SchedulingPolicy::Normal, 0, || -> Result<(), ()> {
                    panic!("本体のパニック");
                }),
                Err(ScopeError::Panicked {
                    message: "本体のパニック".into(),
                    restore: None,
                })
            );
            assert_eq!(snapshot(thread).unwrap(), THREAD_PRIORITY_BELOW_NORMAL);
            set_priority(thread, original).unwrap();
        }

        #[test]
        fn rejects_policies_without_a_windows_equivalent_before_running_body() {
            for (policy, priority, error) in [
                (SchedulingPolicy::Fifo, 1, SchedulerError::Unsupported),
                (SchedulingPolicy::RoundRobin, 1, SchedulerError::Unsupported),
                (SchedulingPolicy::Normal, 1, SchedulerError::InvalidPriority),
            ] {
                assert_eq!(
                    with_scheduler(policy, priority, || -> Result<(), ()> {
                        panic!("設定失敗後に本体が実行されました");
                    }),
                    Err(ScopeError::Setup(error))
                );
            }
        }
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
mod platform {
    use super::{SchedulerError, SchedulingPolicy};

    pub(super) fn set_current(
        _: SchedulingPolicy,
        _: i32,
    ) -> Result<fn() -> Result<(), SchedulerError>, SchedulerError> {
        Err(SchedulerError::Unsupported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn normal_failure_and_cancellation_restore_before_return() {
        let current = Cell::new(0);
        for outcome in [Ok("done"), Err("body"), Err("cancelled")] {
            let result = scoped(
                || {
                    current.set(1);
                    Ok(|| {
                        current.set(0);
                        Ok(())
                    })
                },
                || {
                    assert_eq!(current.get(), 1);
                    outcome
                },
            );
            assert_eq!(result, outcome.map_err(ScopeError::Body));
            assert_eq!(current.get(), 0);
        }
    }

    #[test]
    fn original_and_restoration_failures_are_both_reported() {
        let setup = || Ok(|| Err(SchedulerError::PermissionDenied));
        assert_eq!(
            scoped(setup, || Err::<(), _>("original")),
            Err(ScopeError::BodyAndRestore {
                body: "original",
                restore: SchedulerError::PermissionDenied,
            })
        );
        assert_eq!(
            scoped(setup, || -> Result<(), ()> { panic!("original") }),
            Err(ScopeError::Panicked {
                message: "original".into(),
                restore: Some(SchedulerError::PermissionDenied),
            })
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "現在のスレッドにFIFO・RRを設定できるLinux権限が必要"]
    fn privileged_linux_policies_restore_the_calling_thread() {
        let thread = unsafe { libc::pthread_self() };
        let (original, params) = platform::snapshot(thread).unwrap();
        for (policy, native) in [
            (SchedulingPolicy::Fifo, libc::SCHED_FIFO),
            (SchedulingPolicy::RoundRobin, libc::SCHED_RR),
        ] {
            let priority = unsafe { libc::sched_get_priority_min(native) };
            assert!(priority > 0);
            let check_active = || {
                let (active, active_params) = platform::snapshot(thread).unwrap();
                assert_eq!(active, native);
                assert_eq!(active_params.sched_priority, priority);
            };
            for outcome in [Ok(()), Err("本体の失敗"), Err("取消し")] {
                assert_eq!(
                    with_scheduler(policy, priority, || {
                        check_active();
                        outcome
                    }),
                    outcome.map_err(ScopeError::Body)
                );
                let (restored, restored_params) = platform::snapshot(thread).unwrap();
                assert_eq!(
                    (restored, restored_params.sched_priority),
                    (original, params.sched_priority)
                );
            }
            assert_eq!(
                with_scheduler(policy, priority, || -> Result<(), ()> {
                    check_active();
                    panic!("本体のパニック");
                }),
                Err(ScopeError::Panicked {
                    message: "本体のパニック".into(),
                    restore: None,
                })
            );
            let (restored, restored_params) = platform::snapshot(thread).unwrap();
            assert_eq!(
                (restored, restored_params.sched_priority),
                (original, params.sched_priority)
            );
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn normal_policy_is_applied_to_the_calling_macos_thread_and_restored() {
        let thread = unsafe { libc::pthread_self() };
        let (policy, params) = platform::snapshot(thread).unwrap();
        assert_eq!(policy, libc::SCHED_OTHER);
        let current = std::thread::current().id();
        assert_eq!(
            with_scheduler(SchedulingPolicy::Normal, 1, || Ok::<_, ()>(())),
            Err(ScopeError::Setup(SchedulerError::InvalidPriority))
        );
        with_scheduler(SchedulingPolicy::Normal, 0, || {
            assert_eq!(std::thread::current().id(), current);
            let (active, active_params) = platform::snapshot(thread).unwrap();
            assert_eq!(active, libc::SCHED_OTHER);
            assert_eq!(active_params.sched_priority, 0);
            Err::<(), _>("cancelled")
        })
        .unwrap_err();
        let (restored, restored_params) = platform::snapshot(thread).unwrap();
        assert_eq!(
            (restored, restored_params.sched_priority),
            (policy, params.sched_priority)
        );
    }
}
