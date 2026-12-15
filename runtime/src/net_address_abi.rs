//! Private numeric address owners, portable resolver boundary, and host lookup policy.
use super::{
    dec_ref, net_box_string, net_option_i64, net_string_from_value, ok_result,
    p50_cancellation_from_value, p50_deadline_from_value, p50_foreign_payload, p50_record_field,
    reml_box_i64, reml_foreign_owner_new, reml_foreign_owner_payload_for, reml_get_type_tag,
    reml_record_from, reml_result_err_payload, reml_source_metadata_register_record,
    reml_unbox_bool, runtime_abi_string_from_abi, runtime_list_push_back_owned_local,
    List_u002Eempty, RuntimeAbiString, REML_TAG_BOOL, REML_TAG_INT,
};
use crate::net_resolver::{self, ResolveControl, ResolveFailure, ResolveRequest, ResolveWait};
use crate::owned_string_abi::portable_net_owned_string;
use std::{ffi::c_void, time::Instant};
// Address and naming provider. The loopback harness is a separate internal helper.
const PORTABLE_NET_IP_MAGIC: u64 = 0x5245_4d4c_4950_5631;
const PORTABLE_NET_ERROR_MAGIC: u64 = 0x5245_4d4c_4e45_5431;
pub(super) const PORTABLE_NET_TEXT_LIMIT: usize = 65_536;

struct RuntimePortableIpAddress {
    magic: u64,
    value: std::net::IpAddr,
}

struct RuntimePortableNetError {
    _magic: u64,
    kind: &'static str,
    _message: String,
}

extern "C" fn release_portable_ip_address(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimePortableIpAddress) });
    }
}

extern "C" fn release_portable_net_error(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimePortableNetError) });
    }
}

fn portable_ip_owner(value: std::net::IpAddr) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimePortableIpAddress {
        magic: PORTABLE_NET_IP_MAGIC,
        value,
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_portable_ip_address as *mut c_void) }
}

fn portable_ip_from_value(value: *mut c_void) -> Option<std::net::IpAddr> {
    let payload = p50_foreign_payload(value)? as *const RuntimePortableIpAddress;
    (unsafe { (*payload).magic } == PORTABLE_NET_IP_MAGIC).then(|| unsafe { (*payload).value })
}

fn portable_net_error_result(kind: &'static str, message: impl Into<String>) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimePortableNetError {
        _magic: PORTABLE_NET_ERROR_MAGIC,
        kind,
        _message: message.into(),
    })) as *mut c_void;
    let owner =
        unsafe { reml_foreign_owner_new(payload, release_portable_net_error as *mut c_void) };
    unsafe { reml_result_err_payload(owner) }
}

pub(super) fn portable_socket_address_owner(address: std::net::IpAddr, port: u16) -> *mut c_void {
    const SCHEMA: &[u8] = b"address\x1fport";
    let address = portable_ip_owner(address);
    let port = unsafe { reml_box_i64(i64::from(port)) };
    let mut fields = [address, port];
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        reml_source_metadata_register_record(record, SCHEMA.as_ptr(), SCHEMA.len() as i64);
        dec_ref(address);
        dec_ref(port);
    }
    record
}

pub(super) fn portable_socket_address_from_value(
    value: *mut c_void,
) -> Option<std::net::SocketAddr> {
    let address = portable_ip_from_value(p50_record_field(value, 0, 2)?)?;
    let port_value = p50_record_field(value, 1, 2)?;
    if unsafe { reml_get_type_tag(port_value) } != REML_TAG_INT {
        return None;
    }
    let port = unsafe { net_option_i64(port_value) }?;
    let port = u16::try_from(port).ok()?;
    Some(std::net::SocketAddr::new(address, port))
}

#[export_name = "reml_std_net_addr_format_socket_v1"]
pub extern "C" fn reml_std_net_addr_format_socket_v1(address: *mut c_void) -> RuntimeAbiString {
    portable_socket_address_from_value(address)
        .map(|address| portable_net_owned_string(&address.to_string()))
        .unwrap_or(RuntimeAbiString {
            data: std::ptr::null(),
            length: 0,
        })
}

#[export_name = "reml_std_net_addr_parse_ip_v1"]
pub extern "C" fn reml_std_net_addr_parse_ip_v1(text: RuntimeAbiString) -> *mut c_void {
    let Some(text) = runtime_abi_string_from_abi(text) else {
        return portable_net_error_result("invalid_encoding", "IP address text is missing");
    };
    if text.len() > PORTABLE_NET_TEXT_LIMIT || text.trim() != text || text.contains('%') {
        return portable_net_error_result("invalid_address", "IP address violates portable syntax");
    }
    match text.parse::<std::net::IpAddr>() {
        Ok(address) => ok_result(portable_ip_owner(address)),
        Err(_) => portable_net_error_result("invalid_address", "invalid IPv4 or IPv6 address"),
    }
}

#[export_name = "reml_std_net_addr_parse_socket_v1"]
pub extern "C" fn reml_std_net_addr_parse_socket_v1(text: RuntimeAbiString) -> *mut c_void {
    let Some(text) = runtime_abi_string_from_abi(text) else {
        return portable_net_error_result("invalid_encoding", "socket address text is missing");
    };
    match parse_numeric_socket(&text) {
        Ok(address) => ok_result(portable_socket_address_owner(address.ip(), address.port())),
        Err(message) => portable_net_error_result("invalid_address", message),
    }
}

pub(super) fn parse_numeric_socket(text: &str) -> Result<std::net::SocketAddr, &'static str> {
    if text.len() > PORTABLE_NET_TEXT_LIMIT || text.trim() != text || text.contains('%') {
        return Err("socket address violates portable syntax");
    }
    text.parse().map_err(|_| "invalid numeric socket address")
}

fn portable_resolve_service(value: *mut c_void) -> Option<u16> {
    if value.is_null() {
        return Some(0);
    }
    let service = unsafe { net_string_from_value(value) }?;
    if service.len() > 32 {
        return None;
    }
    match service.as_str() {
        "http" => Some(80),
        "https" => Some(443),
        _ => service.parse().ok(),
    }
}

fn portable_resolver_gate(
    deadline: *mut c_void,
    cancellation: *mut c_void,
) -> Result<(), &'static str> {
    if let Some(cancellation) = p50_cancellation_from_value(cancellation) {
        if cancellation.is_cancelled() {
            return Err("cancelled");
        }
    } else if !cancellation.is_null() {
        return Err("invalid_cancellation");
    }
    if let Some(deadline) = p50_deadline_from_value(deadline) {
        if Instant::now() >= deadline.expires_at() {
            return Err("deadline_expired");
        }
    } else if !deadline.is_null() {
        return Err("invalid_deadline");
    }
    Ok(())
}

#[export_name = "reml_std_net_naming_resolve_v1"]
pub extern "C" fn reml_std_net_naming_resolve_v1(
    host: RuntimeAbiString,
    service: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    resolve_abi(host, service, options, ResolveWait::OsCompletion)
}

#[export_name = "reml_std_net_naming_resolve_async_v1"]
pub extern "C" fn reml_std_net_naming_resolve_async_v1(
    host: RuntimeAbiString,
    service: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    resolve_abi(host, service, options, ResolveWait::Cancellable)
}

#[export_name = "reml_std_net_naming_error_kind_v1"]
pub extern "C" fn reml_std_net_naming_error_kind_v1(error: *mut c_void) -> RuntimeAbiString {
    let payload =
        unsafe { reml_foreign_owner_payload_for(error, release_portable_net_error as *mut c_void) };
    if payload.is_null() {
        return portable_net_owned_string("invalid_error");
    }
    let error = unsafe { &*payload.cast::<RuntimePortableNetError>() };
    portable_net_owned_string(error.kind)
}

fn resolve_abi(
    host: RuntimeAbiString,
    service: *mut c_void,
    options: *mut c_void,
    wait: ResolveWait,
) -> *mut c_void {
    let host = match decode_resolver_host(host) {
        Ok(host) => host,
        Err(error) => return error,
    };
    let options = match decode_resolver_options(options) {
        Ok(options) => options,
        Err(error) => return error,
    };
    let Some(port) = portable_resolve_service(service) else {
        return portable_net_error_result("invalid_service", "resolver service is invalid");
    };
    let Some(cancellation) = p50_cancellation_from_value(options.cancellation) else {
        return portable_net_error_result(
            "invalid_cancellation",
            "resolver cancellation handle is invalid",
        );
    };
    if cancellation.is_cancelled() {
        return resolve_failure(ResolveFailure::Cancelled);
    }
    let deadline =
        if options.deadline.is_null() || unsafe { crate::reml_is_ctor_tag(options.deadline, 0) } {
            None
        } else if let Some(deadline) = p50_deadline_from_value(options.deadline) {
            Some(deadline.expires_at())
        } else {
            return portable_net_error_result(
                "invalid_deadline",
                "resolver deadline handle is invalid",
            );
        };
    let request = ResolveRequest {
        host,
        port,
        ipv4: options.ipv4,
        ipv6: options.ipv6,
        max_results: options.max_results as usize,
    };
    let control = ResolveControl {
        deadline,
        cancellation: cancellation.shared_flag(),
    };
    match net_resolver::resolve(request, control.clone(), wait) {
        Ok(addresses) => {
            let list = build_resolver_address_list(addresses);
            match control.check() {
                Ok(()) => ok_result(list),
                Err(error) => {
                    unsafe { dec_ref(list) };
                    resolve_failure(error)
                }
            }
        }
        Err(error) => resolve_failure(error),
    }
}

fn resolve_failure(error: ResolveFailure) -> *mut c_void {
    let (kind, message) = match error {
        ResolveFailure::Cancelled => ("cancelled", "resolver was cancelled or expired"),
        ResolveFailure::DeadlineExpired => {
            ("deadline_expired", "resolver was cancelled or expired")
        }
        ResolveFailure::QueueFull => ("queue_full", "resolver waiting queue is full"),
        ResolveFailure::Unavailable => ("unavailable", "resolver workers are unavailable"),
        ResolveFailure::LookupFailed(error) => {
            return portable_net_error_result("lookup_failed", error.to_string());
        }
        ResolveFailure::NotFound => ("not_found", "resolver returned no matching address"),
    };
    portable_net_error_result(kind, message)
}

#[export_name = "reml_std_net_naming_reverse_v1"]
pub extern "C" fn reml_std_net_naming_reverse_v1(
    address: *mut c_void,
    deadline: *mut c_void,
) -> *mut c_void {
    let Some(address) = portable_ip_from_value(address) else {
        return portable_net_error_result("invalid_address", "reverse lookup address is invalid");
    };
    if let Err(kind) = portable_resolver_gate(deadline, std::ptr::null_mut()) {
        return portable_net_error_result(kind, "reverse lookup deadline expired");
    }
    if address.is_loopback() {
        ok_result(unsafe { net_box_string("localhost") })
    } else {
        portable_net_error_result(
            "unsupported",
            "portable runtime only guarantees loopback reverse lookup",
        )
    }
}

/// Option inputs are borrowed native values. Adds no extra retain or enclosing context.
#[derive(Clone, Copy)]
struct ResolverOptions {
    ipv4: bool,
    ipv6: bool,
    max_results: i64,
    deadline: *mut c_void,
    cancellation: *mut c_void,
}
fn decode_resolver_host(host: RuntimeAbiString) -> Result<String, *mut c_void> {
    let Some(host) = runtime_abi_string_from_abi(host) else {
        return Err(portable_net_error_result(
            "invalid_host",
            "resolver host is missing",
        ));
    };
    if host.len() > PORTABLE_NET_TEXT_LIMIT || (host.is_ascii() && host.len() > 253) {
        return Err(portable_net_error_result(
            "limit_exceeded",
            "resolver input exceeds limits",
        ));
    }
    if host.parse::<std::net::IpAddr>().is_ok() {
        return Ok(host);
    }
    let Some(host) = reml_text_core::normalize_url_host(&host) else {
        return Err(portable_net_error_result(
            "invalid_host",
            "resolver host is invalid",
        ));
    };
    if host.len() > 253 {
        return Err(portable_net_error_result(
            "limit_exceeded",
            "resolver input exceeds limits",
        ));
    }
    if let Some(address) = host
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
    {
        return Ok(address.to_owned());
    }
    Ok(host)
}
fn decode_resolver_options(options: *mut c_void) -> Result<ResolverOptions, *mut c_void> {
    let ipv4_value = resolver_option_field(options, 0)?;
    let ipv6_value = resolver_option_field(options, 1)?;
    let max_results_value = resolver_option_field(options, 2)?;
    let deadline = resolver_option_field(options, 3)?;
    let cancellation = resolver_option_field(options, 4)?;
    if unsafe { reml_get_type_tag(ipv4_value) } != REML_TAG_BOOL
        || unsafe { reml_get_type_tag(ipv6_value) } != REML_TAG_BOOL
        || unsafe { reml_get_type_tag(max_results_value) } != REML_TAG_INT
    {
        return Err(portable_net_error_result(
            "invalid_options",
            "resolver option types are invalid",
        ));
    }
    let ipv4 = unsafe { reml_unbox_bool(ipv4_value) };
    let ipv6 = unsafe { reml_unbox_bool(ipv6_value) };
    let max_results = unsafe { net_option_i64(max_results_value) }.unwrap_or(0);
    if cancellation.is_null() {
        return Err(portable_net_error_result(
            "invalid_options",
            "resolver cancellation handle is required",
        ));
    }
    if !ipv4 && !ipv6 || !(1..=256).contains(&max_results) {
        return Err(portable_net_error_result(
            "invalid_options",
            "resolver options are out of range",
        ));
    }
    Ok(ResolverOptions {
        ipv4,
        ipv6,
        max_results,
        deadline,
        cancellation,
    })
}
fn build_resolver_address_list(addresses: Vec<std::net::SocketAddr>) -> *mut c_void {
    let mut list = unsafe { List_u002Eempty() };
    for address in addresses {
        let item = portable_socket_address_owner(address.ip(), address.port());
        list = unsafe { runtime_list_push_back_owned_local(list, item) };
    }
    list
}

fn resolver_option_field(options: *mut c_void, index: usize) -> Result<*mut c_void, *mut c_void> {
    p50_record_field(options, index, 5).ok_or_else(|| {
        portable_net_error_result("invalid_options", "resolver options record is invalid")
    })
}
#[cfg(all(test, not(feature = "metrics")))]
mod address_runtime_tests {
    use crate::concurrency_control_abi::{p50_cancellation_owner, p50_deadline_owner};
    use crate::net_url_abi::url_runtime_tests::url_text_from_abi;
    use crate::reml_box_bool;
    use crate::runtime_abi_tests::decode_ok_payload;
    use crate::*;
    use std::{sync::Arc, time::Duration};
    unsafe extern "C" {
        fn reml_is_ctor_Err(value: *mut c_void) -> bool;
    }
    #[test]
    fn portable_address_parsing_and_formatting_round_trip_numeric_ipv4_and_ipv6() {
        for text in ["127.0.0.1:8080", "[::1]:443"] {
            let parsed = super::reml_std_net_addr_parse_socket_v1(RuntimeAbiString {
                data: text.as_ptr().cast(),
                length: text.len() as i64,
            });
            let address = decode_ok_payload(parsed);
            assert_eq!(
                url_text_from_abi(super::reml_std_net_addr_format_socket_v1(address)),
                text
            );
            unsafe { crate::dec_ref(parsed) };
        }

        for text in ["127.0.0.1", "::1"] {
            let parsed = super::reml_std_net_addr_parse_ip_v1(RuntimeAbiString {
                data: text.as_ptr().cast(),
                length: text.len() as i64,
            });
            assert_eq!(
                unsafe { crate::reml_get_type_tag(decode_ok_payload(parsed)) },
                crate::REML_TAG_FOREIGN_OWNER
            );
            unsafe { crate::dec_ref(parsed) };
        }

        for text in ["fe80::1%en0", "example.test:80"] {
            let rejected = super::reml_std_net_addr_parse_socket_v1(RuntimeAbiString {
                data: text.as_ptr().cast(),
                length: text.len() as i64,
            });
            assert!(unsafe { reml_is_ctor_Err(rejected) });
            unsafe { crate::dec_ref(rejected) };
        }
    }
    #[test]
    fn portable_resolver_handles_loopback_and_limits_deterministically() {
        let cancellation =
            p50_cancellation_owner(Arc::new(std::sync::atomic::AtomicBool::new(false)));
        let mut fields = unsafe {
            [
                reml_box_bool(1),
                reml_box_bool(1),
                reml_box_i64(8),
                std::ptr::null_mut(),
                cancellation,
            ]
        };
        let options = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
        for field in fields {
            if !field.is_null() {
                unsafe { crate::dec_ref(field) };
            }
        }
        let host = "localhost";
        let resolved = super::reml_std_net_naming_resolve_v1(
            RuntimeAbiString {
                data: host.as_ptr().cast(),
                length: host.len() as i64,
            },
            std::ptr::null_mut(),
            options,
        );
        let addresses = decode_ok_payload(resolved);
        assert!((1..=8).contains(&crate::reml_runtime_list_length(addresses)));
        unsafe {
            crate::dec_ref(resolved);
            crate::dec_ref(options);
        }
    }
    #[test]
    fn portable_resolver_rejects_cancellation_and_expired_deadlines() {
        let cancelled = p50_cancellation_owner(Arc::new(std::sync::atomic::AtomicBool::new(true)));
        let deadline = p50_deadline_owner(Duration::ZERO);
        for (deadline_field, cancellation_field) in [
            (std::ptr::null_mut(), cancelled),
            (
                deadline,
                p50_cancellation_owner(Arc::new(std::sync::atomic::AtomicBool::new(false))),
            ),
        ] {
            let mut fields = unsafe {
                [
                    reml_box_bool(1),
                    reml_box_bool(1),
                    reml_box_i64(1),
                    deadline_field,
                    cancellation_field,
                ]
            };
            let options = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
            for field in fields {
                if !field.is_null() {
                    unsafe { crate::dec_ref(field) };
                }
            }
            let host = "localhost";
            let rejected = super::reml_std_net_naming_resolve_v1(
                RuntimeAbiString {
                    data: host.as_ptr().cast(),
                    length: host.len() as i64,
                },
                std::ptr::null_mut(),
                options,
            );
            assert!(unsafe { reml_is_ctor_Err(rejected) });
            unsafe {
                crate::dec_ref(rejected);
                crate::dec_ref(options);
            }
        }
    }
}

#[cfg(test)]
mod address_boundary_tests {
    use super::*;
    use crate::concurrency_control_abi::p50_cancellation_owner;
    use std::sync::{atomic::AtomicBool, Arc};

    fn text(value: &str) -> RuntimeAbiString {
        RuntimeAbiString {
            data: value.as_ptr().cast(),
            length: value.len() as i64,
        }
    }
    fn assert_error(result: *mut c_void, kind: &str, message: &str) {
        unsafe {
            assert!(crate::reml_is_ctor_tag(result, crate::RESULT_TAG_ERR));
            let owner = crate::reml_adt_payload(result); // Payload borrowed from the parent Result.
            let payload = p50_foreign_payload(owner).unwrap() as *const RuntimePortableNetError;
            assert_eq!((*payload)._magic, PORTABLE_NET_ERROR_MAGIC);
            assert_eq!((*payload).kind, kind);
            assert_eq!((*payload)._message, message);
            dec_ref(result);
        }
    }
    fn options(ipv4: bool, ipv6: bool, max: i64, cancellation: *mut c_void) -> *mut c_void {
        unsafe {
            let mut fields = [
                crate::reml_box_bool(u8::from(ipv4)),
                crate::reml_box_bool(u8::from(ipv6)),
                reml_box_i64(max),
                std::ptr::null_mut(),
                cancellation,
            ];
            let record = reml_record_from(5, fields.as_mut_ptr());
            for field in fields {
                if !field.is_null() {
                    dec_ref(field);
                }
            }
            record
        }
    }
    #[test]
    fn resolver_rejection_priority_preserves_host_options_service_and_gate_order() {
        let null = std::ptr::null_mut();
        assert_error(
            reml_std_net_naming_resolve_v1(
                RuntimeAbiString {
                    data: std::ptr::null(),
                    length: 0,
                },
                null,
                null,
            ),
            "invalid_host",
            "resolver host is missing",
        );
        assert_error(
            reml_std_net_naming_resolve_v1(text(&"x".repeat(254)), null, null),
            "limit_exceeded",
            "resolver input exceeds limits",
        );
        assert_error(
            reml_std_net_naming_resolve_v1(text("127.0.0.1"), null, null),
            "invalid_options",
            "resolver options record is invalid",
        );
        let missing = options(false, false, 0, null);
        assert_error(
            reml_std_net_naming_resolve_v1(text("127.0.0.1"), null, missing),
            "invalid_options",
            "resolver cancellation handle is required",
        );
        unsafe {
            dec_ref(missing);
        }
        let cancelled = p50_cancellation_owner(Arc::new(AtomicBool::new(true)));
        let opts = options(true, true, 1, cancelled);
        let invalid_service = unsafe { net_box_string("unknown-service") };
        assert_error(
            reml_std_net_naming_resolve_v1(text("127.0.0.1"), invalid_service, opts),
            "invalid_service",
            "resolver service is invalid",
        );
        assert_error(
            reml_std_net_naming_resolve_v1(text("127.0.0.1"), null, opts),
            "cancelled",
            "resolver was cancelled or expired",
        );
        unsafe {
            dec_ref(invalid_service);
            dec_ref(opts);
        }
    }
    #[test]
    fn numeric_address_and_error_owners_survive_parent_drop_with_explicit_retain() {
        let parsed = reml_std_net_addr_parse_ip_v1(text("::1"));
        let owner = unsafe { crate::reml_adt_payload(parsed) };
        unsafe {
            crate::inc_ref(owner);
            dec_ref(parsed);
        }
        assert_eq!(
            portable_ip_from_value(owner),
            Some(std::net::IpAddr::V6(std::net::Ipv6Addr::LOCALHOST))
        );
        let reversed = reml_std_net_naming_reverse_v1(owner, std::ptr::null_mut());
        unsafe {
            assert_eq!(
                net_string_from_value(crate::reml_adt_payload(reversed)).as_deref(),
                Some("localhost")
            );
            dec_ref(reversed);
            dec_ref(owner);
        }
        let failed = reml_std_net_addr_parse_ip_v1(text("fe80::1%en0"));
        let owner = unsafe { crate::reml_adt_payload(failed) };
        unsafe {
            crate::inc_ref(owner);
            dec_ref(failed);
            let payload = p50_foreign_payload(owner).unwrap() as *const RuntimePortableNetError;
            assert_eq!((*payload).kind, "invalid_address");
            assert_eq!((*payload)._message, "IP address violates portable syntax");
            dec_ref(owner);
        }
        let address = portable_ip_owner("192.0.2.1".parse().unwrap());
        assert_error(
            reml_std_net_naming_reverse_v1(address, std::ptr::null_mut()),
            "unsupported",
            "portable runtime only guarantees loopback reverse lookup",
        );
        unsafe {
            dec_ref(address);
        }
    }
    #[test]
    fn resolver_collection_retains_host_order_deduplicates_and_checks_bounds_without_lookup() {
        let a = "127.0.0.2:80".parse::<std::net::SocketAddr>().unwrap();
        let b = "[::1]:80".parse::<std::net::SocketAddr>().unwrap();
        let c = "127.0.0.1:80".parse::<std::net::SocketAddr>().unwrap();
        let addresses = net_resolver::collect_addresses([a, b, a, c].into_iter(), true, false, 2);
        assert_eq!(addresses, vec![a, c]);
        let list = build_resolver_address_list(addresses);
        assert_eq!(crate::reml_runtime_list_length(list), 2);
        unsafe {
            dec_ref(list);
        }
    }
}
