use reml_frontend::pipeline::{AuditEmitter, PipelineDescriptor, PipelineFailure, PipelineOutcome};
use serde_json::Value;
use std::path::Path;
use uuid::Uuid;

fn descriptor() -> PipelineDescriptor {
    PipelineDescriptor::new(
        Path::new("examples/demo.reml"),
        Uuid::nil(),
        "Check",
        "Reporting",
        "reml_frontend",
        "reml_frontend demo.reml",
        "4.0.0-alpha",
    )
}

#[test]
fn pipeline_audit_emits_expected_events() {
    let mut emitter = AuditEmitter::new(Vec::<u8>::new(), true);
    let desc = descriptor();
    emitter.pipeline_started(&desc, None).expect("start event");
    let outcome = PipelineOutcome::success(1, 0, "success");
    emitter
        .pipeline_completed(&desc, &outcome, None)
        .expect("completion event");
    let failure = PipelineFailure::new("cli.pipeline.failure", "boom", "error");
    emitter
        .pipeline_failed(&desc, &failure, None)
        .expect("failure event");
    let output = String::from_utf8(emitter.into_inner().unwrap()).expect("utf8");
    let lines: Vec<_> = output.lines().collect();
    assert_eq!(lines.len(), 3);

    let started: Value = serde_json::from_str(lines[0]).expect("json");
    assert_eq!(
        started["envelope"]["metadata"]["event.kind"],
        "pipeline_started"
    );

    let completed: Value = serde_json::from_str(lines[1]).expect("json");
    assert_eq!(
        completed["envelope"]["metadata"]["pipeline.outcome"],
        "success"
    );
    assert_eq!(completed["envelope"]["metadata"]["pipeline.count"], 1);

    let failed: Value = serde_json::from_str(lines[2]).expect("json");
    assert_eq!(
        failed["envelope"]["metadata"]["error.code"],
        "cli.pipeline.failure"
    );
}

#[test]
fn pipeline_accepts_runtime_facade_config_values() {
    use reml_runtime::config::{
        ConfigCompatibility, ConfigCompatibilitySource, ConfigFormat, ResolvedConfigCompatibility,
    };

    let mut resolved = ResolvedConfigCompatibility {
        format: ConfigFormat::Json,
        source: ConfigCompatibilitySource::Default,
        profile_label: None,
        compatibility: ConfigCompatibility::strict_json(),
        sources: Default::default(),
        stage: reml_runtime_core::stage::StageId::Stable,
    };
    let mut emitter = AuditEmitter::new(Vec::<u8>::new(), true);
    emitter
        .config_compat_changed(&descriptor(), &resolved)
        .unwrap();
    resolved.source = ConfigCompatibilitySource::Cli;
    emitter
        .config_compat_changed(&descriptor(), &resolved)
        .unwrap();
    let output = String::from_utf8(emitter.into_inner().unwrap()).unwrap();
    let lines: Vec<_> = output.lines().collect();
    assert_eq!(lines.len(), 1);
    let event: Value = serde_json::from_str(lines[0]).unwrap();
    let metadata = &event["envelope"]["metadata"];
    assert_eq!(metadata["event.kind"], "config_compat_changed");
    assert_eq!(metadata["config.source"], "cli");
    assert_eq!(metadata["config.profile"], "cli");
    assert_eq!(metadata["config.format"], "json");
    assert_eq!(
        metadata["config.compatibility"],
        serde_json::to_value(resolved.compatibility).unwrap()
    );
}

#[test]
fn pipeline_rejects_invalid_runtime_facade_event_before_writing() {
    use reml_runtime::audit::{AuditEnvelope, AuditEvent};

    let event = AuditEvent::new(
        "2026-10-05T00:00:00Z".to_string(),
        AuditEnvelope::from_parts(Default::default(), None, None, None),
    );
    assert!(event.validate().is_err());
    let mut emitter = AuditEmitter::new(Vec::<u8>::new(), true);
    let error = emitter.emit_external_event(&event).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
    assert!(emitter.into_inner().unwrap().is_empty());

    let mut disabled = AuditEmitter::new(Vec::<u8>::new(), false);
    disabled.emit_external_event(&event).unwrap();
    assert!(disabled.into_inner().is_none());
}

#[test]
fn pipeline_propagates_writer_failure_for_runtime_facade_event() {
    use reml_runtime::audit::AuditEvent;
    use std::io::{self, Write};

    struct FailingWriter;
    impl Write for FailingWriter {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "監査出力先が閉じている",
            ))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let mut source = AuditEmitter::new(Vec::<u8>::new(), true);
    source.pipeline_started(&descriptor(), None).unwrap();
    let event: AuditEvent = serde_json::from_slice(&source.into_inner().unwrap()).unwrap();
    let mut emitter = AuditEmitter::new(FailingWriter, true);
    let error = emitter.emit_external_event(&event).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
    assert_eq!(error.to_string(), "監査出力先が閉じている");
}
