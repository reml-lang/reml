//! 版付きネイティブABIのロード、呼び出し、終了。

use std::collections::BTreeSet;
use std::ffi::{c_void, CStr};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::ptr::NonNull;

#[cfg(unix)]
use libloading::os::unix::Library;
#[cfg(windows)]
use libloading::os::windows::Library;
use reml_contracts::native_plugin::{
    self, CLOSE_SYMBOL, INVOKE_SYMBOL, MAX_MESSAGE_BYTES, OPEN_SYMBOL,
};
use reml_contracts::{realtime_plugin, resource_plugin};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

use crate::runtime::plugin::{PluginError, PluginInvokeErrorCode as Code};

use super::PluginInvokeRequest;

#[cfg(windows)]
#[path = "plugin_native_runtime/windows.rs"]
mod windows;

const MAX_LIBRARY_BYTES: u64 = 128 * 1024 * 1024;

pub(super) struct Instance {
    context: Option<NonNull<c_void>>,
    invoke: native_plugin::Invoke,
    close: native_plugin::Close,
    library: Option<Library>,
    // 共有ライブラリのアンロードが済むまで、検証済みの実体を保持する。
    _artifact: VerifiedArtifact,
    entrypoints: BTreeSet<String>,
    official_api: OfficialApi,
}

struct VerifiedArtifact {
    path: PathBuf,
    #[cfg(windows)]
    _lock: File,
    _directory: TempDir,
}

enum OfficialApi {
    Bytes,
    RealTime {
        timer: realtime_plugin::TimerApiV1,
        scheduler: Option<realtime_plugin::SchedulerApiV1>,
    },
    Process(resource_plugin::ProcessPipeApiV1),
    Memory(resource_plugin::MemoryMappingApiV1),
    Hardware(resource_plugin::HardwareCounterApiV1),
}

// v1の状態は異なるスレッドで開放でき、複数のinvokeが同時に呼べる。
// 所有側は呼び出し中の参照がすべて返ってからcloseする。Rust側は状態を参照しない。
unsafe impl Send for Instance {}
unsafe impl Sync for Instance {}

impl Instance {
    pub(super) fn load(
        id: &str,
        path: &Path,
        digest: &str,
        entrypoints: &[String],
    ) -> Result<Self, PluginError> {
        if id == resource_plugin::HARDWARE_ID
            && native_plugin::host_target() != Some(resource_plugin::HARDWARE_TARGET)
        {
            return Err(error(
                Code::NativeUnsupported,
                "公式TSC提供元はGNU Linux x86-64を必要とします。",
            ));
        }
        let allowlist: BTreeSet<_> = entrypoints.iter().cloned().collect();
        if allowlist.is_empty()
            || allowlist.len() != entrypoints.len()
            || allowlist.iter().any(|name| name.trim().is_empty())
        {
            return Err(error(
                Code::EntrypointNotAllowed,
                "ネイティブ入口の宣言が不正です。",
            ));
        }
        let artifact = verified_snapshot(path, digest)?;
        let image = &artifact.path;
        let library =
            load_library(image).map_err(|err| error(Code::NativeLoadFailed, err.to_string()))?;
        let open = resolve_symbol(&library, image, OPEN_SYMBOL)?;
        let invoke = resolve_symbol(&library, image, INVOKE_SYMBOL)?;
        let close = resolve_symbol(&library, image, CLOSE_SYMBOL)?;
        if (id == realtime_plugin::PLUGIN_ID
            && !realtime_plugin::has_required_entrypoints(entrypoints))
            || !resource_plugin::has_required_entrypoints(id, entrypoints)
        {
            return Err(error(
                Code::EntrypointNotAllowed,
                "公式提供元の入口の宣言が不足しています。",
            ));
        }
        let official_api = match id {
            realtime_plugin::PLUGIN_ID => OfficialApi::RealTime {
                timer: load_timer_api(&library, image)?,
                scheduler: realtime_plugin::declares_scheduler(entrypoints)
                    .then(|| load_resource_api(&library, image, realtime_plugin::SCHEDULER_SYMBOL))
                    .transpose()?,
            },
            resource_plugin::PROCESS_ID => OfficialApi::Process(load_resource_api(
                &library,
                image,
                resource_plugin::PROCESS_SYMBOL,
            )?),
            resource_plugin::MEMORY_ID => OfficialApi::Memory(load_resource_api(
                &library,
                image,
                resource_plugin::MEMORY_SYMBOL,
            )?),
            resource_plugin::HARDWARE_ID => OfficialApi::Hardware(load_resource_api(
                &library,
                image,
                resource_plugin::HARDWARE_SYMBOL,
            )?),
            _ => OfficialApi::Bytes,
        };
        // 固定の版付きシンボルにだけ、契約上の呼出規約を適用する。
        let (open, invoke, close): (
            native_plugin::Open,
            native_plugin::Invoke,
            native_plugin::Close,
        ) = unsafe {
            (
                std::mem::transmute(open),
                std::mem::transmute(invoke),
                std::mem::transmute(close),
            )
        };
        let mut context = std::ptr::null_mut();
        let status = unsafe { open(&mut context) };
        if status != native_plugin::STATUS_OK {
            return Err(error(
                Code::NativeLoadFailed,
                format!("ネイティブ初期化の結果 {status}"),
            ));
        }
        let context = NonNull::new(context)
            .ok_or_else(|| error(Code::NativeLoadFailed, "初期化された状態がありません。"))?;
        Ok(Self {
            context: Some(context),
            invoke,
            close,
            library: Some(library),
            _artifact: artifact,
            entrypoints: allowlist,
            official_api,
        })
    }

    pub(super) fn with_timer_api<T>(
        &self,
        call: impl FnOnce(realtime_plugin::TimerApiV1, *mut c_void) -> T,
    ) -> Result<T, PluginError> {
        let OfficialApi::RealTime { timer, .. } = self.official_api else {
            return Err(error(Code::MissingExport, "公式タイマーABIがありません。"));
        };
        let context = self
            .context
            .ok_or_else(|| error(Code::InternalState, "ネイティブ状態は終了済みです。"))?;
        Ok(call(timer, context.as_ptr()))
    }

    pub(super) fn scheduler(&self) -> Result<realtime_plugin::SchedulerApiV1, PluginError> {
        match self.official_api {
            OfficialApi::RealTime {
                scheduler: Some(api),
                ..
            } => Ok(api),
            _ => Err(error(
                Code::MissingExport,
                "公式スケジューラーABIがありません。",
            )),
        }
    }

    pub(super) fn process_pipes(&self) -> Result<resource_plugin::ProcessPipeApiV1, PluginError> {
        match self.official_api {
            OfficialApi::Process(api) => Ok(api),
            _ => Err(error(Code::MissingExport, "公式Process ABIがありません。")),
        }
    }

    pub(super) fn memory_mapping(
        &self,
    ) -> Result<resource_plugin::MemoryMappingApiV1, PluginError> {
        match self.official_api {
            OfficialApi::Memory(api) => Ok(api),
            _ => Err(error(Code::MissingExport, "公式Memory ABIがありません。")),
        }
    }

    pub(super) fn invoke(&self, request: PluginInvokeRequest) -> Result<Vec<u8>, PluginError> {
        let byte_entrypoint = match self.official_api {
            OfficialApi::Bytes => true,
            OfficialApi::RealTime { .. } => {
                request.entrypoint == realtime_plugin::RESOLUTION_ENTRYPOINT
            }
            OfficialApi::Process(_) | OfficialApi::Memory(_) => false,
            OfficialApi::Hardware(_) => matches!(
                request.entrypoint.as_str(),
                resource_plugin::RDTSC | resource_plugin::RDTSCP
            ),
        };
        if !byte_entrypoint || !self.entrypoints.contains(&request.entrypoint) {
            return Err(error(
                Code::EntrypointNotAllowed,
                "バイトABIから呼び出せるネイティブ入口ではありません。",
            ));
        }
        if request.payload.len() > MAX_MESSAGE_BYTES {
            return Err(error(
                Code::PayloadTooLarge,
                "入力がネイティブABIの上限を超えています。",
            ));
        }
        let context = self
            .context
            .ok_or_else(|| error(Code::InternalState, "ネイティブ状態は終了済みです。"))?;
        if let OfficialApi::Hardware(api) = self.official_api {
            if !request.payload.is_empty() {
                return Err(error(
                    Code::NativeCallFailed,
                    "TSCの入力は空である必要があります。",
                ));
            }
            return invoke_counter(api, request.entrypoint == resource_plugin::RDTSCP);
        }
        let mut output = Vec::new();
        output.try_reserve_exact(MAX_MESSAGE_BYTES).map_err(|_| {
            error(
                Code::ResourceExhausted,
                "ネイティブABIの出力領域を確保できません。",
            )
        })?;
        output.resize(MAX_MESSAGE_BYTES, 0);
        let mut written = usize::MAX;
        let status = unsafe {
            (self.invoke)(
                context.as_ptr(),
                request.entrypoint.as_ptr(),
                request.entrypoint.len(),
                request.payload.as_ptr(),
                request.payload.len(),
                output.as_mut_ptr(),
                output.len(),
                &mut written,
            )
        };
        match status {
            native_plugin::STATUS_OK if written <= output.len() => {
                output.truncate(written);
                Ok(output)
            }
            native_plugin::STATUS_OK => Err(error(
                Code::InvalidResponseLength,
                "ネイティブ応答長が不正です。",
            )),
            native_plugin::STATUS_RESPONSE_TOO_LARGE => Err(error(
                Code::ResponseTooLarge,
                "応答がネイティブABIの上限を超えています。",
            )),
            status => Err(error(
                Code::NativeCallFailed,
                format!("ネイティブ呼び出しの結果 {status}"),
            )),
        }
    }

    pub(super) fn close(mut self) -> Result<(), PluginError> {
        let status = self.close_context();
        // closeの成否にかかわらずプラグインの処理は終端している。
        let unload = self.library.take().expect("ロード済みのライブラリ").close();
        if status != native_plugin::STATUS_OK {
            let message = if let Err(error) = unload {
                format!("ネイティブ終了の結果 {status}。ライブラリの解放にも失敗しました。{error}")
            } else {
                format!("ネイティブ終了の結果 {status}")
            };
            return Err(error(Code::NativeCloseFailed, message));
        }
        unload.map_err(|err| error(Code::NativeCloseFailed, err.to_string()))
    }

    fn close_context(&mut self) -> u32 {
        self.context
            .take()
            .map_or(native_plugin::STATUS_OK, |context| unsafe {
                (self.close)(context.as_ptr())
            })
    }
}

fn invoke_counter(
    api: resource_plugin::HardwareCounterApiV1,
    include_aux: bool,
) -> Result<Vec<u8>, PluginError> {
    let mut ticks = 0u64;
    let mut auxiliary = 0u32;
    let status = unsafe {
        if include_aux {
            (api.rdtscp)(&mut ticks, &mut auxiliary)
        } else {
            (api.rdtsc)(&mut ticks)
        }
    };
    match status {
        resource_plugin::COUNTER_OK => {
            let mut bytes = ticks.to_le_bytes().to_vec();
            if include_aux {
                bytes.extend_from_slice(&auxiliary.to_le_bytes());
            }
            Ok(bytes)
        }
        resource_plugin::COUNTER_UNSUPPORTED => Err(error(
            Code::NativeUnsupported,
            "CPUまたは仮想CPUでTSC命令を利用できません。",
        )),
        resource_plugin::COUNTER_PERMISSION_DENIED => {
            let code = Code::NativeCapabilityDenied;
            crate::launch_capability_abi::record_native_capability_check(
                "hardware",
                "stable",
                None,
                "linux-thread-tsc",
                Some(code.diagnostic_code()),
            );
            Err(error(
                code,
                "現在のOSスレッドにはTSCの読み取り権限がありません。",
            ))
        }
        _ => Err(error(
            Code::NativeCallFailed,
            "OSのTSC読み取りポリシーを確認できません。",
        )),
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        self.close_context();
    }
}

#[cfg(unix)]
fn open_source(path: &Path) -> std::io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;

    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
}

#[cfg(windows)]
use windows::{load_library, open_source};

#[cfg(unix)]
fn load_library(path: &Path) -> Result<Library, libloading::Error> {
    let flags = libc::RTLD_LOCAL | libc::RTLD_NOW;
    #[cfg(target_os = "macos")]
    let flags = flags | libc::RTLD_FIRST;
    unsafe { Library::open(Some(path), flags) }
}

fn verified_snapshot(path: &Path, expected: &str) -> Result<VerifiedArtifact, PluginError> {
    let source = open_source(path).map_err(io_error)?;
    let metadata = source.metadata().map_err(io_error)?;
    if !metadata.is_file() || metadata.len() > MAX_LIBRARY_BYTES {
        return Err(error(
            Code::NativeLoadFailed,
            "通常ファイルのネイティブ成果物が必要です。",
        ));
    }
    let dir = tempfile::Builder::new()
        .prefix("reml-native-plugin.")
        .tempdir()
        .map_err(io_error)?;
    let extension = std::env::consts::DLL_EXTENSION;
    let image = dir
        .path()
        .canonicalize()
        .map_err(io_error)?
        .join(format!("plugin.{extension}"));
    let mut destination = File::create_new(&image).map_err(io_error)?;
    copy_verified(source, &mut destination, expected)?;
    drop(destination);
    // WindowsではDLLを開いている間、検証したパスへの書き込みと差し替えを拒否する。
    // 書き込み用ハンドルを閉じてから保持用のハンドルを開くため、開き直した実体も照合する。
    #[cfg(windows)]
    let lock = {
        let locked = open_source(&image).map_err(io_error)?;
        copy_verified(&locked, &mut std::io::sink(), expected)?;
        locked
    };
    Ok(VerifiedArtifact {
        path: image,
        #[cfg(windows)]
        _lock: lock,
        _directory: dir,
    })
}

fn copy_verified(
    source: impl Read,
    destination: &mut impl Write,
    expected: &str,
) -> Result<(), PluginError> {
    let mut remaining = source.take(MAX_LIBRARY_BYTES + 1);
    let mut digest = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut size = 0u64;
    loop {
        let count = remaining.read(&mut buffer).map_err(io_error)?;
        if count == 0 {
            break;
        }
        size += count as u64;
        if size > MAX_LIBRARY_BYTES {
            return Err(error(
                Code::NativeLoadFailed,
                "ネイティブ成果物が大きすぎます。",
            ));
        }
        digest.update(&buffer[..count]);
        destination.write_all(&buffer[..count]).map_err(io_error)?;
    }
    if format!("sha256:{:x}", digest.finalize()) != expected {
        return Err(error(
            Code::NativeIntegrityMismatch,
            "ネイティブ成果物のSHA-256が一致しません。",
        ));
    }
    Ok(())
}

fn resolve_symbol(
    library: &Library,
    image: &Path,
    symbol: &CStr,
) -> Result<*const c_void, PluginError> {
    let address = unsafe { library.get::<*const c_void>(symbol.to_bytes_with_nul()) }
        .map_err(|err| error(Code::MissingExport, err.to_string()))?;
    let address = *address;
    verify_image(address, image, symbol)?;
    Ok(address)
}

#[cfg(unix)]
fn image_has_address(image: &Path, address: *const c_void) -> bool {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let mut info = std::mem::MaybeUninit::<libc::Dl_info>::uninit();
    if address.is_null() || unsafe { libc::dladdr(address, info.as_mut_ptr()) } == 0 {
        return false;
    }
    let info = unsafe { info.assume_init() };
    if info.dli_fname.is_null() {
        return false;
    }
    let image_name = unsafe { CStr::from_ptr(info.dli_fname) };
    Path::new(OsStr::from_bytes(image_name.to_bytes())) == image
}

fn verify_image(address: *const c_void, image: &Path, symbol: &CStr) -> Result<(), PluginError> {
    #[cfg(windows)]
    use windows::image_has_address;

    if !image_has_address(image, address) {
        return Err(error(
            Code::MissingExport,
            format!(
                "版付きシンボル {} の提供元が検証済み成果物と異なります。",
                symbol.to_string_lossy()
            ),
        ));
    }
    Ok(())
}

fn load_timer_api(
    library: &Library,
    image: &Path,
) -> Result<realtime_plugin::TimerApiV1, PluginError> {
    let symbol = realtime_plugin::API_SYMBOL;
    let address = resolve_symbol(library, image, symbol)?;
    let get_api: realtime_plugin::GetTimerApiV1 = unsafe { std::mem::transmute(address) };
    let api = unsafe { get_api() };
    verify_image(api.cast(), image, symbol)?;
    let api = unsafe { api.read() };
    for address in [
        api.sleep_precise as *const c_void,
        api.create_timer as *const c_void,
        api.cancel_timer as *const c_void,
        api.wait_timer as *const c_void,
        api.release_timer as *const c_void,
    ] {
        verify_image(address, image, symbol)?;
    }
    Ok(api)
}

// 公式Process・Memoryの表は、固定順序のC関数ポインターだけを含む。
fn load_resource_api<T: Copy>(
    library: &Library,
    image: &Path,
    symbol: &CStr,
) -> Result<T, PluginError> {
    let address = resolve_symbol(library, image, symbol)?;
    let get_api: unsafe extern "C" fn() -> *const T = unsafe { std::mem::transmute(address) };
    let api = unsafe { get_api() };
    if !api.is_aligned() {
        return Err(error(
            Code::MissingExport,
            "公式資源ABIの関数表の境界が不正です。",
        ));
    }
    verify_image(api.cast(), image, symbol)?;
    let slot_size = std::mem::size_of::<*const c_void>();
    for index in 0..std::mem::size_of::<T>() / slot_size {
        let slot = api.cast::<*const c_void>().wrapping_add(index);
        verify_image(slot.cast(), image, symbol)?;
        verify_image(unsafe { slot.read() }, image, symbol)?;
    }
    Ok(unsafe { api.read() })
}

fn error(code: Code, message: impl Into<String>) -> PluginError {
    PluginError::InvocationFailed {
        code,
        message: message.into(),
    }
}

fn io_error(err: std::io::Error) -> PluginError {
    error(Code::NativeLoadFailed, err.to_string())
}
