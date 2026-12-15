//! TSCの生値だけを供給する対象環境依存の処理。

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CounterError {
    Unsupported,
    PermissionDenied,
    PolicyUnavailable,
}

pub fn rdtsc(allowed: bool) -> Result<u64, CounterError> {
    platform::rdtsc(allowed)
}

pub fn rdtscp(allowed: bool) -> Result<(u64, u32), CounterError> {
    platform::rdtscp(allowed)
}

#[cfg(all(
    feature = "official_native_plugin_export",
    reml_native_plugin_host,
    target_os = "linux",
    target_arch = "x86_64"
))]
mod export {
    use super::{rdtsc, rdtscp, CounterError};
    use reml_contracts::resource_plugin as abi;

    fn status(error: CounterError) -> u32 {
        match error {
            CounterError::Unsupported => abi::COUNTER_UNSUPPORTED,
            CounterError::PermissionDenied => abi::COUNTER_PERMISSION_DENIED,
            CounterError::PolicyUnavailable => abi::COUNTER_FAILED,
        }
    }

    unsafe extern "C" fn read_ticks(ticks: *mut u64) -> u32 {
        if ticks.is_null() {
            return abi::COUNTER_FAILED;
        }
        match rdtsc(true) {
            Ok(value) => {
                unsafe { ticks.write(value) };
                abi::COUNTER_OK
            }
            Err(error) => status(error),
        }
    }

    unsafe extern "C" fn read_ticks_aux(ticks: *mut u64, aux: *mut u32) -> u32 {
        if ticks.is_null() || aux.is_null() {
            return abi::COUNTER_FAILED;
        }
        match rdtscp(true) {
            Ok((value, auxiliary)) => {
                unsafe {
                    ticks.write(value);
                    aux.write(auxiliary);
                }
                abi::COUNTER_OK
            }
            Err(error) => status(error),
        }
    }

    #[no_mangle]
    extern "C" fn reml_hardware_counter_api_v1() -> *const abi::HardwareCounterApiV1 {
        static API: abi::HardwareCounterApiV1 = abi::HardwareCounterApiV1 {
            rdtsc: read_ticks,
            rdtscp: read_ticks_aux,
        };
        &API
    }
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod platform {
    use super::CounterError;
    use std::arch::x86_64::{__cpuid, __rdtscp, _mm_lfence, _rdtsc};

    fn check(allowed: bool, aux: bool) -> Result<(), CounterError> {
        if __cpuid(0).eax < 1
            || __cpuid(1).edx & (1 << 4) == 0
            || (aux
                && (__cpuid(0x8000_0000).eax < 0x8000_0001
                    || __cpuid(0x8000_0001).edx & (1 << 27) == 0))
        {
            return Err(CounterError::Unsupported);
        }
        if !allowed {
            return Err(CounterError::PermissionDenied);
        }
        let mut state: libc::c_int = 0;
        // PR_GET_TSCは現在のスレッドの読み取り権限を返す。
        if unsafe { libc::prctl(libc::PR_GET_TSC, &mut state as *mut libc::c_int) } != 0 {
            return Err(CounterError::PolicyUnavailable);
        }
        if state != libc::PR_TSC_ENABLE {
            return Err(CounterError::PermissionDenied);
        }
        Ok(())
    }

    pub(super) fn rdtsc(allowed: bool) -> Result<u64, CounterError> {
        check(allowed, false)?;
        // x86-64のSSE2と上で確認したTSCを使う。
        Ok(unsafe {
            _mm_lfence();
            let ticks = _rdtsc();
            _mm_lfence();
            ticks
        })
    }

    pub(super) fn rdtscp(allowed: bool) -> Result<(u64, u32), CounterError> {
        check(allowed, true)?;
        let mut aux = 0;
        // 事前確認済みのRDTSCPから、変換を施さずTSC_AUXを受け取る。
        let ticks = unsafe {
            _mm_lfence();
            let ticks = __rdtscp(&mut aux);
            _mm_lfence();
            ticks
        };
        Ok((ticks, aux))
    }
}

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
mod platform {
    use super::CounterError;

    pub(super) fn rdtsc(_: bool) -> Result<u64, CounterError> {
        Err(CounterError::Unsupported)
    }

    pub(super) fn rdtscp(_: bool) -> Result<(u64, u32), CounterError> {
        Err(CounterError::Unsupported)
    }
}

#[cfg(all(test, not(all(target_os = "linux", target_arch = "x86_64"))))]
mod tests {
    use super::*;

    #[test]
    fn returns_unsupported_before_checking_permission_on_other_targets() {
        assert_eq!(rdtsc(true), Err(CounterError::Unsupported));
        assert_eq!(rdtscp(false), Err(CounterError::Unsupported));
    }
}

#[cfg(all(test, target_os = "linux", target_arch = "x86_64"))]
mod linux_tests {
    use super::*;

    fn set_thread_policy(policy: libc::c_int) -> libc::c_int {
        unsafe {
            libc::prctl(
                libc::PR_SET_TSC,
                policy as libc::c_ulong,
                0usize,
                0usize,
                0usize,
            )
        }
    }

    #[test]
    #[ignore = "TSCとRDTSCPを備え、PR_SET_TSCを利用できるLinux x86-64が必要"]
    fn same_cpu_tsc_ticks_and_thread_policy() {
        std::thread::spawn(|| {
            let set_size = std::mem::size_of::<libc::cpu_set_t>();
            let mut available = unsafe { std::mem::zeroed::<libc::cpu_set_t>() };
            assert_eq!(
                unsafe { libc::sched_getaffinity(0, set_size, &mut available) },
                0
            );
            let cpu = (0..libc::CPU_SETSIZE as usize)
                .find(|&cpu| unsafe { libc::CPU_ISSET(cpu, &available) })
                .expect("利用可能なCPUが必要です");
            let mut pinned = unsafe { std::mem::zeroed::<libc::cpu_set_t>() };
            unsafe { libc::CPU_SET(cpu, &mut pinned) };
            assert_eq!(unsafe { libc::sched_setaffinity(0, set_size, &pinned) }, 0);

            let (before, aux) = rdtscp(true).unwrap();
            let between = rdtsc(true).unwrap();
            let (after, subsequent_aux) = rdtscp(true).unwrap();
            assert!(before <= between && between <= after);
            assert_eq!(aux, subsequent_aux);
            assert_eq!(rdtsc(false), Err(CounterError::PermissionDenied));
            assert_eq!(rdtscp(false), Err(CounterError::PermissionDenied));

            // 拒否中は単調時計やログを呼ばず、終了前にこのスレッドの設定を戻す。
            let disabled = set_thread_policy(libc::PR_TSC_SIGSEGV);
            let denied_tsc = rdtsc(true);
            let denied_tscp = rdtscp(true);
            let restored = set_thread_policy(libc::PR_TSC_ENABLE);
            assert_eq!(disabled, 0);
            assert_eq!(restored, 0);
            assert_eq!(denied_tsc, Err(CounterError::PermissionDenied));
            assert_eq!(denied_tscp, Err(CounterError::PermissionDenied));
            assert!(rdtscp(true).unwrap().0 >= after);
            eprintln!("CPU {cpu}: TSC {before} .. {after}, TSC_AUX {aux}");
        })
        .join()
        .unwrap();
    }

    #[cfg(reml_native_plugin_host)]
    #[test]
    #[ignore = "署名済みHardware提供元の公開MIRとトラストストアが必要"]
    fn signed_counter_reports_and_audits_os_denial() {
        use crate::launch_capability_abi::{
            reml_capture_launch_capabilities_v1, reml_release_launch_capabilities_v1,
        };
        use crate::runtime::plugin::{PluginError, PluginInvokeErrorCode};
        use crate::runtime::plugin_public_native;
        use crate::system_plugin_abi::{
            reml_std_system_runtime_bootstrap_native_plugin_v1,
            reml_std_system_runtime_shutdown_native_plugins_v1,
        };
        use reml_contracts::resource_plugin::{HARDWARE_ID, RDTSCP};
        use std::ffi::CString;

        let path = std::env::var_os("REML_TEST_HARDWARE_BOOTSTRAP").expect("公開MIRの起動情報");
        let bootstrap = CString::new(std::fs::read(path).unwrap()).unwrap();
        let launch = crate::with_native_launch_capabilities("hardware@stable".into(), || {
            reml_capture_launch_capabilities_v1()
        });
        assert!(reml_std_system_runtime_bootstrap_native_plugin_v1(
            bootstrap.as_ptr(),
            launch
        ));
        let invoke = || plugin_public_native::invoke(HARDWARE_ID, RDTSCP, &mut Vec::new());
        assert_eq!(invoke().unwrap().unwrap().len(), 12);

        let denial = std::thread::spawn(move || {
            assert_eq!(set_thread_policy(libc::PR_TSC_SIGSEGV), 0);
            let denial = invoke();
            let restored = set_thread_policy(libc::PR_TSC_ENABLE);
            assert_eq!(restored, 0);
            denial
        })
        .join()
        .unwrap();
        assert!(matches!(
            denial,
            Some(Err(PluginError::InvocationFailed {
                code: PluginInvokeErrorCode::NativeCapabilityDenied,
                ..
            }))
        ));
        assert!(crate::capability::CapabilityRegistry::registry()
            .capability_checks()
            .iter()
            .any(|event| {
                event.envelope.metadata["capability.source"] == "linux-thread-tsc"
                    && event.envelope.metadata["capability.error.code"]
                        == PluginInvokeErrorCode::NativeCapabilityDenied.diagnostic_code()
            }));
        assert_eq!(invoke().unwrap().unwrap().len(), 12);
        assert!(reml_std_system_runtime_shutdown_native_plugins_v1());
        reml_release_launch_capabilities_v1(launch);
    }
}
