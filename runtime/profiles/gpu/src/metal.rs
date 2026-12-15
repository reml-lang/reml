//! macOS arm64のGPU列挙とMetalキューへの送信。

use super::{DeviceState, GpuDeviceInfo, GpuError, GpuErrorKind, COMMAND_CODEC, MAX_COMMAND_BYTES};
use block2::RcBlock;
use objc2::{rc::autoreleasepool, rc::Retained, runtime::ProtocolObject};
use objc2_foundation::{NSRange, NSString};
use objc2_metal::{
    MTLBlitCommandEncoder, MTLBuffer, MTLCommandBuffer, MTLCommandBufferStatus, MTLCommandEncoder,
    MTLCommandQueue, MTLCompileOptions, MTLComputeCommandEncoder, MTLComputePipelineState,
    MTLCopyAllDevices, MTLDevice, MTLLibrary, MTLResourceOptions, MTLSize,
};
use once_cell::sync::OnceCell;
use std::ptr::NonNull;
use std::sync::{Arc, Condvar, Mutex};

type MetalDevice = ProtocolObject<dyn MTLDevice>;
type Queue = ProtocolObject<dyn MTLCommandQueue>;
type Command = ProtocolObject<dyn MTLCommandBuffer>;
type Pipeline = ProtocolObject<dyn MTLComputePipelineState>;
pub(super) type Buffer = Retained<ProtocolObject<dyn MTLBuffer>>;

const PROBE_BYTES: usize = 16;
const PROBE_VALUE: u8 = 0x52;

#[derive(Debug)]
pub(super) struct Device {
    device: Retained<MetalDevice>,
    queue: Retained<Queue>,
    affine_pipeline: OnceCell<Retained<Pipeline>>,
}

fn describe(device: &MetalDevice) -> GpuDeviceInfo {
    GpuDeviceInfo {
        id: format!("metal:{:016x}", device.registryID()),
        name: device.name().to_string(),
        backend: "metal".into(),
        command_codecs: vec![COMMAND_CODEC.into()],
        max_command_bytes: MAX_COMMAND_BYTES,
    }
}

pub(super) fn devices() -> Vec<GpuDeviceInfo> {
    autoreleasepool(|_| {
        let mut devices: Vec<_> = MTLCopyAllDevices()
            .iter()
            .map(|device| describe(&device))
            .collect();
        devices.sort_by(|left, right| left.id.cmp(&right.id));
        devices
    })
}

pub(super) fn open(info: &GpuDeviceInfo) -> Result<Device, GpuError> {
    autoreleasepool(|_| {
        let device = MTLCopyAllDevices()
            .iter()
            .find(|device| describe(device) == *info)
            .ok_or_else(super::invalid_descriptor)?;
        let queue = device.newCommandQueue().ok_or_else(|| {
            GpuError::new(
                GpuErrorKind::Unavailable,
                "profile.gpu.unavailable",
                "Metalのコマンドキューを作成できません。",
            )
        })?;
        Ok(Device {
            device,
            queue,
            affine_pipeline: OnceCell::new(),
        })
    })
}

#[derive(Debug, Default)]
pub(super) struct Completion {
    outcome: Mutex<Option<Result<(), GpuError>>>,
    completed: Condvar,
}

impl Completion {
    pub(super) fn ready(&self) -> Option<Result<(), GpuError>> {
        self.outcome
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    pub(super) fn wait(&self, deadline: *mut std::ffi::c_void) -> Result<(), GpuError> {
        let mut outcome = self
            .outcome
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        loop {
            if let Some(outcome) = &*outcome {
                return outcome.clone();
            }
            match crate::p50_deadline_gate(deadline) {
                crate::P50DeadlineGate::Expired => return Err(super::timeout()),
                crate::P50DeadlineGate::Invalid => return Err(super::invalid_deadline()),
                crate::P50DeadlineGate::Open => {}
            }
            // 仮想時計や時計差し替えも同じ期限判定で再確認する。
            (outcome, _) = self
                .completed
                .wait_timeout(outcome, std::time::Duration::from_millis(1))
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
    }
}

pub(super) struct Pending {
    command: Retained<Command>,
    probe: Option<Buffer>,
}

#[repr(C)]
struct AffineParameters {
    count: u32,
    scale: f32,
    offset: f32,
}

const AFFINE_KERNEL: &str = r"
#include <metal_stdlib>
#pragma clang fp contract(off)
using namespace metal;

struct AffineParameters {
    uint count;
    float scale;
    float offset;
};

kernel void affine_f32(
    device float* dst [[buffer(0)]],
    device const float* src [[buffer(1)]],
    constant AffineParameters& parameters [[buffer(2)]],
    uint index [[thread_position_in_grid]]
) {
    if (index < parameters.count) {
        float product = src[index] * parameters.scale;
        dst[index] = product + parameters.offset;
    }
}
";

impl Device {
    pub(super) fn upload(&self, data: &[f32]) -> Result<Buffer, GpuError> {
        let buffer = self.allocate_f32(data.len())?;
        // 共有バッファの寿命内で、割り当てた範囲にだけコピーする。
        unsafe {
            buffer
                .contents()
                .cast::<f32>()
                .as_ptr()
                .copy_from_nonoverlapping(data.as_ptr(), data.len());
        }
        Ok(buffer)
    }

    pub(super) fn zeros(&self, count: usize) -> Result<Buffer, GpuError> {
        let buffer = self.allocate_f32(count)?;
        // 共有メモリを直接ゼロ埋めし、CPU側の一時配列を確保しない。
        unsafe {
            buffer
                .contents()
                .cast::<f32>()
                .as_ptr()
                .write_bytes(0, count)
        };
        Ok(buffer)
    }

    fn allocate_f32(&self, count: usize) -> Result<Buffer, GpuError> {
        let bytes = count
            .max(1)
            .checked_mul(size_of::<f32>())
            .filter(|bytes| *bytes <= self.device.maxBufferLength())
            .ok_or_else(|| {
                super::compute::invalid("要素数がMetalバッファの上限を超えています。")
            })?;
        autoreleasepool(|_| {
            self.device
                .newBufferWithLength_options(bytes, MTLResourceOptions::StorageModeShared)
                .ok_or_else(|| failure("Metalの共有バッファを確保できません。"))
        })
    }

    #[allow(deprecated)] // 旧macOSでも同じ設定でシェーダーをビルドする。
    fn affine_pipeline(&self) -> Result<&Pipeline, GpuError> {
        self.affine_pipeline
            .get_or_try_init(|| {
                let options = MTLCompileOptions::new();
                options.setFastMathEnabled(false);
                let library = self
                    .device
                    .newLibraryWithSource_options_error(
                        &NSString::from_str(AFFINE_KERNEL),
                        Some(&options),
                    )
                    .map_err(|_| failure("Metalのaffineシェーダーをコンパイルできません。"))?;
                let function = library
                    .newFunctionWithName(&NSString::from_str("affine_f32"))
                    .ok_or_else(|| failure("Metalのaffineカーネルを取得できません。"))?;
                self.device
                    .newComputePipelineStateWithFunction_error(&function)
                    .map_err(|_| failure("Metalのaffineパイプラインを構築できません。"))
            })
            .map(|pipeline| pipeline.as_ref())
    }

    pub(super) fn prepare_affine(
        &self,
        dst: &Buffer,
        src: &Buffer,
        count: u32,
        scale: f32,
        offset: f32,
    ) -> Result<Pending, GpuError> {
        autoreleasepool(|_| {
            let command = self
                .queue
                .commandBuffer()
                .ok_or_else(|| failure("Metalのコマンドバッファを作成できません。"))?;
            if count > 0 {
                let pipeline = self.affine_pipeline()?;
                let encoder = command
                    .computeCommandEncoder()
                    .ok_or_else(|| failure("Metalの計算エンコーダーを作成できません。"))?;
                let parameters = AffineParameters {
                    count,
                    scale,
                    offset,
                };
                encoder.setComputePipelineState(pipeline);
                unsafe {
                    encoder.setBuffer_offset_atIndex(Some(dst), 0, 0);
                    encoder.setBuffer_offset_atIndex(Some(src), 0, 1);
                    encoder.setBytes_length_atIndex(
                        NonNull::from(&parameters).cast(),
                        size_of::<AffineParameters>(),
                        2,
                    );
                }
                let width = pipeline.threadExecutionWidth();
                encoder.dispatchThreadgroups_threadsPerThreadgroup(
                    MTLSize {
                        width: (count as usize).div_ceil(width),
                        height: 1,
                        depth: 1,
                    },
                    MTLSize {
                        width,
                        height: 1,
                        depth: 1,
                    },
                );
                encoder.endEncoding();
            }
            Ok(Pending {
                command,
                probe: None,
            })
        })
    }

    pub(super) fn prepare(&self) -> Result<Pending, GpuError> {
        autoreleasepool(|_| {
            let buffer = self
                .device
                .newBufferWithLength_options(PROBE_BYTES, MTLResourceOptions::StorageModeShared)
                .ok_or_else(|| failure("Metalの共有バッファを作成できません。"))?;
            // 共有バッファの初期値を書き、完了後にGPUによる更新を確認する。
            unsafe {
                buffer
                    .contents()
                    .cast::<u8>()
                    .as_ptr()
                    .write_bytes(0, PROBE_BYTES)
            };
            let command = self
                .queue
                .commandBuffer()
                .ok_or_else(|| failure("Metalのコマンドバッファを作成できません。"))?;
            let blit = command
                .blitCommandEncoder()
                .ok_or_else(|| failure("Metalのblitエンコーダーを作成できません。"))?;
            blit.fillBuffer_range_value(&buffer, NSRange::new(0, PROBE_BYTES), PROBE_VALUE);
            blit.endEncoding();
            Ok(Pending {
                command,
                probe: Some(buffer),
            })
        })
    }
}

impl Pending {
    pub(super) fn commit(self, device: Arc<Mutex<DeviceState>>) -> Arc<Completion> {
        self.commit_with(device, |_| {})
    }

    pub(super) fn commit_with(
        self,
        device: Arc<Mutex<DeviceState>>,
        finish: impl Fn(bool) + Send + Sync + 'static,
    ) -> Arc<Completion> {
        let completion = Arc::new(Completion::default());
        let output = Arc::clone(&completion);
        let Self { command, probe } = self;
        let handler = RcBlock::new(move |command: NonNull<Command>| {
            let command = unsafe { command.as_ref() };
            let result = if command.status() != MTLCommandBufferStatus::Completed {
                Err(failure("Metalが送信済みの処理を完了できません。"))
            } else if let Some(buffer) = &probe {
                let bytes = unsafe {
                    std::slice::from_raw_parts(buffer.contents().cast::<u8>().as_ptr(), PROBE_BYTES)
                };
                if bytes.iter().all(|&byte| byte == PROBE_VALUE) {
                    Ok(())
                } else {
                    Err(failure(
                        "Metalの完了後に共有バッファの更新を確認できません。",
                    ))
                }
            } else {
                Ok(())
            };
            // 完了を公開する前に枠を返す。呼び出し側がハンドルを既に解放していても動く。
            {
                let mut state = device
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                finish(result.is_ok());
                state.in_flight -= 1;
            }
            *output
                .outcome
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(result);
            output.completed.notify_all();
        });
        // Metalが完了までblockと通常のコマンドバッファの参照を保持する。
        unsafe { command.addCompletedHandler(RcBlock::as_ptr(&handler)) };
        command.commit();
        completion
    }
}

pub(super) fn failure(message: &'static str) -> GpuError {
    GpuError::new(
        GpuErrorKind::ProviderFailure,
        "profile.gpu.provider_failure",
        message,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile_gpu::compute::metal_compute::{affine, download, upload, zeros};
    use crate::profile_gpu::{self, DeviceBackend, DeviceLimits, Submission, SubmissionState};
    use objc2_metal::MTLSharedEvent;
    use reml_contracts::stdlib::v3::GraphicsProfileProvider;
    use std::time::Duration;

    #[test]
    #[ignore = "MetalデバイスのあるmacOS arm64実機で実行する"]
    fn metal_zeros_reads_back_positive_zero_and_checks_allocation_limits() {
        let device = profile_gpu::open_device(
            GraphicsProfileProvider::System,
            &devices().remove(0),
            DeviceLimits {
                max_command_bytes: 16,
                max_in_flight_submissions: 1,
            },
        )
        .unwrap();
        for count in [0, 35] {
            let buffer = zeros(&device, count).unwrap();
            let value = download(&device, &buffer).unwrap();
            let data = unsafe { crate::buffer_abi::snapshot_f32(value) };
            unsafe { crate::dec_ref(value) };
            let data = data.unwrap();
            assert_eq!(data.len(), count);
            assert!(data.iter().all(|value| value.to_bits() == 0));
        }
        assert_eq!(
            zeros(&device, u32::MAX as usize + 1).unwrap_err().kind,
            GpuErrorKind::InvalidCommands,
        );
        let closed = profile_gpu::GpuDevice(Arc::clone(&device.0));
        profile_gpu::close(device).unwrap();
        assert_eq!(zeros(&closed, 1).unwrap_err().kind, GpuErrorKind::Closed);
    }

    #[test]
    #[ignore = "MetalデバイスのあるmacOS arm64実機で実行する"]
    fn affine_validates_owners_and_releases_busy_buffers_on_completion() {
        let info = devices().remove(0);
        let limits = DeviceLimits {
            max_command_bytes: 16,
            max_in_flight_submissions: 1,
        };
        let open =
            || profile_gpu::open_device(GraphicsProfileProvider::System, &info, limits).unwrap();
        let device = open();
        let other = open();
        // FMAなら非ゼロだが、乗算をf32へ丸めた後の加算なら0になる。
        let src = upload(&device, &[1.0 + f32::EPSILON]).unwrap();
        let dst = upload(&device, &[42.0]).unwrap();
        let empty = upload(&device, &[]).unwrap();
        let alternate = upload(&device, &[7.0]).unwrap();
        let alternate_src = upload(&device, &[-4.0]).unwrap();
        let foreign = upload(&other, &[8.0]).unwrap();
        assert_eq!(
            download(&other, &src).unwrap_err().kind,
            GpuErrorKind::InvalidCommands
        );
        for output in [&src, &empty, &foreign] {
            assert_eq!(
                affine(&device, output, &src, 1.0, 0.0).unwrap_err().kind,
                GpuErrorKind::InvalidCommands,
            );
        }

        let event = {
            let state = device.0.lock().unwrap();
            let DeviceBackend::Metal(backend) = &state.backend else {
                panic!("system提供元にはMetalデバイスが必要です");
            };
            let event = backend.device.newSharedEvent().unwrap();
            let gate = backend.queue.commandBuffer().unwrap();
            gate.encodeWaitForEvent_value(event.as_ref(), 1);
            gate.commit();
            event
        };
        let submitted = affine(&device, &dst, &src, 1.0 - f32::EPSILON, -1.0);
        let dst_while_busy = download(&device, &dst);
        let src_while_busy = download(&device, &src);
        let at_limit = affine(&device, &alternate, &alternate_src, 1.0, 0.0);
        let shares_buffer = affine(&device, &alternate, &src, 1.0, 0.0);
        let mut submission = submitted;
        let expired = crate::p50_deadline_owner(Duration::ZERO);
        let first_wait = submission
            .as_mut()
            .map(|job| profile_gpu::wait_until(job, expired));
        event.setSignaledValue(1);
        unsafe { crate::dec_ref(expired) };
        for read in [dst_while_busy, src_while_busy] {
            assert_eq!(read.unwrap_err().kind, GpuErrorKind::Busy);
        }
        assert_eq!(at_limit.unwrap_err().kind, GpuErrorKind::Busy);
        assert_eq!(shares_buffer.unwrap_err().kind, GpuErrorKind::Busy);
        assert_eq!(first_wait.unwrap().unwrap_err().kind, GpuErrorKind::Timeout);

        let deadline = crate::p50_deadline_owner(Duration::from_secs(5));
        let mut submission = submission.unwrap();
        let result = profile_gpu::wait_until(&mut submission, deadline);
        unsafe { crate::dec_ref(deadline) };
        result.unwrap();
        let output = download(&device, &dst).unwrap();
        let snapshot = unsafe { crate::buffer_abi::snapshot_f32(output) };
        unsafe { crate::dec_ref(output) };
        assert_eq!(snapshot.as_deref(), Some([0.0].as_slice()));
        assert_eq!(device.0.lock().unwrap().in_flight, 0);
    }

    #[test]
    #[ignore = "MetalデバイスのあるmacOS arm64実機で実行する"]
    fn metal_wait_retries_a_command_blocked_on_a_shared_event() {
        let provider = GraphicsProfileProvider::System;
        let info = devices().remove(0);
        let device = profile_gpu::open_device(
            provider,
            &info,
            DeviceLimits {
                max_command_bytes: 16,
                max_in_flight_submissions: 1,
            },
        )
        .unwrap();
        let mut state = device.0.lock().unwrap();
        let DeviceBackend::Metal(backend) = &state.backend else {
            panic!("system提供元にはMetalデバイスが必要です");
        };
        let event = backend.device.newSharedEvent().expect("Metal shared event");
        let pending = backend.prepare().unwrap();
        pending.command.encodeWaitForEvent_value(event.as_ref(), 1);
        state.in_flight = 1;
        drop(state);
        let mut submission = Submission(SubmissionState::Metal(
            pending.commit(Arc::clone(&device.0)),
        ));
        let expired = crate::p50_deadline_owner(Duration::ZERO);
        let result = profile_gpu::wait_until(&mut submission, expired);
        // 対照が失敗していても、待機中のコマンドを先に解放する。
        event.setSignaledValue(1);
        unsafe { crate::dec_ref(expired) };
        assert_eq!(result.unwrap_err().kind, GpuErrorKind::Timeout);
        profile_gpu::close(device).unwrap();
        let deadline = crate::p50_deadline_owner(Duration::from_secs(5));
        let result = profile_gpu::wait_until(&mut submission, deadline);
        unsafe { crate::dec_ref(deadline) };
        result.unwrap();
    }
}
