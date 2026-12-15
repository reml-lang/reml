//! 公開CLIが生成した起動情報を用いる、署名済み共有ライブラリの対照。

use super::*;
use crate::launch_capability_abi::{
    reml_capture_launch_capabilities_v1, reml_release_launch_capabilities_v1,
};
use crate::runtime::plugin_public_native;
use crate::system_plugin_abi::{
    reml_std_system_runtime_bootstrap_native_plugin_v1,
    reml_std_system_runtime_shutdown_native_plugins_v1,
};
use crate::time::instant_now;
use std::ffi::CString;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::Duration as Timeout;

const DEADLINE: Timeout = Timeout::from_secs(5);

struct Captured(Sender<()>);

impl Drop for Captured {
    fn drop(&mut self) {
        let _ = self.0.send(());
    }
}

#[test]
#[ignore = "公開CLIが生成したREML_TEST_REALTIME_BOOTSTRAPと試験発行元のトラストストアが必要"]
fn signed_realtime_joins_the_native_worker_and_preserves_host_clock() {
    let payload = std::env::var_os("REML_TEST_REALTIME_BOOTSTRAP").expect("公開MIRの起動情報");
    let payload = CString::new(std::fs::read(payload).expect("起動情報を読む")).unwrap();
    let denied = crate::with_native_launch_capabilities(String::new(), || {
        reml_capture_launch_capabilities_v1()
    });
    assert!(!reml_std_system_runtime_bootstrap_native_plugin_v1(
        payload.as_ptr(),
        denied
    ));
    reml_release_launch_capabilities_v1(denied);
    assert_eq!(
        sleep_precise(Duration::from_seconds(0)),
        Err(RealTimeError::Unsupported)
    );

    let launch = crate::with_native_launch_capabilities("realtime@stable".into(), || {
        reml_capture_launch_capabilities_v1()
    });
    assert!(reml_std_system_runtime_bootstrap_native_plugin_v1(
        payload.as_ptr(),
        launch
    ));
    let resolution =
        plugin_public_native::invoke("core.realtime", "clock_resolution", &mut Vec::new())
            .unwrap()
            .unwrap();
    let nanos = u64::from_le_bytes(resolution.try_into().unwrap());
    assert!((1..=1_000_000_000).contains(&nanos));
    eprintln!("単調時計の分解能 = {nanos} ns");
    assert!(matches!(
        plugin_public_native::invoke("core.realtime", "wait_timer", &mut Vec::new()),
        Some(Err(crate::runtime::plugin::PluginError::InvocationFailed {
            code: crate::runtime::plugin::PluginInvokeErrorCode::EntrypointNotAllowed,
            ..
        }))
    ));

    let interval = Duration::from_millis(2);
    let before = instant_now().unwrap();
    assert!(sleep_precise(interval).unwrap() >= interval);
    assert!(instant_now().unwrap().duration_since(before).unwrap() >= interval);
    assert_eq!(
        sleep_precise(Duration::from_millis(-1)),
        Err(RealTimeError::TimerOverflow)
    );

    let (cancelled_drop, cancelled_dropped) = mpsc::channel();
    let captured = Captured(cancelled_drop);
    let cancelled = create_timer(Duration::from_seconds(60), move |_| {
        drop(captured);
        Err(())
    })
    .unwrap();
    cancelled.cancel().unwrap();
    cancelled.wait().unwrap();
    cancelled_dropped
        .try_recv()
        .expect("取消し済みハンドラーの参照を解放済み");
    cancelled.release().unwrap();
    assert_eq!(cancelled.wait(), Err(RealTimeError::UnknownTimer));

    let (invalid_drop, invalid_dropped) = mpsc::channel();
    let invalid = Captured(invalid_drop);
    assert_eq!(
        create_timer(Duration::from_millis(-1), move |_| {
            drop(invalid);
            Ok(())
        }),
        Err(RealTimeError::TimerOverflow)
    );
    invalid_dropped
        .try_recv()
        .expect("初期化に失敗したハンドラーの参照を解放済み");

    let before = instant_now().unwrap();
    let (started, entered) = mpsc::channel();
    let (resume, wait_for_resume) = mpsc::channel();
    let (active_drop, active_dropped) = mpsc::channel();
    let captured = Captured(active_drop);
    let running = create_timer(Duration::from_seconds(0), move |event| {
        let own_cancel = event.timer_handle.cancel();
        let own_wait = event.timer_handle.wait();
        started
            .send((event, own_cancel, own_wait))
            .map_err(|_| ())?;
        wait_for_resume.recv_timeout(DEADLINE).map_err(|_| ())?;
        drop(captured);
        Ok(())
    })
    .unwrap();
    let (event, own_cancel, own_wait) = entered.recv_timeout(DEADLINE).unwrap();
    assert_eq!(event.timer_handle, running);
    assert_eq!(own_cancel, Ok(()));
    assert_eq!(own_wait, Err(RealTimeError::SelfWait));
    assert!(before <= event.scheduled && event.scheduled <= event.fired_at);
    assert!(event.fired_at <= instant_now().unwrap());
    running.cancel().unwrap();
    assert!(active_dropped.try_recv().is_err());
    let waiter = thread::spawn(move || running.wait());
    resume.send(()).unwrap();
    assert_eq!(waiter.join().unwrap(), Ok(()));
    active_dropped
        .try_recv()
        .expect("実行中だったハンドラーの参照を解放済み");
    running.wait().unwrap();
    running.release().unwrap();

    let failed = create_timer(Duration::from_seconds(0), |_| Err(())).unwrap();
    assert_eq!(failed.wait(), Err(RealTimeError::HandlerFailed));
    assert_eq!(failed.release(), Err(RealTimeError::HandlerFailed));
    assert_eq!(failed.wait(), Err(RealTimeError::UnknownTimer));

    let (shutdown_drop, shutdown_dropped) = mpsc::channel();
    let captured = Captured(shutdown_drop);
    let pending = create_timer(Duration::from_seconds(60), move |_| {
        drop(captured);
        Err(())
    })
    .unwrap();
    assert!(reml_std_system_runtime_shutdown_native_plugins_v1());
    shutdown_dropped
        .try_recv()
        .expect("アンロード前に残る参照を解放済み");
    assert_eq!(pending.wait(), Err(RealTimeError::Unsupported));
    reml_release_launch_capabilities_v1(launch);
}
