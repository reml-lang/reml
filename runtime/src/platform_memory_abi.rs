//! core.memory提供元と公開platform APIの所有値の境界。

use crate::bytes_array_abi::runtime_box_bytes_array;
use crate::launch_capability_abi::{native_launch_grant, record_native_capability_check};
use crate::native_value_codec::{
    config_string_from_value, net_bytes_from_value, runtime_abi_string_from_abi, runtime_box_string,
};
use crate::platform::memory::{
    record_outcome, shared_unlink, Memory, MemoryError, MemoryErrorKind, Protection, ReleaseStage,
    Result,
};
use crate::{
    dec_ref, p50_record_field, reml_adt_new, reml_box_i64, reml_box_u64, reml_foreign_owner_new,
    reml_foreign_owner_payload_for, reml_get_type_tag, reml_is_ctor_tag,
    reml_path_has_native_style, reml_record_from, reml_result_err_payload, reml_result_ok_payload,
    reml_tuple_from, reml_unbox_bool, reml_unbox_i64, runtime_set_values, RuntimeAbiString,
    REML_TAG_BOOL, REML_TAG_INT,
};
use std::ffi::c_void;
use std::path::Path;
use std::ptr;
use std::sync::Mutex;

type Value = *mut c_void;

#[derive(Clone, Copy, PartialEq, Eq)]
enum OwnerKind {
    Mapped,
    Shared,
}

struct Slot {
    kind: OwnerKind,
    memory: Mutex<Option<Memory>>,
}

extern "C" fn release_slot(payload: Value) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload.cast::<Slot>()) });
    }
}

fn new_slot(kind: OwnerKind) -> Result<Value> {
    let payload = Box::into_raw(Box::new(Slot {
        kind,
        memory: Mutex::new(None),
    }))
    .cast();
    let owner = unsafe { reml_foreign_owner_new(payload, release_slot as Value) };
    if owner.is_null() {
        release_slot(payload);
        Err(MemoryError::new(
            MemoryErrorKind::OutOfMemory,
            "所有ハンドルを確保できませんでした",
        ))
    } else {
        Ok(owner)
    }
}

fn slot<'a>(owner: Value, kind: OwnerKind) -> Result<&'a Slot> {
    let payload = unsafe { reml_foreign_owner_payload_for(owner, release_slot as Value) };
    unsafe { payload.cast::<Slot>().as_ref() }
        .filter(|slot| slot.kind == kind)
        .ok_or_else(stale)
}

fn with_memory<T>(
    owner: Value,
    kind: OwnerKind,
    action: impl FnOnce(&mut Memory) -> Result<T>,
) -> Result<T> {
    let mut memory = slot(owner, kind)?.memory.lock().unwrap();
    action(memory.as_mut().ok_or_else(stale)?)
}

fn install(kind: OwnerKind, open: impl FnOnce() -> Result<Memory>) -> Result<Value> {
    let owner = new_slot(kind)?;
    match open() {
        Ok(memory) => {
            *slot(owner, kind)
                .expect("作成した所有ハンドル")
                .memory
                .lock()
                .unwrap() = Some(memory);
            Ok(owner)
        }
        Err(error) => {
            unsafe { dec_ref(owner) };
            Err(error)
        }
    }
}

fn authorize(launch: u64, id: &str) -> Result<()> {
    let stage = native_launch_grant(launch, id).flatten();
    record_native_capability_check(
        id,
        "experimental",
        stage.map(|stage| stage.as_str()),
        "native-launch",
        stage.is_none().then_some("execution.capability.denied"),
    );
    stage.map(|_| ()).ok_or_else(|| {
        MemoryError::new(
            MemoryErrorKind::PermissionDenied,
            format!("{id}の起動時許可が必要です"),
        )
    })
}

fn invalid(message: &str) -> MemoryError {
    MemoryError::new(MemoryErrorKind::InvalidArgument, message)
}

fn stale() -> MemoryError {
    invalid("有効なメモリ所有ハンドルが必要です")
}

fn encoded(result: Result<Value>) -> Value {
    unsafe {
        match result {
            Ok(value) => reml_result_ok_payload(value),
            Err(error) => reml_result_err_payload(box_error(&error)),
        }
    }
}

unsafe fn box_error(error: &MemoryError) -> Value {
    let kind = match error.kind {
        MemoryErrorKind::PermissionDenied => 0,
        MemoryErrorKind::InvalidArgument => 1,
        MemoryErrorKind::OutOfMemory => 2,
        MemoryErrorKind::AlignmentError => 3,
        MemoryErrorKind::AlreadyExists => 4,
        MemoryErrorKind::NotFound => 5,
        MemoryErrorKind::Unsupported => 6,
        MemoryErrorKind::PolicyViolation => 7,
        MemoryErrorKind::SystemFailure => 8,
    };
    // 公開レコードのレイアウトとソース側のフィールド順を共通にする。
    let mut fields = [
        unsafe { reml_adt_new(kind, ptr::null_mut()) },
        unsafe { runtime_box_string(&error.message) },
        error.errno.map_or(ptr::null_mut(), |errno| unsafe {
            reml_box_i64(errno.into())
        }),
        error.stage.map_or(ptr::null_mut(), |stage| unsafe {
            reml_adt_new(
                match stage {
                    ReleaseStage::CloseBacking => 0,
                    ReleaseStage::Unmap => 1,
                },
                ptr::null_mut(),
            )
        }),
    ];
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    for field in fields {
        unsafe { dec_ref(field) };
    }
    record
}

fn request_field(request: Value, index: usize, count: usize) -> Result<Value> {
    p50_record_field(request, index, count)
        .ok_or_else(|| invalid("メモリ要求のフィールドが不正です"))
}

fn nonnegative(value: Value) -> Result<u64> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_INT {
        return Err(invalid("メモリ範囲には整数を指定してください"));
    }
    unsafe { reml_unbox_i64(value) }
        .try_into()
        .map_err(|_| invalid("メモリ範囲には非負値を指定してください"))
}

fn size(value: u64) -> Result<usize> {
    value
        .try_into()
        .map_err(|_| invalid("メモリ範囲が対象環境に収まりません"))
}

fn protection(value: Value) -> Result<Protection> {
    if unsafe { reml_is_ctor_tag(value, 0) } {
        Ok(Protection::ReadOnly)
    } else if unsafe { reml_is_ctor_tag(value, 1) } {
        Ok(Protection::ReadWrite)
    } else {
        Err(MemoryError::new(
            MemoryErrorKind::PolicyViolation,
            "実行可能なメモリ保護は公開提供元の対象外です",
        ))
    }
}

fn path(value: Value) -> Result<String> {
    if !unsafe { reml_path_has_native_style(value) } {
        return Err(invalid("対象OSのPath形式が必要です"));
    }
    unsafe { config_string_from_value(value) }
        .ok()
        .flatten()
        .filter(|path| !path.is_empty() && !path.contains('\0'))
        .ok_or_else(|| invalid("有効なPathが必要です"))
}

#[export_name = "reml_std_platform_system_memory_mmap_v1"]
pub extern "C" fn mmap(request: Value, launch: u64) -> Value {
    encoded((|| {
        authorize(launch, "memory")?;
        let field = |index| request_field(request, index, 6);
        let addr = field(0)?;
        let file = field(1)?;
        let flags = unsafe { runtime_set_values(field(2)?) }
            .ok_or_else(|| invalid("MmapFlagsの集合が必要です"))?;
        let len = size(nonnegative(field(3)?)?)?;
        let offset = field(4)?;
        let offset = if offset.is_null() {
            0
        } else {
            nonnegative(offset)?
        };
        let protection = protection(field(5)?)?;
        if !addr.is_null()
            || flags
                .iter()
                .any(|&flag| !(0..=2).any(|tag| unsafe { reml_is_ctor_tag(flag, tag) }))
        {
            return Err(MemoryError::new(
                MemoryErrorKind::Unsupported,
                "このマッピングのアドレスまたはフラグを指定できません",
            ));
        }
        let has = |tag| {
            flags
                .iter()
                .any(|&flag| unsafe { reml_is_ctor_tag(flag, tag) })
        };
        let shared = has(1);
        if (shared && has(0)) || (!file.is_null() && has(2)) {
            return Err(invalid("マッピングのフラグが競合しています"));
        }
        if file.is_null() {
            if shared || offset != 0 {
                return Err(invalid(
                    "匿名領域では共有フラグとファイルオフセットを指定できません",
                ));
            }
            install(OwnerKind::Mapped, || Memory::anonymous(len, protection))
        } else {
            authorize(launch, "filesystem")?;
            install(OwnerKind::Mapped, || {
                Memory::file(
                    Path::new(&path(file)?),
                    Some(len),
                    offset,
                    shared,
                    protection,
                )
            })
        }
    })())
}

#[export_name = "reml_std_platform_system_memory_map_file_v1"]
pub extern "C" fn map_file(file: Value, mode: Value, launch: u64) -> Value {
    encoded((|| {
        authorize(launch, "memory")?;
        authorize(launch, "filesystem")?;
        install(OwnerKind::Mapped, || {
            Memory::file(Path::new(&path(file)?), None, 0, false, protection(mode)?)
        })
    })())
}

#[export_name = "reml_std_platform_system_memory_shared_open_v1"]
pub extern "C" fn shared_open(request: Value, launch: u64) -> Value {
    encoded((|| {
        authorize(launch, "memory")?;
        authorize(launch, "process")?;
        let field = |index| request_field(request, index, 5);
        let create = field(0)?;
        if create.is_null() || unsafe { reml_get_type_tag(create) } != REML_TAG_BOOL {
            return Err(invalid("createにはBoolを指定してください"));
        }
        let flags = unsafe { runtime_set_values(field(1)?) }
            .ok_or_else(|| invalid("MmapFlagsの集合が必要です"))?;
        if flags
            .iter()
            .any(|&flag| !unsafe { reml_is_ctor_tag(flag, 1) })
        {
            return Err(MemoryError::new(
                MemoryErrorKind::Unsupported,
                "共有メモリ要求のflagsは空集合またはSharedを指定してください",
            ));
        }
        let name = unsafe { config_string_from_value(field(2)?) }
            .map_err(|_| invalid("共有メモリ名にはStrを指定してください"))?;
        let protection = protection(field(3)?)?;
        let len = size(nonnegative(field(4)?)?)?;
        install(OwnerKind::Shared, || {
            Memory::shared(
                name.as_deref(),
                len,
                unsafe { reml_unbox_bool(create) },
                protection,
            )
        })
    })())
}

#[export_name = "reml_std_platform_system_memory_map_shared_buffer_v1"]
pub extern "C" fn map_shared_buffer(name: RuntimeAbiString, len: u64, launch: u64) -> Value {
    encoded((|| {
        authorize(launch, "memory")?;
        authorize(launch, "process")?;
        let name =
            runtime_abi_string_from_abi(name).ok_or_else(|| invalid("共有メモリ名が必要です"))?;
        install(OwnerKind::Shared, || {
            Memory::shared(Some(&name), size(len)?, true, Protection::ReadWrite)
        })
    })())
}

#[export_name = "reml_std_platform_system_memory_shared_unlink_v1"]
pub extern "C" fn unlink(name: RuntimeAbiString, launch: u64) -> Value {
    encoded((|| {
        authorize(launch, "memory")?;
        authorize(launch, "process")?;
        let name =
            runtime_abi_string_from_abi(name).ok_or_else(|| invalid("共有メモリ名が必要です"))?;
        shared_unlink(&name)?;
        Ok(ptr::null_mut())
    })())
}

#[export_name = "reml_std_platform_system_memory_remap_v1"]
pub extern "C" fn remap(owner: Value, len: u64, launch: u64) -> Value {
    let result = authorize(launch, "memory")
        .and_then(|()| with_memory(owner, OwnerKind::Mapped, |memory| memory.remap(size(len)?)));
    record_outcome("memory.remap", "remap", result.as_ref().err());
    encoded(result.map(|()| ptr::null_mut()))
}

#[export_name = "reml_std_platform_system_memory_len_v1"]
pub extern "C" fn len(owner: Value, launch: u64) -> Value {
    encoded(authorize(launch, "memory").and_then(|()| {
        with_memory(owner, OwnerKind::Mapped, |memory| {
            Ok(unsafe { reml_box_u64(memory.len() as u64) })
        })
    }))
}

fn read(owner: Value, kind: OwnerKind, offset: u64, len: u64, launch: u64) -> Value {
    encoded(authorize(launch, "memory").and_then(|()| {
        with_memory(owner, kind, |memory| {
            let bytes = unsafe { memory.read(size(offset)?, size(len)?) }?;
            Ok(unsafe { runtime_box_bytes_array(&bytes) })
        })
    }))
}

fn write(owner: Value, kind: OwnerKind, offset: u64, bytes: Value, launch: u64) -> Value {
    encoded(authorize(launch, "memory").and_then(|()| {
        with_memory(owner, kind, |memory| {
            let bytes =
                unsafe { net_bytes_from_value(bytes) }.map_err(|message| invalid(&message))?;
            unsafe { memory.write(size(offset)?, &bytes) }?;
            Ok(ptr::null_mut())
        })
    }))
}

#[export_name = "reml_std_platform_system_memory_read_v1"]
pub extern "C" fn read_mapped(owner: Value, offset: u64, len: u64, launch: u64) -> Value {
    read(owner, OwnerKind::Mapped, offset, len, launch)
}

#[export_name = "reml_std_platform_system_memory_write_v1"]
pub extern "C" fn write_mapped(owner: Value, offset: u64, bytes: Value, launch: u64) -> Value {
    write(owner, OwnerKind::Mapped, offset, bytes, launch)
}

#[export_name = "reml_std_platform_system_memory_shared_read_v1"]
pub extern "C" fn read_shared(owner: Value, offset: u64, len: u64, launch: u64) -> Value {
    read(owner, OwnerKind::Shared, offset, len, launch)
}

#[export_name = "reml_std_platform_system_memory_shared_write_v1"]
pub extern "C" fn write_shared(owner: Value, offset: u64, bytes: Value, launch: u64) -> Value {
    write(owner, OwnerKind::Shared, offset, bytes, launch)
}

fn release(owner: Value, kind: OwnerKind, operation: &str, launch: u64) -> Value {
    let result = (|| {
        let memory = slot(owner, kind)?
            .memory
            .lock()
            .unwrap()
            .take()
            .ok_or_else(stale)?;
        // 権限で拒否した場合も、所有値を消費してランタイムが解放する。
        authorize(launch, "memory")?;
        memory.release()
    })();
    unsafe { dec_ref(owner) };
    record_outcome("memory.release", operation, result.as_ref().err());
    encoded(result.map(|()| ptr::null_mut()))
}

#[export_name = "reml_std_platform_system_memory_munmap_v1"]
pub extern "C" fn munmap(owner: Value, launch: u64) -> Value {
    release(owner, OwnerKind::Mapped, "munmap", launch)
}

#[export_name = "reml_std_platform_system_memory_unmap_v1"]
pub extern "C" fn unmap(owner: Value, launch: u64) -> Value {
    release(owner, OwnerKind::Mapped, "unmap", launch)
}

#[export_name = "reml_std_platform_system_memory_shared_close_v1"]
pub extern "C" fn shared_close(owner: Value, launch: u64) -> Value {
    release(owner, OwnerKind::Shared, "shared_close", launch)
}

fn transfer(
    owner: Value,
    source: OwnerKind,
    target: OwnerKind,
    operation: &str,
    launch: u64,
) -> Value {
    let result = (|| {
        authorize(launch, "memory")?;
        let mut source = slot(owner, source)?.memory.lock().unwrap();
        let memory = source.as_ref().ok_or_else(stale)?;
        if target == OwnerKind::Shared && !memory.shared_backing() {
            return Err(MemoryError::new(
                MemoryErrorKind::Unsupported,
                "共有オブジェクトの所有値だけを共有メモリへ移転できます",
            ));
        }
        let destination = new_slot(target)?;
        *slot(destination, target)
            .expect("作成した移転先")
            .memory
            .lock()
            .unwrap() = source.take();
        Ok(destination)
    })();
    record_outcome("memory.transfer", operation, result.as_ref().err());
    unsafe {
        match result {
            Ok(destination) => {
                dec_ref(owner);
                reml_result_ok_payload(destination)
            }
            Err(error) => {
                let error = box_error(&error);
                let fields = reml_tuple_from(2, [owner, error].as_mut_ptr());
                dec_ref(owner);
                dec_ref(error);
                reml_result_err_payload(fields)
            }
        }
    }
}

#[export_name = "reml_std_platform_system_memory_into_mapped_v1"]
pub extern "C" fn into_mapped(owner: Value, launch: u64) -> Value {
    transfer(
        owner,
        OwnerKind::Shared,
        OwnerKind::Mapped,
        "into_mapped",
        launch,
    )
}

#[export_name = "reml_std_platform_system_memory_into_shared_v1"]
pub extern "C" fn into_shared(owner: Value, launch: u64) -> Value {
    transfer(
        owner,
        OwnerKind::Mapped,
        OwnerKind::Shared,
        "into_shared",
        launch,
    )
}
