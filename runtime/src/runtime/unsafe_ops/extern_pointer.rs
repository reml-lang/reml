//! Foreign pointer ownership and per-call validation for fixed-argument C ABI calls.

use super::raise_ffi_borrow_panic;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};
use std::sync::Mutex;

type Destructor = unsafe extern "C" fn(*mut c_void);

/// C must return a non-null `FnPtr`. A null result enters Reml's panic path.
#[no_mangle]
pub extern "C" fn reml_extern_function_pointer_check_v1(address: *const c_void) {
    if address.is_null() {
        raise_ffi_borrow_panic("E7202: FFI function pointer is null");
    }
}

// Serialize layout and ownership checks through transfer commit. Release the lock before calling C.
static FOREIGN_CALL_LOCK: Mutex<()> = Mutex::new(());

struct ExternOwnedPointer {
    address: AtomicPtr<c_void>,
    active_borrows: AtomicUsize,
    release: Destructor,
    align: u64,
    opaque_identity: Option<Box<str>>,
    allocator_domain: Box<str>,
    mutable: bool,
}

impl Drop for ExternOwnedPointer {
    fn drop(&mut self) {
        let address = *self.address.get_mut();
        if !address.is_null() {
            unsafe { (self.release)(address) };
        }
    }
}

unsafe extern "C" fn drop_owned_pointer(payload: *mut c_void) {
    unsafe { drop(Box::from_raw(payload.cast::<ExternOwnedPointer>())) };
}

unsafe fn owned_payload(owner: *mut c_void) -> *const ExternOwnedPointer {
    extern "C" {
        fn reml_foreign_owner_payload_for(owner: *mut c_void, release: *mut c_void) -> *mut c_void;
    }
    unsafe { reml_foreign_owner_payload_for(owner, drop_owned_pointer as *mut c_void) }.cast()
}

/// # Safety
/// `owner` は null または呼び出し中に生存する Reml 値とする。
#[no_mangle]
pub unsafe extern "C" fn reml_extern_owned_pointer_is_live_v1(owner: *mut c_void) -> bool {
    (unsafe { owned_payload(owner).as_ref() })
        .is_some_and(|pointer| !pointer.address.load(Ordering::Acquire).is_null())
}

unsafe fn read_domain<'a>(domain: *const u8, len: u64) -> Option<&'a str> {
    let len = usize::try_from(len).ok()?;
    if domain.is_null() || len > isize::MAX as usize {
        return None;
    }
    std::str::from_utf8(unsafe { std::slice::from_raw_parts(domain, len) })
        .ok()
        .filter(|value| !value.trim().is_empty())
}

/// Legacy ABI for read-only owned returns. Passes the actual address and allocator.
///
/// # Safety
/// Same contract as `reml_extern_owned_pointer_adopt_v2`.
#[no_mangle]
pub unsafe extern "C" fn reml_extern_owned_pointer_adopt_v1(
    address: *mut c_void,
    release: Destructor,
    align: u64,
    domain: *const u8,
    len: u64,
) -> *mut c_void {
    unsafe { reml_extern_owned_pointer_adopt_v2(address, release, align, domain, len, 0) }
}

/// Stores the owned address returned by C, its layout, allocator, and mutability.
///
/// # Safety
/// A non-null `address` must be owned and releasable exactly once by `release`.
/// `domain` must point to `len` initialized bytes.
#[no_mangle]
pub unsafe extern "C" fn reml_extern_owned_pointer_adopt_v2(
    address: *mut c_void,
    release: Destructor,
    align: u64,
    domain: *const u8,
    len: u64,
    mutable: u64,
) -> *mut c_void {
    unsafe { adopt_pointer(address, release, align, domain, len, mutable != 0, None) }
}

/// # Safety
/// The address is owned and points to the named C object. Both strings must remain valid during adoption.
#[no_mangle]
pub unsafe extern "C" fn reml_extern_owned_opaque_pointer_adopt_v1(
    address: *mut c_void,
    release: Destructor,
    domain: *const u8,
    len: u64,
    identity: *const u8,
    identity_len: u64,
    mutable: u64,
) -> *mut c_void {
    let Some(identity) = (unsafe { read_domain(identity, identity_len) }) else {
        if !address.is_null() {
            unsafe { release(address) };
        }
        raise_ffi_borrow_panic("E7202: 不透明な C ハンドルの型名が無効です");
        return ptr::null_mut();
    };
    unsafe {
        adopt_pointer(
            address,
            release,
            1,
            domain,
            len,
            mutable != 0,
            Some(identity),
        )
    }
}

unsafe fn adopt_pointer(
    address: *mut c_void,
    release: Destructor,
    align: u64,
    domain: *const u8,
    len: u64,
    mutable: bool,
    opaque_identity: Option<&str>,
) -> *mut c_void {
    if address.is_null() {
        raise_ffi_borrow_panic("E7202: FFI owned pointer is null");
        return address;
    }
    if !align.is_power_of_two()
        || usize::try_from(align).map_or(true, |align| address.addr() % align != 0)
    {
        unsafe { release(address) };
        raise_ffi_borrow_panic("E7202: FFI owned pointer is misaligned");
        return ptr::null_mut();
    }
    let Some(domain) = (unsafe { read_domain(domain, len) }) else {
        unsafe { release(address) };
        raise_ffi_borrow_panic("E7202: FFI owned pointer allocator is invalid");
        return ptr::null_mut();
    };
    let payload = Box::into_raw(Box::new(ExternOwnedPointer {
        address: AtomicPtr::new(address),
        active_borrows: AtomicUsize::new(0),
        release,
        align,
        opaque_identity: opaque_identity.map(Into::into),
        allocator_domain: domain.into(),
        mutable,
    }))
    .cast();
    let owner =
        unsafe { crate::reml_foreign_owner_new(payload, drop_owned_pointer as *mut c_void) };
    if owner.is_null() {
        unsafe { drop_owned_pointer(payload) };
        raise_ffi_borrow_panic("E7202: FFI owned pointer registration failed");
    }
    owner
}

/// Legacy ABI for read-only borrows.
///
/// # Safety
/// `owner` must be null or a live ForeignOwner. The caller must prevent transfer during the borrow.
#[no_mangle]
pub unsafe extern "C" fn reml_extern_owned_pointer_borrow_v1(
    owner: *mut c_void,
    align: u64,
) -> *mut c_void {
    if !super::require_c_borrow_grant() {
        return ptr::null_mut();
    }
    if let Some(pointer) = unsafe { owned_payload(owner).as_ref() } {
        let address = pointer.address.load(Ordering::Acquire);
        if pointer.align == align && pointer.opaque_identity.is_none() && !address.is_null() {
            return address;
        }
    }
    raise_ffi_borrow_panic("E7201: FFI owned pointer is unavailable for borrowing");
    ptr::null_mut()
}

struct CallArgument {
    owner: *mut c_void,
    align: u64,
    release: Option<Destructor>,
    domain: *const u8,
    len: u64,
    mutable: bool,
    opaque_identity: Option<(*const u8, u64)>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Loan {
    Shared,
    Exclusive,
    Transfer,
}

enum PendingArgument {
    Pointer(CallArgument),
    RetainedCallback(*mut c_void),
    Callback {
        owner: *mut c_void,
        params: *const u8,
        arity: usize,
        result: u8,
    },
}

#[derive(Default)]
struct ForeignCall {
    args: Vec<PendingArgument>,
    addresses: Vec<*mut c_void>,
    borrows: Vec<(*const ExternOwnedPointer, Loan)>,
    callbacks: Vec<*mut c_void>,
    retained: Vec<*mut c_void>,
}

impl ForeignCall {
    fn return_callbacks(&mut self, legacy: bool) -> bool {
        let mut failed = false;
        for owner in self.callbacks.drain(..).rev() {
            failed |= unsafe { crate::ffi::callback::return_borrow(owner, legacy) };
        }
        failed
    }

    /// Updates the owners as a batch after validating every input.
    unsafe fn prepare(&mut self) -> Result<(), &'static str> {
        let _guard = FOREIGN_CALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut seen = BTreeMap::<*const ExternOwnedPointer, Loan>::new();
        for argument in &self.args {
            let arg = match argument {
                PendingArgument::Pointer(arg) => arg,
                PendingArgument::RetainedCallback(owner) => {
                    let token = unsafe { crate::ffi::callback::retained::prepare(*owner) };
                    if token.is_null() {
                        return Err("E7201: 保持型コールバックを登録できません");
                    }
                    self.addresses.push(token);
                    self.retained.push(token);
                    continue;
                }
                PendingArgument::Callback {
                    owner,
                    params,
                    arity,
                    result,
                } => {
                    let params = if *arity == 0 {
                        &[]
                    } else {
                        unsafe { std::slice::from_raw_parts(*params, *arity) }
                    };
                    let address =
                        unsafe { crate::ffi::callback::borrow_checked(*owner, params, *result) };
                    if address.is_null() {
                        return Err("ffi.callback.unavailable_for_borrow");
                    }
                    self.callbacks.push(*owner);
                    self.addresses.push(address);
                    continue;
                }
            };
            let payload = unsafe { owned_payload(arg.owner) };
            let pointer = unsafe { payload.as_ref() }
                .ok_or("ffi.wrap.ownership_violation: invalid ForeignPtr owner")?;
            let address = pointer.address.load(Ordering::Relaxed);
            let identity_matches = match (arg.opaque_identity, pointer.opaque_identity.as_deref()) {
                (None, None) => true,
                (Some((name, length)), Some(identity)) => {
                    (unsafe { read_domain(name, length) }) == Some(identity)
                }
                _ => false,
            };
            if address.is_null() || pointer.align != arg.align || !identity_matches {
                return Err(
                    "ffi.wrap.ownership_violation: ForeignPtr has moved or its layout differs",
                );
            }
            if arg.mutable && !pointer.mutable {
                return Err("ffi.wrap.ownership_violation: ForeignPtr is read-only");
            }
            let loan = if arg.release.is_some() {
                Loan::Transfer
            } else if arg.mutable {
                Loan::Exclusive
            } else {
                Loan::Shared
            };
            if let Some(release) = arg.release {
                let domain = unsafe { read_domain(arg.domain, arg.len) };
                if domain != Some(pointer.allocator_domain.as_ref())
                    || !ptr::fn_addr_eq(pointer.release, release)
                {
                    return Err(
                        "ffi.wrap.ownership_violation: allocator, destructor or mutability differs",
                    );
                }
            }
            let active = pointer.active_borrows.load(Ordering::Relaxed);
            if (loan != Loan::Shared && active != 0)
                || active >= usize::MAX - 1
                || seen
                    .insert(payload, loan)
                    .is_some_and(|previous| previous != Loan::Shared || loan != Loan::Shared)
            {
                return Err(
                    "ffi.wrap.ownership_violation: conflicting call arguments or active borrow",
                );
            }
            self.addresses.push(address);
        }
        self.borrows.reserve(seen.len());
        for (payload, loan) in seen {
            let pointer = unsafe { &*payload };
            match loan {
                Loan::Transfer => pointer.address.store(ptr::null_mut(), Ordering::Release),
                Loan::Exclusive => {
                    pointer.active_borrows.store(usize::MAX, Ordering::Relaxed);
                    self.borrows.push((payload, loan));
                }
                Loan::Shared => {
                    pointer.active_borrows.fetch_add(1, Ordering::Relaxed);
                    self.borrows.push((payload, loan));
                }
            }
        }
        Ok(())
    }
}

impl Drop for ForeignCall {
    fn drop(&mut self) {
        for token in self.retained.drain(..) {
            crate::ffi::callback::retained::finish_registration(token);
        }
        if !self.borrows.is_empty() {
            let _guard = FOREIGN_CALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            for &(payload, loan) in &self.borrows {
                let pointer = unsafe { &*payload };
                let active = &pointer.active_borrows;
                if loan == Loan::Exclusive {
                    active.store(0, Ordering::Relaxed);
                } else {
                    active.fetch_sub(1, Ordering::Relaxed);
                }
            }
        }
        self.return_callbacks(false);
    }
}

#[no_mangle]
pub extern "C" fn reml_extern_pointer_call_new_v1() -> *mut c_void {
    Box::into_raw(Box::<ForeignCall>::default()).cast()
}

/// # Safety
/// `call` must be uncommitted. `owner` and allocator storage must remain live until `finish`.
#[no_mangle]
pub unsafe extern "C" fn reml_extern_pointer_call_add_v1(
    call: *mut c_void,
    owner: *mut c_void,
    align: u64,
    release: Option<Destructor>,
    domain: *const u8,
    len: u64,
    mutable: u64,
) {
    let call = unsafe { &mut *call.cast::<ForeignCall>() };
    call.args.push(PendingArgument::Pointer(CallArgument {
        owner,
        align,
        release,
        domain,
        len,
        mutable: mutable != 0,
        opaque_identity: None,
    }));
}

/// # Safety
/// The call, owner, and literal metadata must stay live until finish.
#[no_mangle]
pub unsafe extern "C" fn reml_extern_pointer_call_add_opaque_v1(
    call: *mut c_void,
    owner: *mut c_void,
    identity: *const u8,
    identity_len: u64,
    release: Option<Destructor>,
    domain: *const u8,
    len: u64,
    mutable: u64,
) {
    let call = unsafe { &mut *call.cast::<ForeignCall>() };
    call.args.push(PendingArgument::Pointer(CallArgument {
        owner,
        align: 1,
        release,
        domain,
        len,
        mutable: mutable != 0,
        opaque_identity: Some((identity, identity_len)),
    }));
}

/// # Safety
/// `call` must be uncommitted. All inputs must stay live through the end of the call.
#[no_mangle]
pub unsafe extern "C" fn reml_extern_pointer_call_add_callback_v1(
    call: *mut c_void,
    owner: *mut c_void,
    params: *const u8,
    arity: usize,
    result: u8,
) {
    let call = unsafe { &mut *call.cast::<ForeignCall>() };
    call.args.push(PendingArgument::Callback {
        owner,
        params,
        arity,
        result,
    });
}

/// # Safety
/// `call` は準備前で、`owner` は呼び出し終了まで生存しているコールバックとする。
#[no_mangle]
pub unsafe extern "C" fn reml_extern_pointer_call_add_retained_callback_v1(call: *mut c_void, owner: *mut c_void) {
    let call = unsafe { &mut *call.cast::<ForeignCall>() };
    call.args.push(PendingArgument::RetainedCallback(owner));
}

/// On input validation failure, drops the call state and signals a panic without changing ownership.
///
/// # Safety
/// Commit `call` exactly once. Read the addresses and call `finish` only after a successful commit.
#[no_mangle]
pub unsafe extern "C" fn reml_extern_pointer_call_prepare_v1(call: *mut c_void) -> *mut c_void {
    let mut scope = unsafe { Box::from_raw(call.cast::<ForeignCall>()) };
    let borrows = scope.args.iter().any(|argument| match argument {
        PendingArgument::Pointer(pointer) => pointer.release.is_none(),
        PendingArgument::Callback { .. } | PendingArgument::RetainedCallback(_) => true,
    });
    if borrows && !super::require_c_borrow_grant() {
        return ptr::null_mut();
    }
    match unsafe { scope.prepare() } {
        Ok(()) => Box::into_raw(scope).cast(),
        Err(message) => {
            raise_ffi_borrow_panic(message);
            ptr::null_mut()
        }
    }
}

/// # Safety
/// `call` must be committed, and `index` must identify an argument added to the call.
#[no_mangle]
pub unsafe extern "C" fn reml_extern_pointer_call_address_v1(
    call: *mut c_void,
    index: u64,
) -> *mut c_void {
    let scope = unsafe { &*call.cast::<ForeignCall>() };
    scope.addresses[index as usize]
}

/// # Safety
/// Finish `call` exactly once after C returns and before releasing the owned argument references.
#[no_mangle]
pub unsafe extern "C" fn reml_extern_pointer_call_finish_v1(call: *mut c_void) {
    let mut scope = unsafe { Box::from_raw(call.cast::<ForeignCall>()) };
    scope.return_callbacks(true);
}

/// 呼び出し中に発生したコールバック失敗をRemlの `Err` として返す。成功時はnullを返す。
///
/// # Safety
/// `call` は準備が成功した呼び出しとし、Cから戻った後に一度だけ終了する。
/// 所有ポインタを返すC関数では、戻り値と宣言済みの解放関数を渡す。
#[no_mangle]
pub unsafe extern "C" fn reml_extern_pointer_call_finish_v2(
    call: *mut c_void,
    address: *mut c_void,
    release: Option<Destructor>,
) -> *mut c_void {
    let mut scope = unsafe { Box::from_raw(call.cast::<ForeignCall>()) };
    let failed = scope.return_callbacks(false);
    drop(scope);
    if !failed {
        return ptr::null_mut();
    }
    if let Some(release) = release.filter(|_| !address.is_null()) {
        unsafe { release(address) };
    }
    crate::ffi::callback::call_failed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    unsafe extern "C" fn release(address: *mut c_void) {
        let allocation = unsafe { Box::from_raw(address.cast::<Arc<AtomicUsize>>()) };
        allocation.fetch_add(1, Ordering::Relaxed);
    }

    fn call(owner: *mut c_void, transferring: bool) -> ForeignCall {
        let mut call = ForeignCall::default();
        call.args.push(PendingArgument::Pointer(CallArgument {
            owner,
            align: std::mem::align_of::<Arc<AtomicUsize>>() as u64,
            release: transferring.then_some(release),
            domain: b"test".as_ptr(),
            len: 4,
            mutable: false,
            opaque_identity: None,
        }));
        call
    }

    #[test]
    fn active_borrow_must_end_before_foreign_transfer() {
        let releases = Arc::new(AtomicUsize::new(0));
        let address = Box::into_raw(Box::new(Arc::clone(&releases))).cast::<c_void>();
        let owner = unsafe {
            reml_extern_owned_pointer_adopt_v1(
                address,
                release,
                std::mem::align_of::<Arc<AtomicUsize>>() as u64,
                b"test".as_ptr(),
                4,
            )
        };
        let mut read = call(owner, false);
        assert_eq!(unsafe { read.prepare() }, Ok(()));
        let mut pending = call(owner, true);
        assert!(unsafe { pending.prepare() }
            .unwrap_err()
            .contains("active borrow"));
        drop(read);
        let mut moved = call(owner, true);
        assert_eq!(unsafe { moved.prepare() }, Ok(()));
        assert_eq!(moved.addresses, [address]);
        assert!(unsafe { call(owner, false).prepare() }
            .unwrap_err()
            .contains("has moved"));
        unsafe { release(moved.addresses[0]) };
        drop(moved);
        unsafe { crate::dec_ref(owner) };
        assert_eq!(releases.load(Ordering::Relaxed), 1);
    }
}
