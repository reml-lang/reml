//! 低水準ProcessHandleと標準Childの間で、子プロセスの所有権を移す。

use super::*;
use crate::launch_capability_abi::native_launch_grant;
use crate::reml_tuple_from;
use crate::system::audit::record_process_transfer;
use crate::system_process_abi::{new_system_child_slot, runtime_system_child_from_value};

const INTO_CHILD: &str = "std.platform.system.process.into_child";
const FROM_CHILD: &str = "std.platform.system.process.from_child";

#[export_name = "reml_std_platform_system_process_into_child_v1"]
pub extern "C" fn into_child(handle: *mut c_void, launch_id: u64) -> *mut c_void {
    let raw_token = !handle.is_null()
        && (handle as usize) & !PROCESS_HANDLE_TOKEN_MASK == PROCESS_HANDLE_TOKEN_PREFIX;
    if raw_token {
        let error = ProcessError::new(
            ProcessErrorKind::Unsupported,
            "数値トークンは所有ハンドルとして移転できません",
        )
        .with_context(INTO_CHILD);
        record_process_transfer(None, INTO_CHILD, Some(error.kind.as_str()));
        return transfer_result(std::ptr::null_mut(), Err(error));
    }
    let result = move_into_child(handle, launch_id);
    if let Err(error) = &result {
        with_process_handle_mut(handle, |child| {
            record_process_transfer(Some(child), INTO_CHILD, Some(error.kind.as_str()));
        })
        .unwrap_or_else(|| record_process_transfer(None, INTO_CHILD, Some(error.kind.as_str())));
    }
    transfer_result(handle, result)
}

fn move_into_child(handle: *mut c_void, launch_id: u64) -> ProcessResult<*mut c_void> {
    authorize_transfer(launch_id, INTO_CHILD)?;
    let token = PROCESS_HANDLE_OWNERS
        .lock()
        .unwrap()
        .get(&(handle as usize))
        .copied()
        .ok_or_else(|| stale_process_handle(INTO_CHILD))?;
    let source = PROCESS_HANDLES
        .lock()
        .unwrap()
        .get(&token)
        .cloned()
        .ok_or_else(|| stale_process_handle(INTO_CHILD))?;

    let destination = new_system_child_slot(false);
    let Some(destination_slot) = runtime_system_child_from_value(destination) else {
        return Err(ProcessError::new(
            ProcessErrorKind::SpawnFailed,
            "Childの移転先を確保できませんでした",
        )
        .with_context(INTO_CHILD));
    };
    let mut source = source.lock().unwrap();
    if source.is_none() || PROCESS_HANDLES.lock().unwrap().remove(&token).is_none() {
        unsafe { dec_ref(destination) };
        return Err(stale_process_handle(INTO_CHILD));
    }
    let child = source
        .take()
        .expect("確認済みの所有ハンドルには子プロセスがいる");
    drop(source);
    record_process_transfer(Some(&child), INTO_CHILD, None);
    destination_slot.set_child(child);
    Ok(destination)
}

#[export_name = "reml_std_platform_system_process_from_child_v1"]
pub extern "C" fn from_child(owner: *mut c_void, launch_id: u64) -> *mut c_void {
    let result = move_from_child(owner, launch_id);
    if let Err(error) = &result {
        let observed = runtime_system_child_from_value(owner).and_then(|source| {
            source
                .with_child(|child| {
                    record_process_transfer(Some(child), FROM_CHILD, Some(error.kind.as_str()));
                    Ok(())
                })
                .ok()
        });
        if observed.is_none() {
            record_process_transfer(None, FROM_CHILD, Some(error.kind.as_str()));
        }
    }
    transfer_result(owner, result)
}

fn move_from_child(owner: *mut c_void, launch_id: u64) -> ProcessResult<*mut c_void> {
    authorize_transfer(launch_id, FROM_CHILD)?;
    let source =
        runtime_system_child_from_value(owner).ok_or_else(|| stale_process_handle(FROM_CHILD))?;
    if source.is_scoped() {
        return Err(ProcessError::new(
            ProcessErrorKind::Unsupported,
            "管理スコープから借りたChildは移転できません",
        )
        .with_context(FROM_CHILD));
    }
    let token = required_process_handle_token(FROM_CHILD)?;
    let destination = registered_process_owner(token, FROM_CHILD)?;
    let Some(child) = source.take_child() else {
        unsafe { dec_ref(destination) };
        return Err(stale_process_handle(FROM_CHILD));
    };
    record_process_transfer(Some(&child), FROM_CHILD, None);
    register_process_handle(token, child);
    Ok(destination)
}

fn authorize_transfer(launch_id: u64, operation: &'static str) -> ProcessResult<()> {
    if !cfg!(any(unix, windows)) {
        return Err(ProcessError::new(
            ProcessErrorKind::Unsupported,
            "子プロセスを移転できる提供元がありません",
        )
        .with_context(operation));
    }
    if native_launch_grant(launch_id, "process")
        .flatten()
        .is_none()
    {
        return Err(ProcessError::new(
            ProcessErrorKind::PermissionDenied,
            "子プロセスの移転には起動時のprocessの許可が必要です",
        )
        .with_context(operation));
    }
    ensure_process_capability(EFFECTS_PROCESS).map_err(|error| error.with_context(operation))
}

fn transfer_result(source: *mut c_void, result: ProcessResult<*mut c_void>) -> *mut c_void {
    unsafe {
        match result {
            Ok(destination) => {
                dec_ref(source);
                reml_result_ok_payload(destination)
            }
            Err(error) => {
                // 組のレコードは生成コードが読むソース側のフィールド順を使う。
                let error = runtime_box_process_error(&error);
                let payload = reml_tuple_from(2, [source, error].as_mut_ptr());
                dec_ref(source);
                dec_ref(error);
                reml_result_err_payload(payload)
            }
        }
    }
}
