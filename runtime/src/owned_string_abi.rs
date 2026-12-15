//! Converts native string allocations and registrations into the shared ABI's owner representation.
use super::{runtime_string_to_abi, RuntimeAbiString};
pub(super) fn portable_net_owned_string(value: &str) -> RuntimeAbiString {
    let value = unsafe { runtime_string_to_abi(value) };
    RuntimeAbiString {
        data: value.data.cast(),
        length: value.length,
    }
}
