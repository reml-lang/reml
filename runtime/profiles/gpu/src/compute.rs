//! GPUバッファの転送とaffineカーネルの送信。

use super::{availability_error, guarded, result, AvailabilityFailure, GraphicsProfileProvider};
use std::ffi::c_void;

#[export_name = "reml_profile_gpu_upload_v1"]
pub extern "C" fn upload_v1(device: *mut c_void, values: *mut c_void, launch: u64) -> *mut c_void {
    with_compute(launch, || {
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        return metal_compute::upload_abi(device, values);
        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        {
            let _ = (device, values);
            unsupported()
        }
    })
}

#[export_name = "reml_profile_gpu_zeros_v1"]
pub extern "C" fn zeros_v1(device: *mut c_void, count: *mut c_void, launch: u64) -> *mut c_void {
    with_compute(launch, || {
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        return metal_compute::zeros_abi(device, count);
        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        {
            let _ = (device, count);
            unsupported()
        }
    })
}

#[export_name = "reml_profile_gpu_download_v1"]
pub extern "C" fn download_v1(
    device: *mut c_void,
    buffer: *mut c_void,
    launch: u64,
) -> *mut c_void {
    with_compute(launch, || {
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        return metal_compute::download_abi(device, buffer);
        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        {
            let _ = (device, buffer);
            unsupported()
        }
    })
}

#[export_name = "reml_profile_gpu_affine_into_v1"]
pub extern "C" fn affine_into_v1(
    device: *mut c_void,
    dst: *mut c_void,
    src: *mut c_void,
    scale: *mut c_void,
    offset: *mut c_void,
    launch: u64,
) -> *mut c_void {
    with_compute(launch, || {
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        return metal_compute::affine_abi(device, dst, src, scale, offset);
        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        {
            let _ = (device, dst, src, scale, offset);
            unsupported()
        }
    })
}

fn with_compute(launch: u64, operation: impl FnOnce() -> *mut c_void) -> *mut c_void {
    guarded(launch, |provider| {
        if provider == GraphicsProfileProvider::System {
            operation()
        } else {
            unsupported()
        }
    })
}

fn unsupported() -> *mut c_void {
    unsafe {
        result::<()>(
            Err(availability_error(AvailabilityFailure::Unsupported)),
            |_| std::ptr::null_mut(),
        )
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub(super) use metal_compute::{invalid, GpuBuffer};

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub(super) mod metal_compute {
    use super::super::{
        abi_value, metal, result, with_value_mut, DeviceBackend, DeviceState, GpuAbiValue,
        GpuDevice, GpuError, GpuErrorKind, Submission, SubmissionState,
    };
    use std::ffi::c_void;
    use std::sync::{Arc, Mutex, MutexGuard};

    #[derive(Clone, Debug)]
    pub(in crate::profile_gpu) struct GpuBuffer {
        device: Arc<Mutex<DeviceState>>,
        contents: Arc<Contents>,
    }

    #[derive(Debug)]
    struct Contents {
        buffer: metal::Buffer,
        len: u32,
        // 状態を調べたり変更したりする際は、先に所属デバイスをロックする。
        access: Arc<Mutex<Access>>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Access {
        Ready,
        InFlight,
        FailedWrite,
    }

    fn lock_access(access: &Mutex<Access>) -> MutexGuard<'_, Access> {
        access
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn open_state(device: &GpuDevice) -> Result<MutexGuard<'_, DeviceState>, GpuError> {
        let state = device
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if state.closed {
            return Err(closed());
        }
        Ok(state)
    }

    fn closed() -> GpuError {
        GpuError::new(
            GpuErrorKind::Closed,
            "profile.gpu.closed",
            "デバイスが無効または終了済みです。",
        )
    }

    pub(in crate::profile_gpu) fn invalid(message: &'static str) -> GpuError {
        GpuError::new(
            GpuErrorKind::InvalidCommands,
            "profile.gpu.invalid_commands",
            message,
        )
    }

    fn busy(message: &'static str) -> GpuError {
        GpuError::new(GpuErrorKind::Busy, "profile.gpu.busy", message)
    }

    fn require_device(device: &GpuDevice, buffer: &GpuBuffer) -> Result<(), GpuError> {
        if Arc::ptr_eq(&device.0, &buffer.device) {
            return Ok(());
        }
        Err(invalid("GPUバッファが別のデバイスハンドルに属しています。"))
    }

    fn require_readable(buffer: &Contents) -> Result<(), GpuError> {
        match *lock_access(&buffer.access) {
            Access::Ready => Ok(()),
            Access::InFlight => Err(busy("GPUバッファを送信済みの処理が使用しています。")),
            Access::FailedWrite => Err(metal::failure("失敗したGPU処理の出力は読み取れません。")),
        }
    }

    pub(in crate::profile_gpu) fn upload(
        device: &GpuDevice,
        values: &[f32],
    ) -> Result<GpuBuffer, GpuError> {
        allocate(device, values.len(), |backend| backend.upload(values))
    }

    pub(in crate::profile_gpu) fn zeros(
        device: &GpuDevice,
        count: usize,
    ) -> Result<GpuBuffer, GpuError> {
        allocate(device, count, |backend| backend.zeros(count))
    }

    fn allocate(
        device: &GpuDevice,
        count: usize,
        init: impl FnOnce(&metal::Device) -> Result<metal::Buffer, GpuError>,
    ) -> Result<GpuBuffer, GpuError> {
        let state = open_state(device)?;
        let DeviceBackend::Metal(backend) = &state.backend else {
            return Err(super::availability_error(
                super::AvailabilityFailure::Unsupported,
            ));
        };
        let len = u32::try_from(count)
            .map_err(|_| invalid("要素数がGPUバッファの上限を超えています。"))?;
        let buffer = init(backend)?;
        Ok(GpuBuffer {
            device: Arc::clone(&device.0),
            contents: Arc::new(Contents {
                buffer,
                len,
                access: Arc::new(Mutex::new(Access::Ready)),
            }),
        })
    }

    pub(in crate::profile_gpu) fn download(
        device: &GpuDevice,
        buffer: &GpuBuffer,
    ) -> Result<*mut c_void, GpuError> {
        let _state = open_state(device)?;
        require_device(device, buffer)?;
        let buffer = &buffer.contents;
        require_readable(buffer)?;
        use objc2_metal::MTLBuffer;
        // デバイスをロックしており、CPUで読み出している間に新しい送信は始まらない。
        let data = unsafe {
            std::slice::from_raw_parts(
                buffer.buffer.contents().cast::<f32>().as_ptr(),
                buffer.len as usize,
            )
        };
        crate::buffer_abi::buffer_from_f32(data)
            .ok_or_else(|| metal::failure("読み戻し先のCPUバッファを確保できません。"))
    }

    pub(in crate::profile_gpu) fn affine(
        device: &GpuDevice,
        dst: &GpuBuffer,
        src: &GpuBuffer,
        scale: f32,
        offset: f32,
    ) -> Result<Submission, GpuError> {
        let mut state = open_state(device)?;
        require_device(device, dst)?;
        require_device(device, src)?;
        let dst = &dst.contents;
        let src = &src.contents;
        if Arc::ptr_eq(dst, src) || dst.len != src.len {
            return Err(invalid(
                "affine_intoには同じ長さの別々のGPUバッファが必要です。",
            ));
        }
        require_readable(src)?;
        if *lock_access(&dst.access) == Access::InFlight || state.in_flight >= state.max_in_flight {
            return Err(busy(
                "GPUバッファが使用中か、送信済み処理数が上限に達しました。",
            ));
        }
        let DeviceBackend::Metal(backend) = &state.backend else {
            return Err(super::availability_error(
                super::AvailabilityFailure::Unsupported,
            ));
        };
        let pending = backend.prepare_affine(&dst.buffer, &src.buffer, src.len, scale, offset)?;
        *lock_access(&src.access) = Access::InFlight;
        *lock_access(&dst.access) = Access::InFlight;
        state.in_flight += 1;
        drop(state);
        // commandBufferがMTLBufferを保持する。完了ハンドラーはRust側のアクセス状態を保持する。
        let src = Arc::clone(&src.access);
        let dst = Arc::clone(&dst.access);
        let completion = pending.commit_with(Arc::clone(&device.0), move |succeeded| {
            *lock_access(&src) = Access::Ready;
            *lock_access(&dst) = if succeeded {
                Access::Ready
            } else {
                Access::FailedWrite
            };
        });
        Ok(Submission(SubmissionState::Metal(completion)))
    }

    fn device_handle(value: *mut c_void) -> Result<GpuDevice, GpuError> {
        unsafe {
            with_value_mut(value, |handle| match handle {
                GpuAbiValue::Device(device) => Some(GpuDevice(Arc::clone(&device.0))),
                _ => None,
            })
        }
        .flatten()
        .ok_or_else(closed)
    }

    fn buffer_handle(value: *mut c_void) -> Result<GpuBuffer, GpuError> {
        unsafe {
            with_value_mut(value, |handle| match handle {
                GpuAbiValue::Buffer(buffer) => Some(buffer.clone()),
                _ => None,
            })
        }
        .flatten()
        .ok_or_else(|| invalid("GPUバッファハンドルが無効です。"))
    }

    fn float_arg(value: *mut c_void) -> Result<f32, GpuError> {
        if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_FLOAT {
            return Err(invalid(
                "affine_intoのscaleとoffsetはf32で指定してください。",
            ));
        }
        Ok(unsafe { crate::reml_unbox_float(value) } as f32)
    }

    fn handle(value: GpuAbiValue) -> Result<*mut c_void, GpuError> {
        let owner = abi_value(value);
        if owner.is_null() {
            return Err(metal::failure("GPUのハンドルを確保できません。"));
        }
        Ok(owner)
    }

    pub(super) fn upload_abi(device: *mut c_void, values: *mut c_void) -> *mut c_void {
        let outcome = (|| {
            let device = device_handle(device)?;
            let values = unsafe { crate::buffer_abi::snapshot_f32(values) }
                .ok_or_else(|| invalid("有効なCPU側のf32バッファが必要です。"))?;
            handle(GpuAbiValue::Buffer(upload(&device, &values)?))
        })();
        unsafe { result(outcome, |value| value) }
    }

    pub(super) fn zeros_abi(device: *mut c_void, count: *mut c_void) -> *mut c_void {
        let outcome = (|| {
            let device = device_handle(device)?;
            let count = unsafe { super::super::int(count) }
                .ok_or_else(|| invalid("GPUバッファの要素数は0以上の整数で指定してください。"))?;
            handle(GpuAbiValue::Buffer(zeros(&device, count)?))
        })();
        unsafe { result(outcome, |value| value) }
    }

    pub(super) fn download_abi(device: *mut c_void, buffer: *mut c_void) -> *mut c_void {
        let outcome = (|| download(&device_handle(device)?, &buffer_handle(buffer)?))();
        unsafe { result(outcome, |value| value) }
    }

    pub(super) fn affine_abi(
        device: *mut c_void,
        dst: *mut c_void,
        src: *mut c_void,
        scale: *mut c_void,
        offset: *mut c_void,
    ) -> *mut c_void {
        let outcome = (|| {
            let submission = affine(
                &device_handle(device)?,
                &buffer_handle(dst)?,
                &buffer_handle(src)?,
                float_arg(scale)?,
                float_arg(offset)?,
            )?;
            handle(GpuAbiValue::Submission(submission))
        })();
        unsafe { result(outcome, |value| value) }
    }
}
