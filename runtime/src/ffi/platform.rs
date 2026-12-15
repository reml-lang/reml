//! High-level provider boundary for `std.interop.ffi` and `std.interop.resource`.
//!
//! Uses generation-tagged handles to validate loader, symbol, arena, and borrow lifetimes.
//! Missing providers and stale handles fail closed with an `FfiError`.

use std::marker::PhantomData;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use super::{FfiError, FfiErrorKind};

const PROVIDER_MISSING: &str = "interop.ffi.provider_missing";
const STALE_HANDLE: &str = "interop.resource.stale_handle";
const CLOSED_LIBRARY: &str = "interop.ffi.library_closed";
const ARENA_LIMIT: &str = "interop.ffi.arena_limit_exceeded";
const RESOURCE_CLOSED: &str = "interop.resource.closed";
const RESOURCE_BORROW_LIMIT: &str = "interop.resource.borrow_limit";
const RESOURCE_TRANSFER_DENIED: &str = "interop.resource.transfer_denied";
const RESOURCE_TRANSFER_BUSY: &str = "interop.resource.transfer_busy";

const RESOURCE_OPEN: usize = 0;
const RESOURCE_CLOSING: usize = 1;
const RESOURCE_CLOSED_STATE: usize = 2;
const RESOURCE_TRANSFERRED: usize = 3;

/// Dynamic library lookup policy.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LibraryOptions {
    /// Uses the current process's local loader namespace.
    #[default]
    Local,
}

/// Library lease held by the provider.
pub trait DynamicLibraryLease: Send + Sync {
    fn symbol(&self, name: &str) -> Result<Arc<dyn ForeignFunctionLease>, FfiError>;
}

/// Typed function lease held by the provider.
pub trait ForeignFunctionLease: Send + Sync {
    fn call(&self, arguments: &[u8]) -> Result<Vec<u8>, FfiError>;
}

/// High-level FFI provider connected by the native profile.
pub trait FfiProvider: Send + Sync {
    fn load(
        &self,
        path: &Path,
        options: LibraryOptions,
    ) -> Result<Arc<dyn DynamicLibraryLease>, FfiError>;
}

#[derive(Default)]
struct ProviderRegistry {
    generation: u64,
    provider: Option<Arc<dyn FfiProvider>>,
}

static PROVIDERS: OnceLock<RwLock<ProviderRegistry>> = OnceLock::new();
static NEXT_PROVIDER_GENERATION: AtomicU64 = AtomicU64::new(1);

fn providers() -> &'static RwLock<ProviderRegistry> {
    PROVIDERS.get_or_init(|| RwLock::new(ProviderRegistry::default()))
}

/// Replaces the native FFI provider and returns the new generation.
pub fn install_provider(provider: Arc<dyn FfiProvider>) -> u64 {
    let generation = NEXT_PROVIDER_GENERATION
        .fetch_add(1, Ordering::Relaxed)
        .max(1);
    *providers().write().expect("interop provider registry") = ProviderRegistry {
        generation,
        provider: Some(provider),
    };
    generation
}

/// Removes the provider. Existing handles fail closed on generation mismatch.
pub fn clear_provider() {
    let generation = NEXT_PROVIDER_GENERATION
        .fetch_add(1, Ordering::Relaxed)
        .max(1);
    *providers().write().expect("interop provider registry") = ProviderRegistry {
        generation,
        provider: None,
    };
}

fn current_provider() -> Result<(u64, Arc<dyn FfiProvider>), FfiError> {
    let registry = providers().read().expect("interop provider registry");
    registry
        .provider
        .clone()
        .map(|provider| (registry.generation, provider))
        .ok_or_else(|| {
            FfiError::new(
                FfiErrorKind::UnsupportedPlatform,
                "native FFI providerが未接続です",
            )
            .with_code(PROVIDER_MISSING)
        })
}

fn validate_generation(generation: u64) -> Result<(), FfiError> {
    let registry = providers().read().expect("interop provider registry");
    if registry.provider.is_some() && registry.generation == generation {
        Ok(())
    } else {
        Err(FfiError::new(
            FfiErrorKind::OwnershipViolation,
            "FFI handleのprovider世代が一致しません",
        )
        .with_code(STALE_HANDLE))
    }
}

struct LibraryState {
    generation: u64,
    closed: AtomicBool,
    lease: Arc<dyn DynamicLibraryLease>,
}

/// Opaque library handle retaining its generation and loader lease.
#[derive(Clone)]
pub struct DynamicLibrary(Arc<LibraryState>);

impl std::fmt::Debug for DynamicLibrary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DynamicLibrary")
            .field("generation", &self.0.generation)
            .field("closed", &self.0.closed.load(Ordering::Acquire))
            .finish_non_exhaustive()
    }
}

/// Typed handle that shares the function lease and original library lease.
pub struct ForeignFunction<Args, Ret> {
    library: Arc<LibraryState>,
    lease: Arc<dyn ForeignFunctionLease>,
    marker: PhantomData<fn(&Args) -> Ret>,
}

impl<Args, Ret> Clone for ForeignFunction<Args, Ret> {
    fn clone(&self) -> Self {
        Self {
            library: self.library.clone(),
            lease: self.lease.clone(),
            marker: PhantomData,
        }
    }
}

/// Closed set of layouts representable in the high-level FFI carrier.
pub trait ForeignLayout: Sized {
    fn marshal(&self) -> Result<Vec<u8>, FfiError>;
    fn unmarshal(bytes: &[u8]) -> Result<Self, FfiError>;
}

/// Marshaled value retaining its arena lease.
pub struct ForeignValue<T> {
    bytes: Arc<[u8]>,
    arena: Arc<ArenaState>,
    marker: PhantomData<T>,
}

impl<T> Drop for ForeignValue<T> {
    fn drop(&mut self) {
        self.arena
            .used
            .fetch_sub(self.bytes.len(), Ordering::AcqRel);
    }
}

struct ArenaState {
    limit: usize,
    used: AtomicUsize,
}

/// Foreign allocation arena with a finite budget.
#[derive(Clone)]
pub struct ForeignArena(Arc<ArenaState>);

/// Creates a bounded arena.
pub fn arena(limit: usize) -> Result<ForeignArena, FfiError> {
    if limit == 0 {
        return Err(FfiError::new(
            FfiErrorKind::InvalidArgument,
            "arena limitは1以上である必要があります",
        )
        .with_code(ARENA_LIMIT));
    }
    Ok(ForeignArena(Arc::new(ArenaState {
        limit,
        used: AtomicUsize::new(0),
    })))
}

/// Acquires a library lease from the provider.
pub fn load(path: &Path, options: LibraryOptions) -> Result<DynamicLibrary, FfiError> {
    let (generation, provider) = current_provider()?;
    let lease = provider.load(path, options)?;
    Ok(DynamicLibrary(Arc::new(LibraryState {
        generation,
        closed: AtomicBool::new(false),
        lease,
    })))
}

/// Closes the library. Issued functions keep the loader lease alive until final release.
pub fn close_library(library: DynamicLibrary) -> Result<(), FfiError> {
    validate_generation(library.0.generation)?;
    if library.0.closed.swap(true, Ordering::AcqRel) {
        return Err(FfiError::new(
            FfiErrorKind::OwnershipViolation,
            "libraryは既に閉じられています",
        )
        .with_code(CLOSED_LIBRARY));
    }
    Ok(())
}

/// Resolves a typed symbol from the library.
pub fn symbol<Args, Ret>(
    library: &DynamicLibrary,
    name: &str,
) -> Result<ForeignFunction<Args, Ret>, FfiError> {
    validate_generation(library.0.generation)?;
    if library.0.closed.load(Ordering::Acquire) {
        return Err(FfiError::new(
            FfiErrorKind::OwnershipViolation,
            "closed libraryからsymbolを取得できません",
        )
        .with_code(CLOSED_LIBRARY));
    }
    let lease = library.0.lease.symbol(name)?;
    Ok(ForeignFunction {
        library: library.0.clone(),
        lease,
        marker: PhantomData,
    })
}

/// Invokes a typed function through the provider.
pub fn call<Args: ForeignLayout, Ret: ForeignLayout>(
    function: &ForeignFunction<Args, Ret>,
    arguments: &Args,
) -> Result<Ret, FfiError> {
    validate_generation(function.library.generation)?;
    let arguments = arguments.marshal()?;
    let result = function.lease.call(&arguments)?;
    Ret::unmarshal(&result)
}

/// Commits a value to the arena and returns a carrier with an arena lease.
pub fn marshal<T: ForeignLayout>(
    value: &T,
    arena: &mut ForeignArena,
) -> Result<ForeignValue<T>, FfiError> {
    let bytes = value.marshal()?;
    let size = bytes.len();
    let reservation = arena
        .0
        .used
        .fetch_update(Ordering::AcqRel, Ordering::Acquire, |used| {
            used.checked_add(size).filter(|next| *next <= arena.0.limit)
        });
    if reservation.is_err() {
        return Err(FfiError::new(
            FfiErrorKind::InvalidArgument,
            "arena limitを超えるmarshalを拒否しました",
        )
        .with_code(ARENA_LIMIT));
    }
    Ok(ForeignValue {
        bytes: bytes.into(),
        arena: arena.0.clone(),
        marker: PhantomData,
    })
}

/// Restores a typed value from the carrier.
pub fn unmarshal<T: ForeignLayout>(value: &ForeignValue<T>) -> Result<T, FfiError> {
    let _lease = &value.arena;
    T::unmarshal(&value.bytes)
}

type ReleaseCallback<T> = Box<dyn FnOnce(Arc<T>) + Send + 'static>;

struct OwnedState<T> {
    value: Mutex<Option<Arc<T>>>,
    release: Mutex<Option<ReleaseCallback<T>>>,
    next_generation: AtomicU64,
    active_borrows: AtomicUsize,
    max_active_borrows: AtomicUsize,
    allow_transfer: AtomicBool,
    state: AtomicUsize,
    released: AtomicBool,
}

impl<T> OwnedState<T> {
    fn finalize(&self) {
        if self.released.swap(true, Ordering::AcqRel) {
            return;
        }
        let value = self.value.lock().expect("resource value").take();
        let release = self.release.lock().expect("resource release").take();
        if let (Some(value), Some(release)) = (value, release) {
            release(value);
        }
        self.state.store(RESOURCE_CLOSED_STATE, Ordering::Release);
    }

    fn finish_deferred_close(&self) {
        if self.state.load(Ordering::Acquire) == RESOURCE_CLOSING
            && self.active_borrows.load(Ordering::Acquire) == 0
        {
            self.finalize();
        }
    }
}

impl<T> Drop for OwnedState<T> {
    fn drop(&mut self) {
        self.finalize();
    }
}

/// High-level resource handle representing a unique owner.
pub struct OwnedHandle<T>(Arc<OwnedState<T>>);

impl<T> std::fmt::Debug for OwnedHandle<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OwnedHandle")
            .field("state", &self.0.state.load(Ordering::Acquire))
            .field(
                "active_borrows",
                &self.0.active_borrows.load(Ordering::Acquire),
            )
            .finish_non_exhaustive()
    }
}

impl<T> OwnedHandle<T> {
    pub fn new(value: T) -> Self {
        match owned(value, |_| {}) {
            Ok(handle) => handle,
            Err(_) => unreachable!("infallible owned resource construction"),
        }
    }

    pub fn with_release(value: T, release: impl FnOnce(Arc<T>) + Send + 'static) -> Self {
        match owned(value, release) {
            Ok(handle) => handle,
            Err(_) => unreachable!("infallible owned resource construction"),
        }
    }

    fn from_parts(value: T, release: ReleaseCallback<T>) -> Self {
        Self(Arc::new(OwnedState {
            value: Mutex::new(Some(Arc::new(value))),
            release: Mutex::new(Some(release)),
            next_generation: AtomicU64::new(1),
            active_borrows: AtomicUsize::new(0),
            max_active_borrows: AtomicUsize::new(usize::MAX),
            allow_transfer: AtomicBool::new(true),
            state: AtomicUsize::new(RESOURCE_OPEN),
            released: AtomicBool::new(false),
        }))
    }
}

/// Bounded borrow and transfer policy for resource owners.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceLimit {
    pub max_active_borrows: usize,
    pub allow_transfer: bool,
}

/// Supported destinations for ownership transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnershipTarget {
    NativeHost,
}

/// Unique owner token after transfer.
pub struct TransferredHandle<T>(Arc<OwnedState<T>>);

impl<T> std::fmt::Debug for TransferredHandle<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TransferredHandle").finish_non_exhaustive()
    }
}

impl<T> TransferredHandle<T> {
    pub fn get(&self) -> Result<Arc<T>, FfiError> {
        self.0
            .value
            .lock()
            .expect("resource value")
            .clone()
            .ok_or_else(resource_closed)
    }
}

/// Generation-tagged borrow token valid only within the callback scope.
#[derive(Clone)]
pub struct BorrowedHandle<T> {
    owner: Arc<OwnedState<T>>,
    generation: u64,
    active: Arc<AtomicBool>,
}

impl<T> BorrowedHandle<T> {
    /// Borrow generation used to correlate audits and diagnostics.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn get(&self) -> Result<Arc<T>, FfiError> {
        if self.active.load(Ordering::Acquire)
            && self.owner.state.load(Ordering::Acquire) == RESOURCE_OPEN
        {
            self.owner
                .value
                .lock()
                .expect("resource value")
                .clone()
                .ok_or_else(stale_borrow)
        } else {
            Err(stale_borrow())
        }
    }
}

fn stale_borrow() -> FfiError {
    FfiError::new(
        FfiErrorKind::OwnershipViolation,
        "borrow callback scopeを外れたhandleです",
    )
    .with_code(STALE_HANDLE)
}

fn resource_closed() -> FfiError {
    FfiError::new(
        FfiErrorKind::OwnershipViolation,
        "resourceはclosingまたはclosedです",
    )
    .with_code(RESOURCE_CLOSED)
}

struct BorrowGuard<T> {
    active: Arc<AtomicBool>,
    owner: Arc<OwnedState<T>>,
}

impl<T> Drop for BorrowGuard<T> {
    fn drop(&mut self) {
        self.active.store(false, Ordering::Release);
        self.owner.active_borrows.fetch_sub(1, Ordering::AcqRel);
        self.owner.finish_deferred_close();
    }
}

/// Invalidates the borrow token on success, error, or panic.
pub fn borrow<T, U>(
    handle: &OwnedHandle<T>,
    use_handle: impl FnOnce(BorrowedHandle<T>) -> Result<U, FfiError>,
) -> Result<U, FfiError> {
    if handle.0.state.load(Ordering::Acquire) != RESOURCE_OPEN {
        return Err(resource_closed());
    }
    let reservation =
        handle
            .0
            .active_borrows
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |active| {
                (active < handle.0.max_active_borrows.load(Ordering::Acquire)).then_some(active + 1)
            });
    if reservation.is_err() {
        return Err(FfiError::new(
            FfiErrorKind::OwnershipViolation,
            "resourceの同時borrow上限に達しました",
        )
        .with_code(RESOURCE_BORROW_LIMIT));
    }
    let generation = handle.0.next_generation.fetch_add(1, Ordering::AcqRel);
    let active = Arc::new(AtomicBool::new(true));
    let guard = BorrowGuard {
        active: active.clone(),
        owner: handle.0.clone(),
    };
    let borrowed = BorrowedHandle {
        owner: handle.0.clone(),
        generation,
        active,
    };
    let result = use_handle(borrowed);
    drop(guard);
    result
}

/// Registers the raw resource and release callback with an owner that releases exactly once.
pub fn owned<T>(
    value: T,
    release: impl FnOnce(Arc<T>) + Send + 'static,
) -> Result<OwnedHandle<T>, (T, FfiError)> {
    Ok(OwnedHandle::from_parts(value, Box::new(release)))
}

/// Marks the owner as closing and releases it immediately if it has no active borrows.
pub fn close_resource<T>(handle: OwnedHandle<T>) -> Result<(), FfiError> {
    if handle
        .0
        .state
        .compare_exchange(
            RESOURCE_OPEN,
            RESOURCE_CLOSING,
            Ordering::AcqRel,
            Ordering::Acquire,
        )
        .is_err()
    {
        handle.0.finalize();
        return Err(resource_closed());
    }
    handle.0.finish_deferred_close();
    Ok(())
}

/// Returns true for closing, closed, or transferred owners.
pub fn is_closed<T>(handle: &OwnedHandle<T>) -> bool {
    handle.0.state.load(Ordering::Acquire) != RESOURCE_OPEN
}

/// Sets the policy and returns the same owner.
pub fn limit<T>(handle: OwnedHandle<T>, policy: ResourceLimit) -> OwnedHandle<T> {
    handle
        .0
        .max_active_borrows
        .store(policy.max_active_borrows, Ordering::Release);
    handle
        .0
        .allow_transfer
        .store(policy.allow_transfer, Ordering::Release);
    handle
}

/// Transfers ownership responsibility to the native host token only after successful validation.
pub fn transfer<T>(
    handle: OwnedHandle<T>,
    _target: OwnershipTarget,
) -> Result<TransferredHandle<T>, (OwnedHandle<T>, FfiError)> {
    if !handle.0.allow_transfer.load(Ordering::Acquire) {
        return Err((
            handle,
            FfiError::new(
                FfiErrorKind::OwnershipViolation,
                "resource transferは禁止されています",
            )
            .with_code(RESOURCE_TRANSFER_DENIED),
        ));
    }
    if handle.0.active_borrows.load(Ordering::Acquire) != 0 {
        return Err((
            handle,
            FfiError::new(
                FfiErrorKind::OwnershipViolation,
                "active borrow中はtransferできません",
            )
            .with_code(RESOURCE_TRANSFER_BUSY),
        ));
    }
    if handle
        .0
        .state
        .compare_exchange(
            RESOURCE_OPEN,
            RESOURCE_TRANSFERRED,
            Ordering::AcqRel,
            Ordering::Acquire,
        )
        .is_err()
    {
        return Err((handle, resource_closed()));
    }
    let state = handle.0.clone();
    drop(handle);
    Ok(TransferredHandle(state))
}

#[cfg(test)]
mod tests {
    use super::*;

    impl ForeignLayout for u64 {
        fn marshal(&self) -> Result<Vec<u8>, FfiError> {
            Ok(self.to_le_bytes().to_vec())
        }

        fn unmarshal(bytes: &[u8]) -> Result<Self, FfiError> {
            let bytes: [u8; 8] = bytes.try_into().map_err(|_| {
                FfiError::new(FfiErrorKind::InvalidArgument, "u64 layout size mismatch")
            })?;
            Ok(u64::from_le_bytes(bytes))
        }
    }

    struct EchoFunction;
    impl ForeignFunctionLease for EchoFunction {
        fn call(&self, arguments: &[u8]) -> Result<Vec<u8>, FfiError> {
            Ok(arguments.to_vec())
        }
    }

    struct EchoLibrary;
    impl DynamicLibraryLease for EchoLibrary {
        fn symbol(&self, name: &str) -> Result<Arc<dyn ForeignFunctionLease>, FfiError> {
            (name == "echo")
                .then(|| Arc::new(EchoFunction) as Arc<dyn ForeignFunctionLease>)
                .ok_or_else(|| {
                    FfiError::new(FfiErrorKind::SymbolNotFound, "symbol missing")
                        .with_symbol_name(name)
                })
        }
    }

    struct EchoProvider;
    impl FfiProvider for EchoProvider {
        fn load(
            &self,
            _path: &Path,
            _options: LibraryOptions,
        ) -> Result<Arc<dyn DynamicLibraryLease>, FfiError> {
            Ok(Arc::new(EchoLibrary))
        }
    }

    #[test]
    fn provider_generation_close_and_function_lease_fail_close() {
        install_provider(Arc::new(EchoProvider));
        let library = load(Path::new("self"), LibraryOptions::Local).unwrap();
        let function = symbol::<u64, u64>(&library, "echo").unwrap();
        assert_eq!(call(&function, &42).unwrap(), 42);
        close_library(library.clone()).unwrap();
        assert_eq!(
            symbol::<u64, u64>(&library, "echo")
                .err()
                .expect("closed library error")
                .diagnostic_code(),
            Some(CLOSED_LIBRARY)
        );
        assert_eq!(
            call(&function, &7).unwrap(),
            7,
            "functionがloader leaseを保持する"
        );
        clear_provider();
        assert_eq!(
            call(&function, &7).unwrap_err().diagnostic_code(),
            Some(STALE_HANDLE)
        );
    }

    #[test]
    fn arena_reserves_before_commit_and_foreign_value_keeps_lease() {
        let mut arena = arena(8).unwrap();
        let value = marshal(&9_u64, &mut arena).unwrap();
        assert_eq!(unmarshal(&value).unwrap(), 9);
        assert_eq!(
            marshal(&10_u64, &mut arena)
                .err()
                .expect("arena limit error")
                .diagnostic_code(),
            Some(ARENA_LIMIT)
        );
        drop(value);
        let reused = marshal(&10_u64, &mut arena).expect("drop後にbudgetを再利用");
        assert_eq!(unmarshal(&reused).unwrap(), 10);
    }

    #[test]
    fn escaped_borrow_is_stale_after_callback() {
        let owned = OwnedHandle::new(11_u64);
        let mut escaped = None;
        borrow(&owned, |borrowed| {
            assert_eq!(*borrowed.get()?, 11);
            escaped = Some(borrowed);
            Ok(())
        })
        .unwrap();
        assert_eq!(
            escaped.unwrap().get().unwrap_err().diagnostic_code(),
            Some(STALE_HANDLE)
        );
    }

    #[test]
    fn borrow_err_return_and_panic_always_invalidate_token() {
        let owned = OwnedHandle::new(12_u64);
        let mut escaped_from_error = None;
        let error = borrow(&owned, |borrowed| {
            escaped_from_error = Some(borrowed);
            Err::<(), _>(FfiError::new(FfiErrorKind::CallFailed, "callback failure"))
        });
        assert!(error.is_err());
        assert_eq!(
            escaped_from_error
                .unwrap()
                .get()
                .unwrap_err()
                .diagnostic_code(),
            Some(STALE_HANDLE)
        );

        let escaped_from_panic = std::sync::Mutex::new(None);
        let unwind = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = borrow(&owned, |borrowed| -> Result<(), FfiError> {
                *escaped_from_panic.lock().unwrap() = Some(borrowed);
                panic!("callback panic")
            });
        }));
        assert!(unwind.is_err());
        assert_eq!(
            escaped_from_panic
                .into_inner()
                .unwrap()
                .unwrap()
                .get()
                .unwrap_err()
                .diagnostic_code(),
            Some(STALE_HANDLE)
        );
    }

    #[test]
    fn reentrant_read_only_borrows_remain_valid_until_each_scope_ends() {
        let owned = OwnedHandle::new(13_u64);
        borrow(&owned, |outer| {
            borrow(&owned, |inner| {
                assert_eq!(*outer.get()?, 13);
                assert_eq!(*inner.get()?, 13);
                Ok(())
            })?;
            assert_eq!(*outer.get()?, 13);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn resource_limit_rejects_zero_and_caps_reentrant_borrows() {
        let denied = limit(
            OwnedHandle::new(20_u64),
            ResourceLimit {
                max_active_borrows: 0,
                allow_transfer: true,
            },
        );
        assert_eq!(
            borrow(&denied, |_| Ok::<_, FfiError>(()))
                .unwrap_err()
                .diagnostic_code(),
            Some(RESOURCE_BORROW_LIMIT)
        );

        let single = limit(
            OwnedHandle::new(21_u64),
            ResourceLimit {
                max_active_borrows: 1,
                allow_transfer: true,
            },
        );
        borrow(&single, |_| {
            assert_eq!(
                borrow(&single, |_| Ok::<_, FfiError>(()))
                    .unwrap_err()
                    .diagnostic_code(),
                Some(RESOURCE_BORROW_LIMIT)
            );
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn close_is_deferred_and_release_callback_runs_exactly_once() {
        let releases = Arc::new(AtomicUsize::new(0));
        let observed = releases.clone();
        let handle = OwnedHandle::with_release(30_u64, move |_| {
            observed.fetch_add(1, Ordering::AcqRel);
        });
        let state = handle.0.clone();
        state.active_borrows.store(1, Ordering::Release);

        close_resource(handle).unwrap();
        assert_eq!(state.state.load(Ordering::Acquire), RESOURCE_CLOSING);
        assert_eq!(releases.load(Ordering::Acquire), 0);
        state.active_borrows.store(0, Ordering::Release);
        state.finish_deferred_close();
        state.finish_deferred_close();
        assert_eq!(state.state.load(Ordering::Acquire), RESOURCE_CLOSED_STATE);
        assert_eq!(releases.load(Ordering::Acquire), 1);
    }

    #[test]
    fn transfer_failure_returns_owner_and_success_moves_release_responsibility() {
        let releases = Arc::new(AtomicUsize::new(0));
        let observed = releases.clone();
        let denied = limit(
            OwnedHandle::with_release(40_u64, move |_| {
                observed.fetch_add(1, Ordering::AcqRel);
            }),
            ResourceLimit {
                max_active_borrows: 1,
                allow_transfer: false,
            },
        );
        let (recovered, error) = transfer(denied, OwnershipTarget::NativeHost).unwrap_err();
        assert_eq!(error.diagnostic_code(), Some(RESOURCE_TRANSFER_DENIED));
        assert!(!is_closed(&recovered));

        let recovered = limit(
            recovered,
            ResourceLimit {
                max_active_borrows: 1,
                allow_transfer: true,
            },
        );
        recovered.0.active_borrows.store(1, Ordering::Release);
        let (recovered, error) = transfer(recovered, OwnershipTarget::NativeHost).unwrap_err();
        assert_eq!(error.diagnostic_code(), Some(RESOURCE_TRANSFER_BUSY));
        recovered.0.active_borrows.store(0, Ordering::Release);

        let transferred = transfer(recovered, OwnershipTarget::NativeHost).unwrap();
        assert_eq!(*transferred.get().unwrap(), 40);
        assert_eq!(releases.load(Ordering::Acquire), 0);
        drop(transferred);
        assert_eq!(releases.load(Ordering::Acquire), 1);
    }
}
