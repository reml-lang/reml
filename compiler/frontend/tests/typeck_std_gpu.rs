//! `std.gpu` の型検査。成果物の解決なしで使え、借用、所有権、効果を守ることを確かめる。
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn check(source: &str) -> TypecheckReport {
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default())
}

fn assert_rejected(source: &str, expected: &str) {
    let report = check(source);
    assert!(
        report.violations.iter().any(|v| v.code == expected),
        "{expected}: {:?}",
        report.violations
    );
}

const CONSUMER: &str = r#"use std.gpu as Gpu
fn list_devices() -> Result<List<GpuDeviceInfo>, GpuError> !{gpu} { Gpu.devices() }
fn open_device(info: GpuDeviceInfo, limits: DeviceLimits) -> Result<GpuDevice, GpuError> !{gpu} { Gpu.open(info, limits) }
fn submit(device: &write GpuDevice, commands: CommandBuffer) -> Result<Submission, GpuError> !{gpu} { Gpu.submit(device, commands) }
fn wait(submission: &write Submission, deadline: Deadline) -> Result<(), GpuError> !{gpu} { Gpu.wait(submission, deadline) }
fn close(device: GpuDevice) -> Result<(), GpuError> !{gpu} { Gpu.close(device) }
fn upload(device: &GpuDevice, values: &f32[*]) -> Result<GpuBuffer<f32>, GpuError> !{gpu, panic} { Gpu.upload(device, values) }
fn download(device: &GpuDevice, buffer: &GpuBuffer<f32>) -> Result<f32[*], GpuError> !{gpu} { Gpu.download(device, buffer) }
fn affine(device: &write GpuDevice, dst: &write GpuBuffer<f32>, src: &GpuBuffer<f32>) -> Result<Submission, GpuError> !{gpu} {
  Gpu.affine_into(device, dst, src, offset: 1.0 as f32, scale: 2.0 as f32)
}
fn scoped(info: GpuDeviceInfo, limits: DeviceLimits) -> Result<f32[*], GpuError> !{gpu} {
  Gpu.with_device(info, limits) <| device => {
    let buffer: GpuBuffer<f32> = try Gpu.zeros(device, 7)
    Gpu.download(device, buffer)
  }
}
"#;

#[test]
fn every_operation_checks_without_a_resolved_artifact() {
    let report = check(CONSUMER);
    assert!(report.is_success(), "{:?}", report.violations);
}

#[test]
fn gpu_device_scope_checks_borrow_escape_and_callback_effects() {
    let escape = r#"use std.gpu as Gpu
fn escape(info: GpuDeviceInfo, limits: DeviceLimits) -> Result<&write GpuDevice, GpuError> {
  Gpu.with_device(info, limits) <| device => { Ok(device) }
}
"#;
    let hidden_effect = r#"use std.gpu as Gpu
fn run(info: GpuDeviceInfo, limits: DeviceLimits) -> Result<(), GpuError> !{gpu} {
  Gpu.with_device(info, limits) <| _device => {
    panic("本体の効果")
    Ok(())
  }
}
"#;
    for (source, expected) in [
        (escape, "ownership.storage.borrow_escape"),
        (hidden_effect, "effects.contract.mismatch"),
    ] {
        assert_rejected(source, expected);
    }
}

#[test]
fn gpu_compute_rejects_non_f32_upload_and_read_only_destination() {
    let wrong_element = r#"use std.gpu as Gpu
fn upload(device: &GpuDevice, values: &float[*]) -> Result<GpuBuffer<f32>, GpuError> !{gpu, panic} {
  Gpu.upload(device, values)
}
"#;
    let read_only = r#"use std.gpu as Gpu
fn affine(device: &write GpuDevice, dst: &GpuBuffer<f32>, src: &GpuBuffer<f32>) -> Result<Submission, GpuError> !{gpu} {
  Gpu.affine_into(device, dst, src, 2.0 as f32, 1.0 as f32)
}
"#;
    assert!(!check(wrong_element).is_success());
    assert!(!check(read_only).is_success());
}

#[test]
fn closing_a_device_consumes_it() {
    assert_rejected(
        "use std.gpu as Gpu\n\
         fn twice(device: GpuDevice) -> Result<(), GpuError> !{gpu} { \
           let _ = Gpu.close(device); Gpu.close(device) \
         }\n",
        "ownership.unique.use_after_move",
    );
}

#[test]
fn a_program_can_reuse_the_type_names() {
    let report = check(
        "type Submission = { name: string }\n\
         type CommandBuffer = { lines: List<string> }\n\
         fn name(value: Submission) -> string { value.name }\n\
         fn count(value: CommandBuffer) -> int { base.builtin.list.len(value.lines) }\n",
    );
    assert!(report.is_success(), "{:?}", report.violations);
}
