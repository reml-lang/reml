//! Portable `std.crypto.digest` / `std.identity.uuid` / `std.random` provider.

use crate::native_value_codec::BorrowedIntSlice;
use reml_runtime_core::random::{IntRange, StableRng, WeightError};
use sha2::{Digest as ShaDigest, Sha256, Sha512};
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};

const MAX_DIGEST_INPUT_BYTES: usize = 64 * 1024 * 1024;
const MAX_SECURE_OUTPUT_BYTES: usize = 1024 * 1024;
const HASHER_TOKEN_BASE: usize = 0x4352_5950_0000; // "CRYP"
static NEXT_HASHER_TOKEN: AtomicUsize = AtomicUsize::new(HASHER_TOKEN_BASE);
static HASHERS: LazyLock<Mutex<HashMap<usize, HasherState>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static HASHER_OWNERS: LazyLock<Mutex<HashMap<usize, usize>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
const RNG_TOKEN_BASE: usize = 0x524E_4700_0000; // "RNG"
static NEXT_RNG_TOKEN: AtomicUsize = AtomicUsize::new(RNG_TOKEN_BASE);
static RNGS: LazyLock<Mutex<HashMap<usize, StableRng>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static RNG_OWNERS: LazyLock<Mutex<HashMap<usize, usize>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

struct HasherOwner {
    token: usize,
    owner: usize,
}

struct RngOwner {
    token: usize,
    owner: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Algorithm {
    Sha256,
    Sha512,
}

enum HasherState {
    Sha256 { state: Sha256, input_len: usize },
    Sha512 { state: Sha512, input_len: usize },
}

impl Algorithm {
    unsafe fn from_value(value: *mut c_void) -> Result<Self, CryptoFailure> {
        if unsafe { crate::reml_is_ctor_tag(value, 0) } {
            Ok(Self::Sha256)
        } else if unsafe { crate::reml_is_ctor_tag(value, 1) } {
            Ok(Self::Sha512)
        } else {
            Err(CryptoFailure::UnsupportedAlgorithm(
                "invalid DigestAlgorithm tag".into(),
            ))
        }
    }

    fn tag(self) -> i32 {
        match self {
            Self::Sha256 => 0,
            Self::Sha512 => 1,
        }
    }

    fn digest_len(self) -> usize {
        match self {
            Self::Sha256 => 32,
            Self::Sha512 => 64,
        }
    }
}

enum CryptoFailure {
    UnsupportedAlgorithm(String),
    InvalidLength(usize, usize),
    InvalidEncoding(String),
    InputTooLarge(usize),
    Finalized,
    Internal(String),
}

fn digest_bytes(algorithm: Algorithm, bytes: &[u8]) -> Vec<u8> {
    match algorithm {
        Algorithm::Sha256 => Sha256::digest(bytes).to_vec(),
        Algorithm::Sha512 => Sha512::digest(bytes).to_vec(),
    }
}

unsafe fn boxed_error(error: CryptoFailure) -> *mut c_void {
    let (tag, payload) = match error {
        CryptoFailure::UnsupportedAlgorithm(value) => {
            (0, unsafe { crate::runtime_box_string(&value) })
        }
        CryptoFailure::InvalidLength(actual, expected) => {
            let actual = unsafe { crate::reml_box_i64(actual.min(i64::MAX as usize) as i64) };
            let expected = unsafe { crate::reml_box_i64(expected.min(i64::MAX as usize) as i64) };
            let mut fields = [actual, expected];
            let payload = unsafe { crate::reml_record_from(2, fields.as_mut_ptr()) };
            unsafe {
                crate::dec_ref(actual);
                crate::dec_ref(expected);
            }
            (1, payload)
        }
        CryptoFailure::InvalidEncoding(value) => (2, unsafe { crate::runtime_box_string(&value) }),
        CryptoFailure::InputTooLarge(value) => (3, unsafe {
            crate::reml_box_i64(value.min(i64::MAX as usize) as i64)
        }),
        CryptoFailure::Finalized => (4, std::ptr::null_mut()),
        CryptoFailure::Internal(value) => (5, unsafe { crate::runtime_box_string(&value) }),
    };
    let result = unsafe { crate::reml_adt_new(tag, payload) };
    if !payload.is_null() {
        unsafe { crate::dec_ref(payload) };
    }
    result
}

unsafe fn error_result(error: CryptoFailure) -> *mut c_void {
    unsafe { crate::reml_result_err_payload(boxed_error(error)) }
}

unsafe fn digest_record(algorithm: Algorithm, bytes: &[u8]) -> *mut c_void {
    let algorithm = unsafe { crate::reml_adt_new(algorithm.tag(), std::ptr::null_mut()) };
    let bytes = unsafe { crate::net_box_bytes(bytes) };
    let mut fields = [algorithm, bytes];
    let record = unsafe { crate::reml_record_from(2, fields.as_mut_ptr()) };
    unsafe {
        crate::dec_ref(algorithm);
        crate::dec_ref(bytes);
    }
    record
}

unsafe fn decode_digest(value: *mut c_void) -> Result<(Algorithm, Vec<u8>), CryptoFailure> {
    if value.is_null() {
        return Err(CryptoFailure::Internal("Digest is null".into()));
    }
    let algorithm_value = crate::net_field_ptr(value, 0);
    let algorithm = if unsafe { crate::reml_is_ctor_tag(algorithm_value, 0) } {
        Algorithm::Sha256
    } else if unsafe { crate::reml_is_ctor_tag(algorithm_value, 1) } {
        Algorithm::Sha512
    } else {
        return Err(CryptoFailure::UnsupportedAlgorithm(
            "invalid Digest.algorithm tag".into(),
        ));
    };
    let bytes = unsafe { crate::net_bytes_from_value(crate::net_field_ptr(value, 1)) }
        .map_err(CryptoFailure::Internal)?;
    if bytes.len() != algorithm.digest_len() {
        return Err(CryptoFailure::InvalidLength(
            bytes.len(),
            algorithm.digest_len(),
        ));
    }
    Ok((algorithm, bytes))
}

fn next_token() -> Option<usize> {
    let token = NEXT_HASHER_TOKEN.fetch_add(1, Ordering::Relaxed);
    (token >= HASHER_TOKEN_BASE && token != usize::MAX).then_some(token)
}

extern "C" fn release_hasher_owner(payload: *mut c_void) {
    if payload.is_null() {
        return;
    }
    let payload = unsafe { Box::from_raw(payload.cast::<HasherOwner>()) };
    HASHER_OWNERS
        .lock()
        .expect("crypto hasher owner registry")
        .remove(&payload.owner);
    HASHERS
        .lock()
        .expect("crypto hasher registry")
        .remove(&payload.token);
}

fn hasher_owner(token: usize) -> Option<*mut c_void> {
    let payload = Box::into_raw(Box::new(HasherOwner { token, owner: 0 }));
    let owner = unsafe {
        crate::reml_foreign_owner_new(payload.cast(), release_hasher_owner as *mut c_void)
    };
    if owner.is_null() {
        release_hasher_owner(payload.cast());
        return None;
    }
    unsafe { (*payload).owner = owner as usize };
    HASHER_OWNERS
        .lock()
        .expect("crypto hasher owner registry")
        .insert(owner as usize, token);
    Some(owner)
}

fn hasher_token(hasher: *mut c_void) -> Option<usize> {
    HASHER_OWNERS
        .lock()
        .expect("crypto hasher owner registry")
        .get(&(hasher as usize))
        .copied()
}

#[export_name = "reml_std_crypto_digest_digest_v1"]
pub extern "C" fn digest_v1(algorithm: *mut c_void, bytes: *mut c_void) -> *mut c_void {
    let algorithm = match unsafe { Algorithm::from_value(algorithm) } {
        Ok(value) => value,
        Err(error) => return unsafe { error_result(error) },
    };
    let bytes = match unsafe { crate::net_bytes_from_value(bytes) } {
        Ok(value) => value,
        Err(error) => return unsafe { error_result(CryptoFailure::Internal(error)) },
    };
    if bytes.len() > MAX_DIGEST_INPUT_BYTES {
        return unsafe { error_result(CryptoFailure::InputTooLarge(bytes.len())) };
    }
    let digest = digest_bytes(algorithm, &bytes);
    unsafe { crate::reml_result_ok_payload(digest_record(algorithm, &digest)) }
}

#[export_name = "reml_std_crypto_digest_hasher_v1"]
pub extern "C" fn hasher_v1(algorithm: *mut c_void) -> *mut c_void {
    let algorithm = match unsafe { Algorithm::from_value(algorithm) } {
        Ok(value) => value,
        Err(error) => return unsafe { error_result(error) },
    };
    let Some(token) = next_token() else {
        return unsafe {
            error_result(CryptoFailure::Internal(
                "Hasher token space exhausted".into(),
            ))
        };
    };
    let state = match algorithm {
        Algorithm::Sha256 => HasherState::Sha256 {
            state: Sha256::new(),
            input_len: 0,
        },
        Algorithm::Sha512 => HasherState::Sha512 {
            state: Sha512::new(),
            input_len: 0,
        },
    };
    HASHERS
        .lock()
        .expect("crypto hasher registry")
        .insert(token, state);
    let Some(owner) = hasher_owner(token) else {
        return unsafe {
            error_result(CryptoFailure::Internal(
                "Hasher owner allocation failed".into(),
            ))
        };
    };
    unsafe { crate::reml_result_ok_payload(owner) }
}

#[export_name = "reml_std_crypto_digest_update_v1"]
pub extern "C" fn update_v1(hasher: *mut c_void, bytes: *mut c_void) -> *mut c_void {
    let bytes = match unsafe { crate::net_bytes_from_value(bytes) } {
        Ok(value) => value,
        Err(error) => return unsafe { error_result(CryptoFailure::Internal(error)) },
    };
    let Some(token) = hasher_token(hasher) else {
        return unsafe { error_result(CryptoFailure::Finalized) };
    };
    let mut hashers = HASHERS.lock().expect("crypto hasher registry");
    let Some(state) = hashers.get_mut(&token) else {
        return unsafe { error_result(CryptoFailure::Finalized) };
    };
    let input_len = match state {
        HasherState::Sha256 { input_len, .. } | HasherState::Sha512 { input_len, .. } => input_len,
    };
    let Some(next_len) = input_len.checked_add(bytes.len()) else {
        return unsafe { error_result(CryptoFailure::InputTooLarge(usize::MAX)) };
    };
    if next_len > MAX_DIGEST_INPUT_BYTES {
        return unsafe { error_result(CryptoFailure::InputTooLarge(next_len)) };
    }
    match state {
        HasherState::Sha256 { state, input_len } => {
            state.update(&bytes);
            *input_len = next_len;
        }
        HasherState::Sha512 { state, input_len } => {
            state.update(&bytes);
            *input_len = next_len;
        }
    }
    unsafe { crate::reml_result_ok_payload(std::ptr::null_mut()) }
}

/// Consumes the hasher owner and returns the digest.
#[export_name = "reml_std_crypto_digest_finish_v1"]
pub extern "C" fn finish_v1(hasher: *mut c_void) -> *mut c_void {
    let Some(token) = hasher_token(hasher) else {
        return unsafe { error_result(CryptoFailure::Finalized) };
    };
    let state = HASHERS
        .lock()
        .expect("crypto hasher registry")
        .remove(&token);
    // The destructor locks the registry, so drop the owner after the guard.
    unsafe { crate::dec_ref(hasher) };
    let Some(state) = state else {
        return unsafe { error_result(CryptoFailure::Finalized) };
    };
    let (algorithm, digest) = match state {
        HasherState::Sha256 { state, .. } => (Algorithm::Sha256, state.finalize().to_vec()),
        HasherState::Sha512 { state, .. } => (Algorithm::Sha512, state.finalize().to_vec()),
    };
    unsafe { crate::reml_result_ok_payload(digest_record(algorithm, &digest)) }
}

#[export_name = "reml_std_crypto_digest_hasher_release_v1"]
pub extern "C" fn hasher_release_v1(hasher: *mut c_void) -> bool {
    if hasher_token(hasher).is_none() {
        return false;
    }
    // The destructor of the foreign owner removes the state and the owner entry.
    unsafe { crate::dec_ref(hasher) };
    true
}

#[export_name = "reml_std_crypto_digest_format_v1"]
pub extern "C" fn format_v1(digest: *mut c_void, encoding: *mut c_void) -> crate::RuntimeAbiString {
    if !unsafe { crate::reml_is_ctor_tag(encoding, 0) } {
        return crate::owned_string_abi::portable_net_owned_string("");
    }
    let Ok((_, bytes)) = (unsafe { decode_digest(digest) }) else {
        return crate::owned_string_abi::portable_net_owned_string("");
    };
    let mut output = String::with_capacity(bytes.len() * 2);
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for byte in bytes {
        output.push(HEX[(byte >> 4) as usize] as char);
        output.push(HEX[(byte & 0x0f) as usize] as char);
    }
    crate::owned_string_abi::portable_net_owned_string(&output)
}

#[export_name = "reml_std_crypto_digest_parse_v1"]
pub extern "C" fn parse_v1(
    algorithm: *mut c_void,
    text: crate::RuntimeAbiString,
    encoding: *mut c_void,
) -> *mut c_void {
    let algorithm = match unsafe { Algorithm::from_value(algorithm) } {
        Ok(value) => value,
        Err(error) => return unsafe { error_result(error) },
    };
    if !unsafe { crate::reml_is_ctor_tag(encoding, 0) } {
        return unsafe {
            error_result(CryptoFailure::InvalidEncoding(
                "invalid DigestEncoding tag".into(),
            ))
        };
    }
    let Some(text) = crate::runtime_abi_string_from_abi_allow_empty(text) else {
        return unsafe { error_result(CryptoFailure::InvalidEncoding("invalid UTF-8".into())) };
    };
    if text.len() != algorithm.digest_len() * 2 {
        return unsafe {
            error_result(CryptoFailure::InvalidLength(
                text.len(),
                algorithm.digest_len() * 2,
            ))
        };
    }
    let mut bytes = Vec::with_capacity(algorithm.digest_len());
    let raw = text.as_bytes();
    for index in (0..raw.len()).step_by(2) {
        let Some(high) = hex_nibble(raw[index]) else {
            return unsafe { error_result(CryptoFailure::InvalidEncoding("non-hex digit".into())) };
        };
        let Some(low) = hex_nibble(raw[index + 1]) else {
            return unsafe { error_result(CryptoFailure::InvalidEncoding("non-hex digit".into())) };
        };
        bytes.push((high << 4) | low);
    }
    unsafe { crate::reml_result_ok_payload(digest_record(algorithm, &bytes)) }
}

fn hex_nibble(value: u8) -> Option<u8> {
    match value {
        b'0'..=b'9' => Some(value - b'0'),
        b'a'..=b'f' => Some(value - b'a' + 10),
        b'A'..=b'F' => Some(value - b'A' + 10),
        _ => None,
    }
}

#[export_name = "reml_std_crypto_digest_constant_time_equal_v1"]
pub extern "C" fn constant_time_equal_v1(left: *mut c_void, right: *mut c_void) -> bool {
    let Ok(left) = (unsafe { crate::net_bytes_from_value(left) }) else {
        return false;
    };
    let Ok(right) = (unsafe { crate::net_bytes_from_value(right) }) else {
        return false;
    };
    let mut difference = left.len() ^ right.len();
    let max_len = left.len().max(right.len());
    for index in 0..max_len {
        difference |= usize::from(
            left.get(index).copied().unwrap_or(0) ^ right.get(index).copied().unwrap_or(0),
        );
    }
    difference == 0
}

#[export_name = "reml_std_identity_uuid_format_v1"]
pub extern "C" fn uuid_format_v1(
    value: crate::RuntimeAbiString,
    style: *mut c_void,
) -> crate::RuntimeAbiString {
    let Some(value) = crate::runtime_abi_string_from_abi_allow_empty(value) else {
        return crate::owned_string_abi::portable_net_owned_string("");
    };
    let Ok(uuid) = uuid::Uuid::parse_str(&value) else {
        return crate::owned_string_abi::portable_net_owned_string("");
    };
    let output = if unsafe { crate::reml_is_ctor_tag(style, 0) } {
        uuid.hyphenated().to_string()
    } else if unsafe { crate::reml_is_ctor_tag(style, 1) } {
        uuid.simple().to_string()
    } else {
        String::new()
    };
    crate::owned_string_abi::portable_net_owned_string(&output.to_ascii_lowercase())
}

enum UuidFailure {
    Length(usize),
    Encoding(String),
    Variant,
    Version(usize),
}

unsafe fn uuid_error_result(error: UuidFailure) -> *mut c_void {
    let (tag, payload) = match error {
        UuidFailure::Length(value) => (0, unsafe {
            crate::reml_box_i64(value.min(i64::MAX as usize) as i64)
        }),
        UuidFailure::Encoding(value) => (1, unsafe { crate::runtime_box_string(&value) }),
        UuidFailure::Variant => (2, std::ptr::null_mut()),
        UuidFailure::Version(value) => (3, unsafe {
            crate::reml_box_i64(value.min(i64::MAX as usize) as i64)
        }),
    };
    let failure = unsafe { crate::reml_adt_new(tag, payload) };
    if !payload.is_null() {
        unsafe { crate::dec_ref(payload) };
    }
    unsafe { crate::reml_result_err_payload(failure) }
}

fn validate_public_uuid(uuid: uuid::Uuid) -> Result<uuid::Uuid, UuidFailure> {
    if uuid.get_variant() != uuid::Variant::RFC4122 {
        return Err(UuidFailure::Variant);
    }
    let version = uuid.get_version_num();
    if !matches!(version, 4 | 7) {
        return Err(UuidFailure::Version(version));
    }
    Ok(uuid)
}

unsafe fn uuid_ok_result(uuid: uuid::Uuid) -> *mut c_void {
    let text = uuid.hyphenated().to_string().to_ascii_lowercase();
    unsafe { crate::reml_result_ok_payload(crate::runtime_box_string(&text)) }
}

#[export_name = "reml_std_identity_uuid_from_bytes_v1"]
pub extern "C" fn uuid_from_bytes_v1(bytes: *mut c_void) -> *mut c_void {
    let bytes = match unsafe { crate::net_bytes_from_value(bytes) } {
        Ok(value) => value,
        Err(error) => return unsafe { uuid_error_result(UuidFailure::Encoding(error)) },
    };
    if bytes.len() != 16 {
        return unsafe { uuid_error_result(UuidFailure::Length(bytes.len())) };
    }
    let mut raw = [0_u8; 16];
    raw.copy_from_slice(&bytes);
    match validate_public_uuid(uuid::Uuid::from_bytes(raw)) {
        Ok(value) => unsafe { uuid_ok_result(value) },
        Err(error) => unsafe { uuid_error_result(error) },
    }
}

#[export_name = "reml_std_identity_uuid_parse_v1"]
pub extern "C" fn uuid_parse_v1(text: crate::RuntimeAbiString) -> *mut c_void {
    let Some(text) = crate::runtime_abi_string_from_abi_allow_empty(text) else {
        return unsafe { uuid_error_result(UuidFailure::Encoding("invalid UTF-8".into())) };
    };
    let parsed = match uuid::Uuid::parse_str(&text) {
        Ok(value) => value,
        Err(error) => {
            return unsafe { uuid_error_result(UuidFailure::Encoding(error.to_string())) }
        }
    };
    let canonical = parsed.hyphenated().to_string().to_ascii_lowercase();
    if text != canonical {
        return unsafe {
            uuid_error_result(UuidFailure::Encoding(
                "UUID must use canonical lowercase hyphenated form".into(),
            ))
        };
    }
    match validate_public_uuid(parsed) {
        Ok(value) => unsafe { uuid_ok_result(value) },
        Err(error) => unsafe { uuid_error_result(error) },
    }
}

#[export_name = "reml_std_identity_uuid_to_bytes_v1"]
pub extern "C" fn uuid_to_bytes_v1(value: crate::RuntimeAbiString) -> *mut c_void {
    let Some(value) = crate::runtime_abi_string_from_abi_allow_empty(value) else {
        return unsafe { crate::net_box_bytes(&[]) };
    };
    let Ok(uuid) = uuid::Uuid::parse_str(&value) else {
        return unsafe { crate::net_box_bytes(&[]) };
    };
    if value != uuid.hyphenated().to_string().to_ascii_lowercase() {
        return unsafe { crate::net_box_bytes(&[]) };
    }
    if validate_public_uuid(uuid).is_err() {
        return unsafe { crate::net_box_bytes(&[]) };
    }
    unsafe { crate::net_box_bytes(uuid.as_bytes()) }
}

#[export_name = "reml_std_identity_uuid_v4_v1"]
pub extern "C" fn uuid_v4_v1() -> *mut c_void {
    unsafe { uuid_ok_result(uuid::Uuid::new_v4()) }
}

unsafe fn identity_error_result(tag: i32, message: &str) -> *mut c_void {
    let payload = unsafe { crate::runtime_box_string(message) };
    let failure = unsafe { crate::reml_adt_new(tag, payload) };
    unsafe { crate::dec_ref(payload) };
    unsafe { crate::reml_result_err_payload(failure) }
}

#[export_name = "reml_std_identity_uuid_v7_v1"]
pub extern "C" fn uuid_v7_v1() -> *mut c_void {
    uuid_v7_result(system_unix_millis, |bytes| {
        fill_secure(bytes).map_err(|error| error.to_string())
    })
}

fn uuid_v7_result(
    clock: impl FnOnce() -> Result<i128, String>,
    entropy: impl FnOnce(&mut [u8; 16]) -> Result<(), String>,
) -> *mut c_void {
    let millis = match clock() {
        Ok(value) => value,
        Err(error) => return unsafe { identity_error_result(1, &error) },
    };
    if !(0..=0x0000_ffff_ffff_ffff).contains(&millis) {
        return unsafe {
            let value = millis.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64;
            let payload = crate::reml_box_i64(value);
            let failure = crate::reml_adt_new(2, payload);
            crate::dec_ref(payload);
            crate::reml_result_err_payload(failure)
        };
    }
    let mut bytes = [0; 16];
    if let Err(error) = entropy(&mut bytes) {
        return unsafe { identity_error_result(0, &error) };
    }
    unsafe { uuid_ok_result(uuid_v7_at(millis as u64, bytes)) }
}

fn system_unix_millis() -> Result<i128, String> {
    let mut millis: i64 = 0;
    let code = unsafe { reml_os_unix_millis(&mut millis) };
    if code != 0 {
        return Err(std::io::Error::from_raw_os_error(code).to_string());
    }
    Ok(i128::from(millis))
}

fn uuid_v7_at(millis: u64, mut raw: [u8; 16]) -> uuid::Uuid {
    let timestamp = millis.to_be_bytes();
    raw[..6].copy_from_slice(&timestamp[2..]);
    raw[6] = (raw[6] & 0x0f) | 0x70;
    raw[8] = (raw[8] & 0x3f) | 0x80;
    uuid::Uuid::from_bytes(raw)
}

fn next_rng_token() -> Option<usize> {
    let token = NEXT_RNG_TOKEN.fetch_add(1, Ordering::Relaxed);
    (token >= RNG_TOKEN_BASE && token != usize::MAX).then_some(token)
}

extern "C" fn release_rng_owner(payload: *mut c_void) {
    if payload.is_null() {
        return;
    }
    let payload = unsafe { Box::from_raw(payload.cast::<RngOwner>()) };
    RNG_OWNERS
        .lock()
        .expect("rng owner registry")
        .remove(&payload.owner);
    RNGS.lock().expect("rng registry").remove(&payload.token);
}

fn rng_owner(seed: u64) -> Option<*mut c_void> {
    let token = next_rng_token()?;
    RNGS.lock()
        .expect("rng registry")
        .insert(token, StableRng::new(seed));
    let payload = Box::into_raw(Box::new(RngOwner { token, owner: 0 }));
    let owner =
        unsafe { crate::reml_foreign_owner_new(payload.cast(), release_rng_owner as *mut c_void) };
    if owner.is_null() {
        release_rng_owner(payload.cast());
        return None;
    }
    unsafe { (*payload).owner = owner as usize };
    RNG_OWNERS
        .lock()
        .expect("rng owner registry")
        .insert(owner as usize, token);
    Some(owner)
}

pub(super) fn with_rng<T>(
    rng: *mut c_void,
    operation: impl FnOnce(&mut StableRng) -> T,
) -> Option<T> {
    let token = RNG_OWNERS
        .lock()
        .expect("rng owner registry")
        .get(&(rng as usize))
        .copied()?;
    let mut states = RNGS.lock().expect("rng registry");
    states.get_mut(&token).map(operation)
}

#[export_name = "reml_std_random_seeded_v1"]
pub extern "C" fn random_seeded_v1(seed: u64, algorithm: *mut c_void) -> *mut c_void {
    if !unsafe { crate::reml_is_ctor_tag(algorithm, 0) } {
        return std::ptr::null_mut();
    }
    rng_owner(seed).unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_std_random_split_v1"]
pub extern "C" fn random_split_v1(rng: *mut c_void) -> *mut c_void {
    let Some(seed) = with_rng(rng, StableRng::next_u64) else {
        return std::ptr::null_mut();
    };
    rng_owner(seed).unwrap_or(std::ptr::null_mut())
}

unsafe fn sample_error_result(tag: i32, payload: *mut c_void) -> *mut c_void {
    let failure = unsafe { crate::reml_adt_new(tag, payload) };
    if !payload.is_null() {
        unsafe { crate::dec_ref(payload) };
    }
    unsafe { crate::reml_result_err_payload(failure) }
}

unsafe fn sample_count_error(requested: usize, available: usize) -> *mut c_void {
    let requested = unsafe { crate::reml_box_i64(requested.min(i64::MAX as usize) as i64) };
    let available = unsafe { crate::reml_box_i64(available.min(i64::MAX as usize) as i64) };
    let mut fields = [requested, available];
    let payload = unsafe { crate::reml_tuple_from(2, fields.as_mut_ptr()) };
    unsafe {
        crate::dec_ref(requested);
        crate::dec_ref(available);
        sample_error_result(0, payload)
    }
}

#[export_name = "reml_std_random_sample_v1"]
pub extern "C" fn random_sample_v1(
    rng: *mut c_void,
    values: *mut c_void,
    count: usize,
) -> *mut c_void {
    random_sample_with(rng, values, count, |indices| unsafe {
        crate::runtime_random_build_sample(values, indices)
    })
}

fn random_sample_with(
    rng: *mut c_void,
    values: *mut c_void,
    count: usize,
    build: impl FnOnce(&[usize]) -> Option<*mut c_void>,
) -> *mut c_void {
    let len = unsafe { crate::runtime_random_list_len(values) };
    if count > len {
        return unsafe { sample_count_error(count, len) };
    }
    let mut indices = Vec::new();
    if indices.try_reserve_exact(len).is_err() {
        let message = unsafe { crate::runtime_box_string("sample index allocation failed") };
        return unsafe { sample_error_result(2, message) };
    }
    indices.extend(0..len);
    let result = with_rng(rng, |state| {
        let mut candidate = *state;
        for index in 0..count {
            let chosen = index + candidate.index_below(len - index);
            indices.swap(index, chosen);
        }
        indices.truncate(count);
        let sample = build(&indices)?;
        let result = unsafe { crate::reml_result_ok_payload(sample) };
        *state = candidate;
        Some(result)
    });
    match result {
        Some(Some(result)) => result,
        Some(None) => {
            let message = unsafe { crate::runtime_box_string("sample list construction failed") };
            unsafe { sample_error_result(2, message) }
        }
        None => unsafe { sample_error_result(1, std::ptr::null_mut()) },
    }
}

#[export_name = "reml_std_random_shuffle_buffer_v2"]
pub extern "C" fn random_shuffle_buffer_v2(rng: *mut c_void, values: *mut c_void) {
    unsafe { crate::buffer_abi::shuffle(values, rng) };
}

unsafe fn entropy_error_result(tag: i32, message: &str) -> *mut c_void {
    let payload = unsafe { crate::runtime_box_string(message) };
    let failure = unsafe { crate::reml_adt_new(tag, payload) };
    unsafe { crate::dec_ref(payload) };
    unsafe { crate::reml_result_err_payload(failure) }
}

unsafe extern "C" {
    fn reml_os_random_bytes(buffer: *mut u8, len: usize) -> i32;
    fn reml_os_unix_millis(out_millis: *mut i64) -> i32;
}

fn fill_secure(buffer: &mut [u8]) -> Result<(), std::io::Error> {
    let code = unsafe { reml_os_random_bytes(buffer.as_mut_ptr(), buffer.len()) };
    if code == 0 {
        Ok(())
    } else {
        Err(std::io::Error::from_raw_os_error(code))
    }
}

#[export_name = "reml_std_random_secure_bytes_v1"]
pub extern "C" fn random_secure_bytes_v1(length: usize) -> *mut c_void {
    if length > MAX_SECURE_OUTPUT_BYTES {
        return unsafe { entropy_error_result(1, "secure byte length exceeds 1 MiB") };
    }
    let mut bytes = Vec::new();
    if bytes.try_reserve_exact(length).is_err() {
        return unsafe { entropy_error_result(1, "secure byte allocation failed") };
    }
    bytes.resize(length, 0);
    if let Err(error) = fill_secure(&mut bytes) {
        bytes.fill(0);
        return unsafe { entropy_error_result(0, &error.to_string()) };
    }
    let payload = unsafe { crate::net_box_bytes(&bytes) };
    bytes.fill(0);
    unsafe { crate::reml_result_ok_payload(payload) }
}

fn token_alphabet(value: *mut c_void) -> Option<&'static [u8]> {
    if unsafe { crate::reml_is_ctor_tag(value, 0) } {
        Some(b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_")
    } else if unsafe { crate::reml_is_ctor_tag(value, 1) } {
        Some(b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789")
    } else if unsafe { crate::reml_is_ctor_tag(value, 2) } {
        Some(b"0123456789abcdef")
    } else {
        None
    }
}

#[export_name = "reml_std_random_secure_token_v1"]
pub extern "C" fn random_secure_token_v1(length: usize, alphabet: *mut c_void) -> *mut c_void {
    if length > MAX_SECURE_OUTPUT_BYTES {
        return unsafe { entropy_error_result(1, "secure token length exceeds 1 MiB") };
    }
    let Some(alphabet) = token_alphabet(alphabet) else {
        return unsafe { entropy_error_result(1, "invalid TokenAlphabet tag") };
    };
    let mut output = Vec::new();
    if output.try_reserve_exact(length).is_err() {
        return unsafe { entropy_error_result(1, "secure token allocation failed") };
    }
    let accept_below = (256 / alphabet.len()) * alphabet.len();
    let mut entropy = [0_u8; 256];
    while output.len() < length {
        if let Err(error) = fill_secure(&mut entropy) {
            entropy.fill(0);
            output.fill(0);
            return unsafe { entropy_error_result(0, &error.to_string()) };
        }
        for byte in entropy {
            if usize::from(byte) < accept_below {
                output.push(alphabet[usize::from(byte) % alphabet.len()]);
                if output.len() == length {
                    break;
                }
            }
        }
    }
    entropy.fill(0);
    let text = unsafe { String::from_utf8_unchecked(output) };
    let payload = unsafe { crate::runtime_box_string(&text) };
    unsafe { crate::reml_result_ok_payload(payload) }
}

#[export_name = "reml_std_random_next_u64_v1"]
pub extern "C" fn random_next_u64_v1(rng: *mut c_void) -> u64 {
    with_rng(rng, StableRng::next_u64).unwrap_or(0)
}

#[export_name = "reml_std_random_float_v1"]
pub extern "C" fn random_float_v1(rng: *mut c_void) -> f64 {
    with_rng(rng, StableRng::next_float).unwrap_or(0.0)
}

unsafe fn range_error_result(tag: i32) -> *mut c_void {
    let failure = unsafe { crate::reml_adt_new(tag, std::ptr::null_mut()) };
    unsafe { crate::reml_result_err_payload(failure) }
}

#[export_name = "reml_std_random_int_v1"]
pub extern "C" fn random_int_v1(rng: *mut c_void, range: *mut c_void) -> *mut c_void {
    if range.is_null() || unsafe { crate::reml_get_type_tag(range) } != crate::REML_TAG_TUPLE {
        return unsafe { range_error_result(2) };
    }
    let endpoints = unsafe { &*range.cast::<crate::native_value_codec::RemlArray>() };
    if endpoints.len != 2 || endpoints.items.is_null() {
        return unsafe { range_error_result(2) };
    }
    let start = unsafe { *endpoints.items };
    let end = unsafe { *endpoints.items.add(1) };
    if [start, end].into_iter().any(|value| {
        value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_INT
    }) {
        return unsafe { range_error_result(2) };
    }
    let start = unsafe { crate::reml_unbox_i64(start) };
    let end = unsafe { crate::reml_unbox_i64(end) };
    let range = match IntRange::new(start, end) {
        Ok(range) => range,
        Err(error) => return unsafe { range_error_result(error as i32) },
    };
    let Some(value) = with_rng(rng, |state| state.int_in(range)) else {
        return unsafe { range_error_result(2) };
    };
    unsafe { crate::reml_result_ok_payload(crate::reml_box_i64(value)) }
}

#[no_mangle]
pub unsafe extern "C" fn reml_std_random_weighted_index_v1(
    rng: *mut c_void,
    weights: *const c_void,
) -> *mut c_void {
    let selected = unsafe { BorrowedIntSlice::read(weights) }
        .ok_or(WeightError::Overflow)
        .and_then(|weights| {
            with_rng(rng, |state| state.weighted_index(weights.iter().copied().map(Some)))
                .unwrap_or(Err(WeightError::RngUnavailable))
        });
    match selected {
        Ok(index) => unsafe { crate::reml_result_ok_payload(crate::reml_box_i64(index as i64)) },
        Err(error) => unsafe { range_error_result(error as i32) },
    }
}

#[export_name = "reml_std_random_rng_release_v1"]
pub extern "C" fn random_rng_release_v1(rng: *mut c_void) -> bool {
    if RNG_OWNERS
        .lock()
        .expect("rng owner registry")
        .get(&(rng as usize))
        .is_none()
    {
        return false;
    }
    // Lifecycle release drops the foreign-owner ARC itself. Its registered destructor
    // cleans up both the owner map and the state map exactly once.
    unsafe { crate::dec_ref(rng) };
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(value: &[u8]) -> *mut c_void {
        unsafe { crate::net_box_bytes(value) }
    }

    fn constructor(tag: i32) -> *mut c_void {
        unsafe { crate::reml_adt_new(tag, std::ptr::null_mut()) }
    }

    fn text(value: &'static str) -> crate::RuntimeAbiString {
        crate::RuntimeAbiString {
            data: value.as_ptr().cast(),
            length: value.len() as i64,
        }
    }

    unsafe fn result_error(value: *mut c_void) -> *mut c_void {
        assert!(unsafe { crate::reml_is_ctor_tag(value, 1) });
        unsafe { crate::reml_adt_payload(value) }
    }

    #[test]
    fn sha_vectors_and_streaming_match() {
        let input = bytes(b"abc");
        let one_shot = digest_v1(constructor(0), input);
        let one_payload = unsafe { crate::reml_adt_payload(one_shot) };
        let formatted = format_v1(one_payload, constructor(0));
        assert_eq!(
            crate::runtime_abi_string_from_abi_allow_empty(formatted).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );

        let hasher = hasher_v1(constructor(0));
        let token = unsafe { crate::reml_adt_payload(hasher) };
        assert!(!update_v1(token, bytes(b"a")).is_null());
        assert!(!update_v1(token, bytes(b"bc")).is_null());
        let streamed = finish_v1(token);
        let streamed_payload = unsafe { crate::reml_adt_payload(streamed) };
        let formatted = format_v1(streamed_payload, constructor(0));
        assert_eq!(
            crate::runtime_abi_string_from_abi_allow_empty(formatted).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(unsafe { crate::reml_is_ctor_tag(finish_v1(token), 1) });
    }

    #[test]
    fn overflowing_update_leaves_digest_ready_for_the_next_input() {
        let algorithm = constructor(0);
        let owner = hasher_v1(algorithm);
        let hasher = unsafe { crate::reml_adt_payload(owner) };
        let a = bytes(b"A");
        let b = bytes(&vec![b'B'; MAX_DIGEST_INPUT_BYTES]);
        let c = bytes(b"C");
        let first = update_v1(hasher, a);
        let rejected = update_v1(hasher, b);
        let last = update_v1(hasher, c);
        unsafe {
            assert!(crate::reml_is_ctor_tag(first, 0));
            assert!(crate::reml_is_ctor_tag(result_error(rejected), 3));
            assert!(crate::reml_is_ctor_tag(last, 0));
        }
        unsafe { crate::inc_ref(hasher) };
        let result = finish_v1(hasher);
        let expected_input = bytes(b"AC");
        let expected = digest_v1(algorithm, expected_input);
        let output_bytes = |result| unsafe {
            let value = crate::reml_adt_payload(result);
            crate::net_bytes_from_value(crate::p50_errors_record_fields(value, 2).unwrap()[1])
                .unwrap()
        };
        assert_eq!(output_bytes(result), output_bytes(expected));
        unsafe { crate::inc_ref(hasher) };
        let duplicate = finish_v1(hasher);
        assert!(unsafe { crate::reml_is_ctor_tag(result_error(duplicate), 4) });
        for value in [
            algorithm,
            owner,
            a,
            b,
            c,
            first,
            rejected,
            last,
            result,
            expected_input,
            expected,
            duplicate,
        ] {
            unsafe { crate::dec_ref(value) };
        }
    }

    #[test]
    fn parse_constant_time_and_uuid_format_boundaries() {
        assert!(constant_time_equal_v1(bytes(b"secret"), bytes(b"secret")));
        assert!(!constant_time_equal_v1(bytes(b"secret"), bytes(b"secreu")));
        assert!(!constant_time_equal_v1(
            bytes(b"secret"),
            bytes(b"secret-long")
        ));
        let uuid = text("550e8400-e29b-41d4-a716-446655440000");
        let simple = uuid_format_v1(uuid, constructor(1));
        assert_eq!(
            crate::runtime_abi_string_from_abi_allow_empty(simple).unwrap(),
            "550e8400e29b41d4a716446655440000"
        );
        let hyphenated = uuid_format_v1(text("550E8400E29B41D4A716446655440000"), constructor(0));
        assert_eq!(
            crate::runtime_abi_string_from_abi_allow_empty(hyphenated).unwrap(),
            "550e8400-e29b-41d4-a716-446655440000"
        );
    }

    #[test]
    fn sha512_empty_parse_roundtrip_and_errors_are_stable() {
        let sha512 = digest_v1(constructor(1), bytes(b"abc"));
        let formatted = format_v1(unsafe { crate::reml_adt_payload(sha512) }, constructor(0));
        assert_eq!(
            crate::runtime_abi_string_from_abi_allow_empty(formatted).unwrap(),
            concat!(
                "ddaf35a193617abacc417349ae204131",
                "12e6fa4e89a97ea20a9eeee64b55d39a",
                "2192992a274fc1a836ba3c23a3feebbd",
                "454d4423643ce80e2a9ac94fa54ca49f"
            )
        );

        let empty = digest_v1(constructor(0), bytes(b""));
        let formatted = format_v1(unsafe { crate::reml_adt_payload(empty) }, constructor(0));
        assert_eq!(
            crate::runtime_abi_string_from_abi_allow_empty(formatted).unwrap(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );

        let uppercase = concat!(
            "BA7816BF8F01CFEA414140DE5DAE2223",
            "B00361A396177A9CB410FF61F20015AD"
        );
        let parsed = parse_v1(constructor(0), text(uppercase), constructor(0));
        assert!(unsafe { crate::reml_is_ctor_tag(parsed, 0) });
        let formatted = format_v1(unsafe { crate::reml_adt_payload(parsed) }, constructor(0));
        assert_eq!(
            crate::runtime_abi_string_from_abi_allow_empty(formatted).unwrap(),
            uppercase.to_ascii_lowercase()
        );

        let unsupported = unsafe { result_error(digest_v1(constructor(99), bytes(b"abc"))) };
        assert!(unsafe { crate::reml_is_ctor_tag(unsupported, 0) });
        let invalid_length =
            unsafe { result_error(parse_v1(constructor(0), text("00"), constructor(0))) };
        assert!(unsafe { crate::reml_is_ctor_tag(invalid_length, 1) });
        let invalid_hex = unsafe {
            result_error(parse_v1(
                constructor(0),
                text("gggggggggggggggggggggggggggggggggggggggggggggggggggggggggggggggg"),
                constructor(0),
            ))
        };
        assert!(unsafe { crate::reml_is_ctor_tag(invalid_hex, 2) });
    }

    #[test]
    fn hasher_release_and_terminal_state_fail_closed() {
        let created = hasher_v1(constructor(0));
        let token = unsafe { crate::reml_adt_payload(created) };
        assert!(hasher_release_v1(token));
        assert!(!hasher_release_v1(token));
        let finalized = unsafe { result_error(update_v1(token, bytes(b"late"))) };
        assert!(unsafe { crate::reml_is_ctor_tag(finalized, 4) });
        let finalized = unsafe { result_error(finish_v1(token)) };
        assert!(unsafe { crate::reml_is_ctor_tag(finalized, 4) });
    }

    #[test]
    fn uuid_binary_parse_and_version_boundaries_are_stable() {
        let parsed = uuid_parse_v1(text("550e8400-e29b-41d4-a716-446655440000"));
        assert!(unsafe { crate::reml_is_ctor_tag(parsed, 0) });
        let boxed = unsafe { crate::reml_adt_payload(parsed) };
        let raw_text = unsafe { crate::reml_unbox_string(boxed) };
        let bytes_value = uuid_to_bytes_v1(crate::RuntimeAbiString {
            data: raw_text.data.cast(),
            length: raw_text.length,
        });
        let raw = unsafe { crate::net_bytes_from_value(bytes_value) }.unwrap();
        assert_eq!(raw.len(), 16);
        let rebuilt = uuid_from_bytes_v1(bytes(&raw));
        assert!(unsafe { crate::reml_is_ctor_tag(rebuilt, 0) });

        let uppercase = uuid_parse_v1(text("550E8400-E29B-41D4-A716-446655440000"));
        assert!(unsafe { crate::reml_is_ctor_tag(uppercase, 1) });
        let bad_version = uuid_parse_v1(text("550e8400-e29b-11d4-a716-446655440000"));
        let failure = unsafe { result_error(bad_version) };
        assert!(unsafe { crate::reml_is_ctor_tag(failure, 3) });
        let bad_length = uuid_from_bytes_v1(bytes(&[0; 15]));
        let failure = unsafe { result_error(bad_length) };
        assert!(unsafe { crate::reml_is_ctor_tag(failure, 0) });

        for generated in [uuid_v4_v1(), uuid_v7_v1()] {
            assert!(unsafe { crate::reml_is_ctor_tag(generated, 0) });
            let boxed = unsafe { crate::reml_adt_payload(generated) };
            let raw = unsafe { crate::reml_unbox_string(boxed) };
            let value = unsafe { crate::runtime_string_from_abi(raw) };
            let uuid = uuid::Uuid::parse_str(&value).unwrap();
            assert_eq!(uuid.get_variant(), uuid::Variant::RFC4122);
            assert!(matches!(uuid.get_version_num(), 4 | 7));
        }
        let earlier = uuid_v7_at(1_000, [0; 16]);
        let later = uuid_v7_at(1_001, [0; 16]);
        assert!(earlier.as_bytes() < later.as_bytes());
    }

    #[test]
    fn deterministic_rng_advances_and_range_is_half_open() {
        let first = rng_owner(42).expect("rng owner");
        let second = rng_owner(42).expect("rng owner");
        let first_values = [random_next_u64_v1(first), random_next_u64_v1(first)];
        let second_values = [random_next_u64_v1(second), random_next_u64_v1(second)];
        assert_eq!(first_values, second_values);
        assert_ne!(first_values[0], first_values[1]);
        let value = random_float_v1(first);
        assert!(value.is_finite() && (0.0..1.0).contains(&value));

        let start = unsafe { crate::reml_box_i64(-3) };
        let end = unsafe { crate::reml_box_i64(4) };
        let mut fields = [start, end];
        let range = unsafe { crate::reml_tuple_from(2, fields.as_mut_ptr()) };
        for _ in 0..64 {
            let result = random_int_v1(first, range);
            assert!(unsafe { crate::reml_is_ctor_tag(result, 0) });
            let value = unsafe { crate::reml_unbox_i64(crate::reml_adt_payload(result)) };
            assert!((-3..4).contains(&value));
        }

        let mut empty_fields = [start, start];
        let empty = unsafe { crate::reml_tuple_from(2, empty_fields.as_mut_ptr()) };
        let failure = unsafe { result_error(random_int_v1(first, empty)) };
        assert!(unsafe { crate::reml_is_ctor_tag(failure, 0) });
        assert!(random_rng_release_v1(first));
        assert!(!random_rng_release_v1(first));
    }

    #[test]
    fn uuid_v7_keeps_observed_time_and_propagates_clock_and_entropy_failures() {
        let generate = |millis, seed| {
            let result = uuid_v7_result(
                || Ok(millis),
                |bytes| {
                    *bytes = [seed; 16];
                    Ok(())
                },
            );
            let id = unsafe {
                assert!(crate::reml_is_ctor_tag(result, 0));
                let value = crate::reml_adt_payload(result);
                let text = crate::runtime_string_from_abi(crate::reml_unbox_string(value));
                crate::dec_ref(result);
                uuid::Uuid::parse_str(&text).unwrap()
            };
            *id.as_bytes()
        };
        let later = generate(1001, 0xaa);
        let earlier = generate(1000, 0xaa);
        let same_time = generate(1000, 0xbb);
        assert_eq!(&later[..6], &[0, 0, 0, 0, 3, 233]);
        assert_eq!(&earlier[..6], &[0, 0, 0, 0, 3, 232]);
        assert_eq!(&earlier[..6], &same_time[..6]);
        assert_eq!(earlier[6], 0x7a);
        assert_eq!(earlier[8], 0xaa);
        assert_eq!(same_time[6], 0x7b);
        assert_eq!(same_time[8], 0xbb);
        assert!(earlier < same_time && same_time < later);
        assert_eq!(&earlier[9..], &[0xaa; 7]);

        let clock = uuid_v7_result(|| Err("clock".into()), |_| panic!("clock failed"));
        let entropy = uuid_v7_result(|| Ok(0), |_| Err("entropy".into()));
        let before_epoch = uuid_v7_result(|| Ok(-1), |_| panic!("out of range"));
        let overflow = uuid_v7_result(|| Ok(1 << 48), |_| panic!("out of range"));
        for (tag, result) in [(0, entropy), (1, clock), (2, before_epoch), (2, overflow)] {
            unsafe {
                assert!(crate::reml_is_ctor_tag(result_error(result), tag));
                crate::dec_ref(result);
            }
        }
    }

    #[test]
    fn failed_random_operations_keep_the_next_values_reproducible() {
        let tested = rng_owner(23).unwrap();
        let reference = rng_owner(23).unwrap();
        let value = unsafe { crate::reml_box_i64(12) };
        let list = unsafe { crate::runtime_build_ptr_list_payload(&[value]) };
        let mut endpoints = [value, value];
        let empty = unsafe { crate::reml_tuple_from(2, endpoints.as_mut_ptr()) };
        let range = random_int_v1(tested, empty);
        let invalid_carrier = random_int_v1(tested, value);
        let count = random_sample_v1(tested, list, 2);
        let allocation = random_sample_with(tested, list, 1, |selection| {
            assert_eq!(selection, [0]);
            None
        });
        unsafe {
            for (result, tag) in [
                (range, 0),
                (invalid_carrier, 2),
                (count, 0),
                (allocation, 2),
            ] {
                assert!(crate::reml_is_ctor_tag(result_error(result), tag));
            }
        }
        for _ in 0..4 {
            assert_eq!(random_next_u64_v1(tested), random_next_u64_v1(reference));
        }
        for owner in [
            tested,
            reference,
            value,
            list,
            empty,
            range,
            invalid_carrier,
            count,
            allocation,
        ] {
            unsafe { crate::dec_ref(owner) };
        }
    }

    #[test]
    fn seeded_split_and_sample_are_reproducible_without_replacement() {
        let algorithm = constructor(0);
        let first = random_seeded_v1(7, algorithm);
        let second = random_seeded_v1(7, algorithm);
        assert!(!first.is_null() && !second.is_null());

        let first_child = random_split_v1(first);
        let second_child = random_split_v1(second);
        assert!(!first_child.is_null() && !second_child.is_null());
        assert_eq!(
            random_next_u64_v1(first_child),
            random_next_u64_v1(second_child)
        );

        let elements = (0..8)
            .map(|value| unsafe { crate::reml_box_i64(value) })
            .collect::<Vec<_>>();
        let list = unsafe { crate::runtime_build_ptr_list_payload(&elements) };
        let sampled = random_sample_v1(first, list, 4);
        assert!(unsafe { crate::reml_is_ctor_tag(sampled, 0) });
        let payload = unsafe { crate::reml_adt_payload(sampled) };
        let values = unsafe { crate::runtime_collect_ptr_list(payload) }
            .into_iter()
            .map(|value| unsafe { crate::reml_unbox_i64(value) })
            .collect::<Vec<_>>();
        assert_eq!(values.len(), 4);
        let mut unique = values.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), 4);

        let failure = unsafe { result_error(random_sample_v1(first, list, 9)) };
        assert!(unsafe { crate::reml_is_ctor_tag(failure, 0) });
    }

    #[test]
    fn shuffle_buffer_preserves_the_stable_order_and_next_rng_value() {
        use crate::buffer_abi::{
            reml_buffer_get_checked_v1, reml_buffer_push_checked_v1,
            reml_buffer_with_capacity_checked_v1,
        };

        let algorithm = constructor(0);
        let rng = random_seeded_v1(42, algorithm);
        let result = reml_buffer_with_capacity_checked_v1(6);
        assert!(unsafe { crate::reml_is_ctor_tag(result, 0) });
        unsafe {
            let buffer = crate::reml_adt_payload(result);
            for value in 0..6 {
                reml_buffer_push_checked_v1(buffer, crate::reml_box_i64(value));
            }
            random_shuffle_buffer_v2(rng, buffer);
            for (index, expected) in [4, 3, 0, 2, 5, 1].into_iter().enumerate() {
                let item = reml_buffer_get_checked_v1(buffer, index as i64);
                assert_eq!(crate::reml_unbox_i64(item), expected);
                crate::dec_ref(item);
            }
            assert_eq!(random_next_u64_v1(rng), 16_015_981_125_662_989_062);
            crate::dec_ref(result);
            crate::dec_ref(rng);
            crate::dec_ref(algorithm);
        }
    }

    #[test]
    fn secure_bytes_and_tokens_enforce_bounds_and_alphabets() {
        let bytes = random_secure_bytes_v1(32);
        assert!(unsafe { crate::reml_is_ctor_tag(bytes, 0) });
        let payload = unsafe { crate::reml_adt_payload(bytes) };
        assert_eq!(
            unsafe { crate::net_bytes_from_value(payload) }
                .unwrap()
                .len(),
            32
        );

        let token = random_secure_token_v1(64, constructor(2));
        assert!(unsafe { crate::reml_is_ctor_tag(token, 0) });
        let payload = unsafe { crate::reml_adt_payload(token) };
        let raw = unsafe { crate::reml_unbox_string(payload) };
        let token = unsafe { crate::runtime_string_from_abi(raw) };
        assert_eq!(token.len(), 64);
        assert!(token
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()));

        let failure = unsafe { result_error(random_secure_bytes_v1(MAX_SECURE_OUTPUT_BYTES + 1)) };
        assert!(unsafe { crate::reml_is_ctor_tag(failure, 1) });
    }
}
