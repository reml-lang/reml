use std::convert::TryFrom;
use std::fs;
use std::process as std_process;
use std::sync::{Mutex, OnceLock};

use reml_runtime::{
    capability::registry::{reset_for_tests, CapabilityRegistry},
    path::PathBuf,
    prelude::ensure::IntoDiagnostic,
    runtime::{SignalErrorKind, SignalInfo},
    system::{daemon, env, process, signal},
};
use tempfile::tempdir;

fn system_api_lock() -> std::sync::MutexGuard<'static, ()> {
    static SYSTEM_API_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    SYSTEM_API_LOCK
        .get_or_init(|| Mutex::new(()))
        .lock()
        .expect("system_api lock should not be poisoned")
}

#[test]
fn process_returns_unsupported_when_capability_missing() {
    let _guard = system_api_lock();
    reset_for_tests();
    let registry = CapabilityRegistry::registry();
    registry
        .unregister("process")
        .expect("process should be registered by default");

    let program = PathBuf::try_from("noop").expect("path should be valid");
    let command = process::Command::new(program);
    let err = process::spawn(command, process::SpawnOptions::default())
        .expect_err("missing capability should return an error");
    assert_eq!(err.kind, process::ProcessErrorKind::Unsupported);
    let diagnostic = err.clone().into_diagnostic();
    assert_eq!(diagnostic.code, "system.capability.missing");
}

#[test]
fn signal_returns_unsupported_when_capability_missing() {
    let _guard = system_api_lock();
    reset_for_tests();
    let registry = CapabilityRegistry::registry();
    registry
        .unregister("signal")
        .expect("signal should be registered by default");

    let err = signal::raise(9).expect_err("missing capability should return an error");
    assert_eq!(err.kind, SignalErrorKind::Unsupported);
    let diagnostic = err.clone().into_diagnostic();
    assert_eq!(diagnostic.code, "system.capability.missing");
}

#[test]
fn signal_detail_from_runtime_info_sets_defaults() {
    let _guard = system_api_lock();
    let info = SignalInfo::new(15, Some(42));
    let detail = signal::from_runtime_info(info);
    assert_eq!(detail.info, info);
    assert_eq!(detail.source_pid, Some(42));
    assert!(detail.timestamp.is_some());
    assert!(detail.payload.is_none());
    assert!(detail.raw_code.is_none());
}

#[test]
fn signal_info_preserves_unknown_sender_without_a_sentinel() {
    let info = SignalInfo::new(2, None);
    let detail = signal::from_runtime_info(info);
    assert_eq!(info.sender, None);
    assert_eq!(detail.source_pid, None);
}

#[test]
fn signal_detail_preserves_the_public_json_payload() {
    let info = SignalInfo::new(2, Some(42));
    let payload = serde_json::json!({"reason": "shutdown", "attempt": 3});
    let mut detail = signal::from_runtime_info(info);
    detail.payload = Some(payload.clone());
    assert_eq!(detail.payload, Some(payload));
}

#[test]
fn cloned_signal_detail_and_error_retain_nested_owners_and_private_context() {
    let _guard = system_api_lock();
    reset_for_tests();
    let info = SignalInfo::new(2, Some(42));
    let mut original = signal::from_runtime_info(info);
    original.payload = Some(serde_json::json!({"nested": ["one", "two"]}));
    let mut copied = original.clone();
    copied.payload = Some(serde_json::json!({"nested": ["changed"]}));
    assert_eq!(
        original.payload,
        Some(serde_json::json!({"nested": ["one", "two"]}))
    );

    let registry = CapabilityRegistry::registry();
    registry
        .unregister("signal")
        .expect("signal should be registered by default");
    let error = signal::raise(9).expect_err("missing capability should fail");
    let cloned = error.clone().into_diagnostic();
    assert_eq!(cloned.code, "system.capability.missing");
    assert_eq!(
        cloned.audit_metadata.get("signal.context"),
        Some(&serde_json::Value::String("signal".into()))
    );
    reset_for_tests();
}

#[cfg(unix)]
#[test]
fn signal_send_and_raise_succeed_when_capability_present() {
    let _guard = system_api_lock();
    reset_for_tests();

    let pid = std_process::id() as i64;
    signal::send(pid, 0).expect("signal check send should succeed");
    signal::raise(0).expect("signal check raise should succeed");
}

#[cfg(unix)]
#[test]
fn signal_wait_fails_closed_without_wait_backend() {
    let _guard = system_api_lock();
    reset_for_tests();

    let error = signal::wait(&[0], None).expect_err("unconnected signal wait must fail closed");
    assert_eq!(error.kind, SignalErrorKind::Unsupported);
}

#[test]
fn process_spawn_wait_succeeds_when_capability_present() {
    let _guard = system_api_lock();
    reset_for_tests();

    #[cfg(unix)]
    let program = "/usr/bin/true";
    #[cfg(target_os = "windows")]
    let program = "cmd";
    #[cfg(target_os = "windows")]
    let args = vec!["/C".to_string(), "exit".to_string(), "0".to_string()];
    #[cfg(unix)]
    let args = Vec::new();
    #[cfg(not(any(unix, target_os = "windows")))]
    let args = Vec::new();
    #[cfg(not(any(unix, target_os = "windows")))]
    let program = "noop";

    let program = PathBuf::try_from(program).expect("path should be valid");
    let mut command = process::Command::new(program);
    command.args = args;
    let handle = process::spawn(command, process::SpawnOptions::default())
        .expect("capability があれば spawn できるはず");
    let status = process::wait(handle, None).expect("wait should succeed");
    assert_eq!(status, 0);
}

#[test]
fn process_spawn_rejects_unconnected_command_and_option_fields_before_launch() {
    let _guard = system_api_lock();
    reset_for_tests();

    let program = PathBuf::try_from("definitely-not-launched").expect("path should be valid");
    let mut command = process::Command::new(program.clone());
    command.cwd = Some(PathBuf::try_from(".").expect("cwd should be valid"));
    let error = process::spawn(command, process::SpawnOptions::default())
        .expect_err("cwd must not be silently ignored");
    assert_eq!(error.kind, process::ProcessErrorKind::Unsupported);
    assert!(error.message.contains("cwd"));

    let mut command = process::Command::new(program.clone());
    command.env = Some(std::collections::BTreeMap::from([(
        "REML_TEST".to_string(),
        "1".to_string(),
    )]));
    let error = process::spawn(command, process::SpawnOptions::default())
        .expect_err("env must not be silently ignored");
    assert_eq!(error.kind, process::ProcessErrorKind::Unsupported);
    assert!(error.message.contains("env"));

    let command = process::Command::new(program);
    let options = process::SpawnOptions {
        detach: true,
        ..process::SpawnOptions::default()
    };
    let error = process::spawn(command, options).expect_err("detach must fail closed");
    assert_eq!(error.kind, process::ProcessErrorKind::Unsupported);
    assert!(error.message.contains("detach"));
}

#[test]
fn process_spawn_rejects_invalid_program_and_argv_before_platform_bridge() {
    let _guard = system_api_lock();
    reset_for_tests();

    for command in [
        process::Command::new(PathBuf::from_std(std::path::PathBuf::new())),
        process::Command::new(PathBuf::from_std(std::path::PathBuf::from("bad\0program"))),
        {
            let mut command = process::Command::new(
                PathBuf::try_from("definitely-not-launched").expect("path should be valid"),
            );
            command.args = vec!["bad\0argument".to_string()];
            command
        },
    ] {
        let error = process::spawn(command, process::SpawnOptions::default())
            .expect_err("invalid native process string must fail before launch");
        assert_eq!(error.kind, process::ProcessErrorKind::SpawnFailed);
        assert_eq!(
            error.context.as_deref(),
            Some("platform.system.process.spawn")
        );
    }
}

#[cfg(unix)]
#[test]
fn daemon_write_pid_file_writes_expected_pid() {
    let _guard = system_api_lock();
    let dir = tempdir().expect("tempdir should be created");
    let pid_path = dir.path().join("reml.pid");
    let path =
        PathBuf::try_from(pid_path.to_string_lossy().as_ref()).expect("path should be valid");

    daemon::write_pid_file(path, 4242).expect("write_pid_file should succeed on unix");
    let body = fs::read_to_string(pid_path).expect("pid file should be readable");
    assert_eq!(body, "4242\n");
}

#[cfg(unix)]
#[test]
fn daemonize_fails_closed_without_process_detach_backend() {
    let _guard = system_api_lock();
    let dir = tempdir().expect("tempdir should be created");
    let pid_path = dir.path().join("daemonized.pid");
    let config = daemon::DaemonOptions {
        name: "reml-daemon-test".to_string(),
        pid_file: Some(
            PathBuf::try_from(pid_path.to_string_lossy().as_ref()).expect("path should be valid"),
        ),
        working_dir: None,
    };

    let error = daemon::daemonize(config).expect_err("partial daemonize must not report success");
    assert_eq!(error.kind, daemon::DaemonErrorKind::Unsupported);
    assert!(
        !pid_path.exists(),
        "daemonize failure must not write a pid file"
    );
}

#[cfg(target_os = "windows")]
#[test]
fn daemonize_returns_unsupported_on_windows() {
    let _guard = system_api_lock();
    let config = daemon::DaemonOptions {
        name: "reml-daemon-test".to_string(),
        pid_file: None,
        working_dir: None,
    };
    let err = daemon::daemonize(config).expect_err("windows should be unsupported");
    assert_eq!(err.kind, daemon::DaemonErrorKind::Unsupported);
}

#[test]
fn daemon_rejects_invalid_config_before_side_effect() {
    let _guard = system_api_lock();
    let error = daemon::daemonize(daemon::DaemonOptions {
        name: "   ".to_string(),
        pid_file: None,
        working_dir: None,
    })
    .expect_err("empty daemon name must be rejected");
    assert_eq!(error.kind, daemon::DaemonErrorKind::InvalidConfig);
}

#[cfg(unix)]
#[test]
fn daemon_write_pid_file_classifies_non_permission_io_failure() {
    let _guard = system_api_lock();
    let dir = tempdir().expect("tempdir should be created");
    let path = PathBuf::try_from(dir.path().to_string_lossy().as_ref())
        .expect("directory path should be valid");
    let error =
        daemon::write_pid_file(path, 4242).expect_err("writing the pid into a directory must fail");
    assert_eq!(error.kind, daemon::DaemonErrorKind::IoFailure);
}

#[test]
fn environment_rejects_unrepresentable_key_and_value_without_panicking() {
    let _guard = system_api_lock();
    for key in ["", "A=B", "A\0B"] {
        let error = env::get_env(key).expect_err("invalid key must fail before std::env");
        assert_eq!(error.kind, env::EnvErrorKind::IoFailure);
        assert_eq!(error.key.as_deref(), Some(key));
    }
    let error = env::set_env("REML_P12A03_INVALID_VALUE", "bad\0value")
        .expect_err("NUL value must fail before std::env");
    assert_eq!(error.kind, env::EnvErrorKind::InvalidEncoding);
    assert_eq!(error.key.as_deref(), Some("REML_P12A03_INVALID_VALUE"));
}

#[cfg(unix)]
#[test]
fn environment_reports_invalid_native_encoding() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let _guard = system_api_lock();
    let key = "REML_P12A03_INVALID_UTF8";
    std::env::set_var(key, OsString::from_vec(vec![0xff, 0xfe]));
    let error = env::get_env(key).expect_err("invalid UTF-8 must be classified");
    std::env::remove_var(key);
    assert_eq!(error.kind, env::EnvErrorKind::InvalidEncoding);
    assert_eq!(error.key.as_deref(), Some(key));
}
