//! Darwin arm64 native provider for `reml-profile-net`.
//!
//! Converts inputs explicitly to internal carriers and applies profile-specific limits,
//! cancellation, deadlines, and ownership independently of the public `std.net` symbols.

use crate::net_socket_abi::{self, connect_until_cancelled, SocketError};
use crate::runtime::api::{
    check_capability_for_launch, CapabilityCheckErrorKind, TCP_CONNECT_CAPABILITY,
};
use crate::stage::StageId;
use std::ffi::c_void;
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Instant;

#[cfg(unix)]
use std::os::fd::AsRawFd;
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};

const PROFILE_NET_DESCRIPTOR_MAGIC: u64 = 0x5245_4d4c_504e_4554;
const PROFILE_NET_DESCRIPTOR_VERSION: u32 = 1;
const LOCAL_NAME_MAX_BYTES: usize = 103;
const READ_MAX_BYTES: usize = 16 * 1024 * 1024;
const UDP_MAX_BYTES: usize = 65_507;
const TCP_CONNECT_STAGE: StageId = StageId::Stable;

#[repr(C)]
pub struct ProfileNetDescriptorBundleV1 {
    magic: u64,
    version: u32,
    _reserved: u32,
}

static DESCRIPTOR_BUNDLE: ProfileNetDescriptorBundleV1 = ProfileNetDescriptorBundleV1 {
    magic: PROFILE_NET_DESCRIPTOR_MAGIC,
    version: PROFILE_NET_DESCRIPTOR_VERSION,
    _reserved: 0,
};

#[cfg(unix)]
struct LocalListenerResource {
    listener: UnixListener,
    path: std::path::PathBuf,
}

#[cfg(unix)]
impl Drop for LocalListenerResource {
    fn drop(&mut self) {
        let _ = self.listener.local_addr();
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(unix)]
extern "C" fn release_local_listener(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut LocalListenerResource) });
    }
}

#[cfg(unix)]
extern "C" fn release_local_stream(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut UnixStream) });
    }
}

fn error(
    kind: crate::net_error_abi::NetErrorKindTag,
    message: &str,
    key: &str,
    retryable: bool,
) -> *mut c_void {
    crate::net_error_abi::net_error_result(kind, message, key, retryable, std::ptr::null_mut())
}

fn panic_error() -> *mut c_void {
    error(
        crate::net_error_abi::NetErrorKindTag::Unsupported,
        "profile net provider panicked",
        "profile.net.provider_panic",
        false,
    )
}

fn guarded(operation: impl FnOnce() -> *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(operation)).unwrap_or_else(|_| panic_error())
}

fn cancellation_gate(value: *mut c_void) -> Result<(), *mut c_void> {
    validate_cancellation(value)?;
    if crate::p50_wait_cancelled(value) {
        return Err(socket_operation_error("", SocketError::Cancelled));
    }
    Ok(())
}

fn validate_cancellation(value: *mut c_void) -> Result<(), *mut c_void> {
    if value.is_null() {
        return Ok(());
    }
    if crate::p50_cancellation_from_value(value).is_none() {
        return Err(error(
            crate::net_error_abi::NetErrorKindTag::ProtocolViolation,
            "cancellation handle is invalid",
            "profile.net.invalid_cancellation",
            false,
        ));
    }
    Ok(())
}

fn socket_operation_error(operation: &str, failure: SocketError) -> *mut c_void {
    use crate::net_error_abi::NetErrorKindTag::{ConnectionReset, Timeout};
    match failure {
        SocketError::Closed => error(
            ConnectionReset,
            "socket is closed",
            "profile.net.socket.closed",
            false,
        ),
        SocketError::Cancelled => error(
            Timeout,
            "network operation cancelled",
            "profile.net.cancelled",
            false,
        ),
        SocketError::DeadlineExpired => error(
            Timeout,
            "network deadline expired",
            "profile.net.deadline_expired",
            true,
        ),
        SocketError::Io(value) => io_error(operation, value),
    }
}

fn deadline_value(option: *mut c_void) -> Result<Option<Instant>, *mut c_void> {
    if option.is_null() || unsafe { crate::reml_is_ctor_tag(option, 0) } {
        return Ok(None);
    }
    if unsafe { crate::reml_get_type_tag(option) } == crate::REML_TAG_ADT
        && !unsafe { crate::reml_is_ctor_tag(option, 1) }
    {
        return Err(error(
            crate::net_error_abi::NetErrorKindTag::ProtocolViolation,
            "deadline option is invalid",
            "profile.net.invalid_deadline",
            false,
        ));
    }
    let Some(deadline) = crate::p50_deadline_from_value(option) else {
        return Err(error(
            crate::net_error_abi::NetErrorKindTag::ProtocolViolation,
            "deadline handle is invalid",
            "profile.net.invalid_deadline",
            false,
        ));
    };
    Ok(Some(deadline.expires_at()))
}

fn check_deadline(deadline: Option<Instant>) -> Result<(), *mut c_void> {
    if deadline.is_some_and(|expires_at| Instant::now() >= expires_at) {
        Err(error(
            crate::net_error_abi::NetErrorKindTag::Timeout,
            "network deadline expired",
            "profile.net.deadline_expired",
            true,
        ))
    } else {
        Ok(())
    }
}

fn listen_options(value: *mut c_void) -> Result<(i32, bool), *mut c_void> {
    let Some(backlog) = crate::p50_record_field(value, 0, 2) else {
        return Err(error(
            crate::net_error_abi::NetErrorKindTag::ProtocolViolation,
            "listen options record is invalid",
            "profile.net.invalid_listen_options",
            false,
        ));
    };
    let Some(reuse) = crate::p50_record_field(value, 1, 2) else {
        return Err(error(
            crate::net_error_abi::NetErrorKindTag::ProtocolViolation,
            "listen options record is invalid",
            "profile.net.invalid_listen_options",
            false,
        ));
    };
    if unsafe { crate::reml_get_type_tag(backlog) } != crate::REML_TAG_INT
        || unsafe { crate::reml_get_type_tag(reuse) } != crate::REML_TAG_BOOL
    {
        return Err(error(
            crate::net_error_abi::NetErrorKindTag::ProtocolViolation,
            "listen options fields are invalid",
            "profile.net.invalid_listen_options",
            false,
        ));
    }
    let backlog = unsafe { crate::reml_unbox_i64(backlog) };
    if !(1..=4096).contains(&backlog) {
        return Err(error(
            crate::net_error_abi::NetErrorKindTag::ProtocolViolation,
            "listen backlog must be between 1 and 4096",
            "profile.net.invalid_backlog",
            false,
        ));
    }
    Ok((backlog as i32, unsafe { crate::reml_unbox_bool(reuse) }))
}

fn connect_options(value: *mut c_void) -> Result<(Option<Instant>, *mut c_void), *mut c_void> {
    let Some(deadline) = crate::p50_record_field(value, 0, 2) else {
        return Err(error(
            crate::net_error_abi::NetErrorKindTag::ProtocolViolation,
            "connect options record is invalid",
            "profile.net.invalid_connect_options",
            false,
        ));
    };
    let Some(cancellation) = crate::p50_record_field(value, 1, 2) else {
        return Err(error(
            crate::net_error_abi::NetErrorKindTag::ProtocolViolation,
            "connect options record is invalid",
            "profile.net.invalid_connect_options",
            false,
        ));
    };
    Ok((deadline_value(deadline)?, cancellation))
}

fn udp_options(value: *mut c_void) -> Result<(bool, bool), *mut c_void> {
    let Some(reuse) = crate::p50_record_field(value, 0, 2) else {
        return Err(error(
            crate::net_error_abi::NetErrorKindTag::ProtocolViolation,
            "udp options record is invalid",
            "profile.net.invalid_udp_options",
            false,
        ));
    };
    let Some(broadcast) = crate::p50_record_field(value, 1, 2) else {
        return Err(error(
            crate::net_error_abi::NetErrorKindTag::ProtocolViolation,
            "udp options record is invalid",
            "profile.net.invalid_udp_options",
            false,
        ));
    };
    if unsafe { crate::reml_get_type_tag(reuse) } != crate::REML_TAG_BOOL
        || unsafe { crate::reml_get_type_tag(broadcast) } != crate::REML_TAG_BOOL
    {
        return Err(error(
            crate::net_error_abi::NetErrorKindTag::ProtocolViolation,
            "udp options fields are invalid",
            "profile.net.invalid_udp_options",
            false,
        ));
    }
    Ok((unsafe { crate::reml_unbox_bool(reuse) }, unsafe {
        crate::reml_unbox_bool(broadcast)
    }))
}

fn profile_datagram(bytes: &[u8], peer: std::net::SocketAddr) -> *mut c_void {
    unsafe {
        let bytes = crate::net_box_bytes(bytes);
        let peer = crate::net_address_abi::portable_socket_address_owner(peer.ip(), peer.port());
        let mut fields = [bytes, peer];
        let record = crate::reml_record_from(2, fields.as_mut_ptr());
        crate::dec_ref(bytes);
        crate::dec_ref(peer);
        record
    }
}

#[cfg(unix)]
fn configure_listener(listener: &TcpListener, backlog: i32, reuse: bool) -> std::io::Result<()> {
    use std::ffi::c_int;
    unsafe extern "C" {
        fn listen(socket: c_int, backlog: c_int) -> c_int;
        fn setsockopt(
            socket: c_int,
            level: c_int,
            option_name: c_int,
            option_value: *const c_void,
            option_len: u32,
        ) -> c_int;
    }
    #[cfg(target_vendor = "apple")]
    const SOL_SOCKET: i32 = 0xffff;
    #[cfg(not(target_vendor = "apple"))]
    const SOL_SOCKET: i32 = 1;
    #[cfg(target_vendor = "apple")]
    const SO_REUSEADDR: i32 = 0x0004;
    #[cfg(not(target_vendor = "apple"))]
    const SO_REUSEADDR: i32 = 2;
    let fd = listener.as_raw_fd();
    let reuse = i32::from(reuse);
    if unsafe {
        setsockopt(
            fd,
            SOL_SOCKET,
            SO_REUSEADDR,
            (&reuse as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        )
    } != 0
    {
        return Err(std::io::Error::last_os_error());
    }
    if unsafe { listen(fd, backlog) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(unix))]
fn configure_listener(_: &TcpListener, _: i32, _: bool) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "profile.net native listener requires unix",
    ))
}

fn io_error(operation: &str, value: std::io::Error) -> *mut c_void {
    let (kind, suffix, retryable) = match value.kind() {
        std::io::ErrorKind::ConnectionRefused => (
            crate::net_error_abi::NetErrorKindTag::ConnectionRefused,
            "connection_refused",
            false,
        ),
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => (
            crate::net_error_abi::NetErrorKindTag::Timeout,
            "timeout",
            true,
        ),
        std::io::ErrorKind::PermissionDenied => (
            crate::net_error_abi::NetErrorKindTag::PermissionDenied,
            "permission_denied",
            false,
        ),
        std::io::ErrorKind::InvalidInput
        | std::io::ErrorKind::AddrNotAvailable
        | std::io::ErrorKind::AddrInUse => (
            crate::net_error_abi::NetErrorKindTag::InvalidAddress,
            "invalid_address",
            false,
        ),
        std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::BrokenPipe => (
            crate::net_error_abi::NetErrorKindTag::ConnectionReset,
            "connection_reset",
            false,
        ),
        _ => (
            crate::net_error_abi::NetErrorKindTag::Unsupported,
            "failed",
            false,
        ),
    };
    error(
        kind,
        &crate::net_error_abi::stable_io_error_message(&value),
        &format!("profile.net.{operation}_{suffix}"),
        retryable,
    )
}

#[no_mangle]
pub extern "C" fn reml_profile_net_descriptor_bundle_v1() -> *const ProfileNetDescriptorBundleV1 {
    &DESCRIPTOR_BUNDLE
}

#[no_mangle]
pub extern "C" fn reml_profile_net_local_bind_v1(name: *mut c_void) -> *mut c_void {
    guarded(|| {
        let Some(name) = (unsafe { crate::net_string_from_value(name) }) else {
            return error(
                crate::net_error_abi::NetErrorKindTag::InvalidAddress,
                "local socket name is invalid",
                "profile.net.local.invalid_name",
                false,
            );
        };
        if name.is_empty() || name.as_bytes().contains(&0) || name.len() > LOCAL_NAME_MAX_BYTES {
            return error(
                crate::net_error_abi::NetErrorKindTag::InvalidAddress,
                "local socket name violates provider bounds",
                "profile.net.local.invalid_name",
                false,
            );
        }
        #[cfg(unix)]
        {
            match UnixListener::bind(&name) {
                Ok(listener) => {
                    let resource = Box::new(LocalListenerResource {
                        listener,
                        path: name.into(),
                    });
                    let payload = Box::into_raw(resource).cast();
                    let owner = unsafe {
                        crate::reml_foreign_owner_new(
                            payload,
                            release_local_listener as *mut c_void,
                        )
                    };
                    crate::ok_result(owner)
                }
                Err(value) => io_error("local.bind", value),
            }
        }
        #[cfg(not(unix))]
        {
            error(
                crate::net_error_abi::NetErrorKindTag::Unsupported,
                "local sockets are unsupported",
                "profile.net.unsupported_target",
                false,
            )
        }
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_net_local_connect_v1(
    name: *mut c_void,
    deadline: *mut c_void,
) -> *mut c_void {
    guarded(|| {
        let Some(name) = (unsafe { crate::net_string_from_value(name) }) else {
            return error(
                crate::net_error_abi::NetErrorKindTag::InvalidAddress,
                "local socket name is invalid",
                "profile.net.local.invalid_name",
                false,
            );
        };
        if name.is_empty() || name.as_bytes().contains(&0) || name.len() > LOCAL_NAME_MAX_BYTES {
            return error(
                crate::net_error_abi::NetErrorKindTag::InvalidAddress,
                "local socket name violates provider bounds",
                "profile.net.local.invalid_name",
                false,
            );
        }
        let deadline = match deadline_value(deadline) {
            Ok(value) => value,
            Err(error) => return error,
        };
        if let Err(error) = check_deadline(deadline) {
            return error;
        }
        #[cfg(unix)]
        {
            match UnixStream::connect(name) {
                Ok(stream) => {
                    if let Err(error) = check_deadline(deadline) {
                        return error;
                    }
                    let payload = Box::into_raw(Box::new(stream)).cast();
                    let owner = unsafe {
                        crate::reml_foreign_owner_new(payload, release_local_stream as *mut c_void)
                    };
                    crate::ok_result(owner)
                }
                Err(value) => io_error("local.connect", value),
            }
        }
        #[cfg(not(unix))]
        {
            error(
                crate::net_error_abi::NetErrorKindTag::Unsupported,
                "local sockets are unsupported",
                "profile.net.unsupported_target",
                false,
            )
        }
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_net_tcp_bind_v1(
    address: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    guarded(|| {
        let Some(address) = crate::net_address_abi::portable_socket_address_from_value(address)
        else {
            return error(
                crate::net_error_abi::NetErrorKindTag::InvalidAddress,
                "socket address is invalid",
                "profile.net.tcp.invalid_address",
                false,
            );
        };
        let (backlog, reuse) = match listen_options(options) {
            Ok(value) => value,
            Err(error) => return error,
        };
        let bound = TcpListener::bind(address).and_then(|listener| {
            configure_listener(&listener, backlog, reuse)?;
            net_socket_abi::make_tcp_listener_handle(listener)
        });
        match bound {
            Ok(listener) => crate::ok_result(listener),
            Err(value) => io_error("tcp.bind", value),
        }
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_net_tcp_connect_v1(
    _address: *mut c_void,
    _options: *mut c_void,
) -> *mut c_void {
    guarded(|| {
        error(
            crate::net_error_abi::NetErrorKindTag::PermissionDenied,
            "TCP connect requires launch capability evidence. Rebuild the executable.",
            CapabilityCheckErrorKind::Indeterminate.diagnostic_code(),
            false,
        )
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_net_tcp_connect_v2(
    address: *mut c_void,
    options: *mut c_void,
    launch: u64,
) -> *mut c_void {
    let result = guarded(|| {
        let started = Instant::now();
        let verdict = check_capability_for_launch(
            launch,
            TCP_CONNECT_CAPABILITY,
            TCP_CONNECT_STAGE,
            "native",
        );
        let (actual_stage, error_key) = match verdict {
            Ok(actual) => (Some(actual), None),
            Err(failure) => (failure.actual_stage, Some(failure.kind.diagnostic_code())),
        };
        crate::launch_capability_abi::record_native_capability_check(
            TCP_CONNECT_CAPABILITY,
            TCP_CONNECT_STAGE.as_str(),
            actual_stage.as_ref().map(StageId::as_str),
            "native-operation",
            error_key,
        );
        if let Err(failure) = verdict {
            let key = failure.kind.diagnostic_code();
            crate::net_audit_abi::record_profile_tcp_connect(
                TCP_CONNECT_CAPABILITY,
                None,
                started.elapsed(),
                Some(key),
            );
            let detail = crate::system_capability_abi::box_capability_check_error(
                TCP_CONNECT_CAPABILITY,
                Some(TCP_CONNECT_STAGE),
                "native",
                failure,
            );
            return crate::net_error_abi::net_capability_denial_result(detail, key);
        }
        let peer = crate::net_address_abi::portable_socket_address_from_value(address);
        let result = guarded(|| match connect_tcp_socket(peer, options) {
            Ok(stream) => match net_socket_abi::make_tcp_stream_handle(stream) {
                Ok(stream) => crate::ok_result(stream),
                Err(value) => io_error("tcp.connect", value),
            },
            Err(error) => error,
        });
        let error_key = if unsafe { crate::reml_is_ctor_tag(result, crate::RESULT_TAG_ERR) } {
            let error = unsafe { crate::reml_adt_payload(result) };
            Some(
                crate::p50_record_field(error, 0, 5)
                    .and_then(|field| unsafe { crate::net_string_from_value(field) })
                    .unwrap_or_else(|| "profile.net.tcp.connect_failed".into()),
            )
        } else {
            None
        };
        crate::net_audit_abi::record_profile_tcp_connect(
            TCP_CONNECT_CAPABILITY,
            peer,
            started.elapsed(),
            error_key.as_deref(),
        );
        result
    });
    crate::net_error_abi::into_source_net_result(result)
}

fn connect_tcp_socket(
    peer: Option<SocketAddr>,
    options: *mut c_void,
) -> Result<TcpStream, *mut c_void> {
    let address = peer.ok_or_else(|| {
        error(
            crate::net_error_abi::NetErrorKindTag::InvalidAddress,
            "socket address is invalid",
            "profile.net.tcp.invalid_address",
            false,
        )
    })?;
    if address.port() == 0 {
        return Err(invalid_socket(
            "tcp.invalid_destination_port",
            "TCP connect destination port must be between 1 and 65535",
        ));
    }
    let (deadline, cancellation) = connect_options(options)?;
    cancellation_gate(cancellation)?;
    let connected = if let Some(expires_at) = deadline {
        let timeout = expires_at.saturating_duration_since(Instant::now());
        if timeout.is_zero() {
            return Err(error(
                crate::net_error_abi::NetErrorKindTag::Timeout,
                "network deadline expired",
                "profile.net.deadline_expired",
                true,
            ));
        }
        connect_until_cancelled(cancellation, move || {
            TcpStream::connect_timeout(&address, timeout)
        })
    } else {
        connect_until_cancelled(cancellation, move || TcpStream::connect(address))
    };
    let stream = connected.map_err(|failure| match failure {
        SocketError::Io(error) => io_error("tcp.connect", error),
        failure => socket_operation_error("tcp.connect", failure),
    })?;
    cancellation_gate(cancellation)?;
    check_deadline(deadline)?;
    Ok(stream)
}

#[no_mangle]
pub extern "C" fn reml_profile_net_tcp_accept_v1(
    listener: *mut c_void,
    cancellation: *mut c_void,
) -> *mut c_void {
    guarded(|| {
        if let Err(error) = validate_cancellation(cancellation) {
            return error;
        }
        let Some(listener) = (unsafe { net_socket_abi::tcp_listener_handle_from_value(listener) })
        else {
            return invalid_socket("tcp.invalid_listener", "tcp listener handle is invalid");
        };
        match listener.run(
            None,
            || crate::p50_wait_cancelled(cancellation),
            TcpListener::accept,
        ) {
            Ok((stream, peer)) => {
                let stream = match net_socket_abi::make_tcp_stream_handle(stream) {
                    Ok(stream) => stream,
                    Err(value) => return io_error("tcp.accept", value),
                };
                let peer =
                    crate::net_address_abi::portable_socket_address_owner(peer.ip(), peer.port());
                let mut fields = [stream, peer];
                let tuple = unsafe { crate::reml_tuple_from(2, fields.as_mut_ptr()) };
                unsafe {
                    crate::dec_ref(stream);
                    crate::dec_ref(peer);
                }
                crate::ok_result(tuple)
            }
            Err(failure) => socket_operation_error("tcp.accept", failure),
        }
    })
}

fn invalid_socket(key: &str, message: &str) -> *mut c_void {
    error(
        crate::net_error_abi::NetErrorKindTag::InvalidAddress,
        message,
        &format!("profile.net.{key}"),
        false,
    )
}

#[no_mangle]
pub extern "C" fn reml_profile_net_tcp_local_address_v1(listener: *mut c_void) -> *mut c_void {
    guarded(|| {
        let Some(listener) = (unsafe { net_socket_abi::tcp_listener_handle_from_value(listener) })
        else {
            return invalid_socket("tcp.invalid_listener", "tcp listener handle is invalid");
        };
        match listener.once(TcpListener::local_addr) {
            Ok(address) => crate::ok_result(crate::net_address_abi::portable_socket_address_owner(
                address.ip(),
                address.port(),
            )),
            Err(failure) => socket_operation_error("tcp.local_address", failure),
        }
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_net_tcp_read_v1(
    stream: *mut c_void,
    max_bytes: usize,
    cancellation: *mut c_void,
) -> *mut c_void {
    guarded(|| {
        if max_bytes == 0 || max_bytes > READ_MAX_BYTES {
            return error(
                crate::net_error_abi::NetErrorKindTag::ProtocolViolation,
                "read max_bytes must be between 1 and 16777216",
                "profile.net.tcp.invalid_read_limit",
                false,
            );
        }
        if let Err(error) = validate_cancellation(cancellation) {
            return error;
        }
        let Some(stream) = (unsafe { net_socket_abi::tcp_stream_handle_from_value(stream) }) else {
            return invalid_socket("tcp.invalid_stream", "tcp stream handle is invalid");
        };
        let mut bytes = vec![0; max_bytes];
        match stream.run(
            None,
            || crate::p50_wait_cancelled(cancellation),
            |mut stream| stream.read(&mut bytes),
        ) {
            Ok(read) => {
                bytes.truncate(read);
                crate::ok_result(unsafe { crate::net_box_bytes(&bytes) })
            }
            Err(failure) => socket_operation_error("tcp.read", failure),
        }
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_net_tcp_shutdown_v1(
    stream: *mut c_void,
    direction: *mut c_void,
) -> *mut c_void {
    guarded(|| {
        let Some(stream) = (unsafe { crate::net_socket_abi::tcp_stream_handle_from_value(stream) })
        else {
            return error(
                crate::net_error_abi::NetErrorKindTag::InvalidAddress,
                "tcp stream handle is invalid",
                "profile.net.tcp.invalid_stream",
                false,
            );
        };
        let direction = if unsafe { crate::reml_is_ctor_tag(direction, 0) } {
            Shutdown::Read
        } else if unsafe { crate::reml_is_ctor_tag(direction, 1) } {
            Shutdown::Write
        } else if unsafe { crate::reml_is_ctor_tag(direction, 2) } {
            Shutdown::Both
        } else {
            return error(
                crate::net_error_abi::NetErrorKindTag::ProtocolViolation,
                "shutdown direction is invalid",
                "profile.net.tcp.invalid_shutdown_direction",
                false,
            );
        };
        match stream.once(|stream| stream.shutdown(direction)) {
            Ok(()) => crate::ok_result(std::ptr::null_mut()),
            Err(failure) => socket_operation_error("tcp.shutdown", failure),
        }
    })
}

fn valid_descriptor(descriptor: *const ProfileNetDescriptorBundleV1) -> Result<(), *mut c_void> {
    if std::ptr::eq(descriptor, &DESCRIPTOR_BUNDLE) {
        return Ok(());
    }
    Err(error(
        crate::net_error_abi::NetErrorKindTag::ProtocolViolation,
        "profile net descriptor is invalid",
        "profile.net.invalid_descriptor",
        false,
    ))
}

#[no_mangle]
pub extern "C" fn reml_profile_net_tcp_close_v1(
    resource: *mut c_void,
    descriptor: *const ProfileNetDescriptorBundleV1,
) -> *mut c_void {
    guarded(|| {
        if let Err(error) = valid_descriptor(descriptor) {
            return error;
        }
        let closed = unsafe { net_socket_abi::close_profile_tcp_resource(resource) };
        match closed {
            Some(Ok(()) | Err(SocketError::Io(_))) => {}
            Some(Err(SocketError::Closed))
                if unsafe { net_socket_abi::tcp_stream_handle_from_value(resource) }
                    .is_some_and(|handle| handle.finish_legacy_transfer()) => {}
            Some(Err(_)) => {
                return invalid_socket(
                    "tcp.invalid_resource",
                    "socket resource is closed or foreign",
                )
            }
            None => {
                return invalid_socket(
                    "tcp.invalid_resource",
                    "resource does not implement SocketResource",
                )
            }
        }
        unsafe { crate::dec_ref(resource) };
        crate::ok_result(std::ptr::null_mut())
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_net_tcp_close_v2(
    resource: *mut c_void,
    descriptor: *const ProfileNetDescriptorBundleV1,
) -> *mut c_void {
    guarded(|| {
        if let Err(error) = valid_descriptor(descriptor) {
            return error;
        }
        match unsafe { net_socket_abi::close_profile_tcp_resource(resource) } {
            Some(Ok(())) => crate::ok_result(std::ptr::null_mut()),
            Some(Err(failure)) => socket_operation_error("tcp.close", failure),
            None => invalid_socket(
                "tcp.invalid_resource",
                "resource does not implement SocketResource",
            ),
        }
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_net_tcp_write_v1(
    stream: *mut c_void,
    bytes: *mut c_void,
    cancellation: *mut c_void,
) -> *mut c_void {
    guarded(|| {
        if let Err(value) = validate_cancellation(cancellation) {
            return value;
        }
        let payload = match unsafe { crate::net_bytes_from_value(bytes) } {
            Ok(value) if value.len() <= READ_MAX_BYTES => value,
            Ok(_) => {
                return error(
                    crate::net_error_abi::NetErrorKindTag::ProtocolViolation,
                    "tcp write exceeds 16777216 bytes",
                    "profile.net.tcp.write_invalid_limit",
                    false,
                )
            }
            Err(message) => {
                return error(
                    crate::net_error_abi::NetErrorKindTag::ProtocolViolation,
                    &message,
                    "profile.net.tcp.write_invalid_bytes",
                    false,
                )
            }
        };
        let Some(stream) = (unsafe { net_socket_abi::tcp_stream_handle_from_value(stream) }) else {
            return invalid_socket("tcp.invalid_stream", "tcp stream handle is invalid");
        };
        match stream.run(
            None,
            || crate::p50_wait_cancelled(cancellation),
            |mut stream| stream.write(&payload),
        ) {
            Ok(written) => crate::ok_result(unsafe { crate::net_box_i64(written as i64) }),
            Err(failure) => socket_operation_error("tcp.write", failure),
        }
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_net_udp_bind_v1(
    address: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    guarded(|| {
        let Some(address) = crate::net_address_abi::portable_socket_address_from_value(address)
        else {
            return error(
                crate::net_error_abi::NetErrorKindTag::InvalidAddress,
                "socket address is invalid",
                "profile.net.udp.invalid_address",
                false,
            );
        };
        let (reuse, broadcast) = match udp_options(options) {
            Ok(value) => value,
            Err(value) => return value,
        };
        match UdpSocket::bind(address) {
            Ok(socket) => {
                if let Err(value) = socket.set_broadcast(broadcast) {
                    return io_error("udp.bind", value);
                }
                #[cfg(unix)]
                if reuse {
                    use std::ffi::c_int;
                    unsafe extern "C" {
                        fn setsockopt(
                            socket: c_int,
                            level: c_int,
                            option_name: c_int,
                            option_value: *const c_void,
                            option_len: u32,
                        ) -> c_int;
                    }
                    #[cfg(target_vendor = "apple")]
                    const SOL_SOCKET: i32 = 0xffff;
                    #[cfg(not(target_vendor = "apple"))]
                    const SOL_SOCKET: i32 = 1;
                    #[cfg(target_vendor = "apple")]
                    const SO_REUSEADDR: i32 = 0x0004;
                    #[cfg(not(target_vendor = "apple"))]
                    const SO_REUSEADDR: i32 = 2;
                    let enabled = 1_i32;
                    if unsafe {
                        setsockopt(
                            socket.as_raw_fd(),
                            SOL_SOCKET,
                            SO_REUSEADDR,
                            (&enabled as *const i32).cast(),
                            4,
                        )
                    } != 0
                    {
                        return io_error("udp.bind", std::io::Error::last_os_error());
                    }
                }
                match net_socket_abi::make_udp_socket_handle(socket) {
                    Ok(socket) => crate::ok_result(socket),
                    Err(value) => io_error("udp.bind", value),
                }
            }
            Err(value) => io_error("udp.bind", value),
        }
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_net_udp_close_v1(socket: *mut c_void) -> *mut c_void {
    guarded(|| {
        let Some(socket) = (unsafe { net_socket_abi::udp_socket_handle_from_value(socket) }) else {
            return invalid_socket("udp.invalid_socket", "udp socket handle is invalid");
        };
        match socket.take().and_then(net_socket_abi::release_socket) {
            Ok(()) => crate::ok_result(std::ptr::null_mut()),
            Err(failure) => socket_operation_error("udp.close", failure),
        }
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_net_udp_local_address_v1(socket: *mut c_void) -> *mut c_void {
    guarded(|| {
        let Some(socket) = (unsafe { net_socket_abi::udp_socket_handle_from_value(socket) }) else {
            return invalid_socket("udp.invalid_socket", "udp socket handle is invalid");
        };
        match socket.once(UdpSocket::local_addr) {
            Ok(address) => crate::ok_result(crate::net_address_abi::portable_socket_address_owner(
                address.ip(),
                address.port(),
            )),
            Err(failure) => socket_operation_error("udp.local_address", failure),
        }
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_net_udp_receive_from_v1(
    socket: *mut c_void,
    limit: usize,
    deadline: *mut c_void,
) -> *mut c_void {
    reml_profile_net_udp_receive_from_v2(socket, limit, deadline, std::ptr::null_mut())
}

#[no_mangle]
pub extern "C" fn reml_profile_net_udp_receive_from_v2(
    socket: *mut c_void,
    limit: usize,
    deadline: *mut c_void,
    cancellation: *mut c_void,
) -> *mut c_void {
    guarded(|| {
        if !(1..=UDP_MAX_BYTES).contains(&limit) {
            return error(
                crate::net_error_abi::NetErrorKindTag::ProtocolViolation,
                "udp receive limit must be between 1 and 65507",
                "profile.net.udp.invalid_limit",
                false,
            );
        }
        let deadline = match deadline_value(deadline) {
            Ok(value) => value,
            Err(value) => return value,
        };
        if let Err(value) = validate_cancellation(cancellation) {
            return value;
        }
        let Some(socket) = (unsafe { net_socket_abi::udp_socket_handle_from_value(socket) }) else {
            return invalid_socket("udp.invalid_socket", "udp socket handle is invalid");
        };
        let mut buffer = vec![0; limit];
        match socket.run(
            deadline,
            || crate::p50_wait_cancelled(cancellation),
            |socket| socket.recv_from(&mut buffer),
        ) {
            Ok((received, peer)) => crate::ok_result(profile_datagram(&buffer[..received], peer)),
            Err(failure) => socket_operation_error("udp.receive_from", failure),
        }
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_net_udp_send_to_v1(
    socket: *mut c_void,
    bytes: *mut c_void,
    peer: *mut c_void,
    deadline: *mut c_void,
) -> *mut c_void {
    reml_profile_net_udp_send_to_v2(socket, bytes, peer, deadline, std::ptr::null_mut())
}

#[no_mangle]
pub extern "C" fn reml_profile_net_udp_send_to_v2(
    socket: *mut c_void,
    bytes: *mut c_void,
    peer: *mut c_void,
    deadline: *mut c_void,
    cancellation: *mut c_void,
) -> *mut c_void {
    guarded(|| {
        let payload = match unsafe { crate::net_bytes_from_value(bytes) } {
            Ok(value) if value.len() <= UDP_MAX_BYTES => value,
            Ok(_) => {
                return error(
                    crate::net_error_abi::NetErrorKindTag::ProtocolViolation,
                    "udp payload exceeds 65507 bytes",
                    "profile.net.udp.invalid_payload_limit",
                    false,
                )
            }
            Err(message) => {
                return error(
                    crate::net_error_abi::NetErrorKindTag::ProtocolViolation,
                    &message,
                    "profile.net.udp.invalid_payload",
                    false,
                )
            }
        };
        let Some(peer) = crate::net_address_abi::portable_socket_address_from_value(peer) else {
            return invalid_socket("udp.invalid_address", "peer address is invalid");
        };
        if peer.port() == 0 {
            return invalid_socket(
                "udp.invalid_destination_port",
                "UDP send destination port must be between 1 and 65535",
            );
        }
        let deadline = match deadline_value(deadline) {
            Ok(value) => value,
            Err(value) => return value,
        };
        if let Err(value) = validate_cancellation(cancellation) {
            return value;
        }
        let Some(socket) = (unsafe { net_socket_abi::udp_socket_handle_from_value(socket) }) else {
            return invalid_socket("udp.invalid_socket", "udp socket handle is invalid");
        };
        match socket.run(
            deadline,
            || crate::p50_wait_cancelled(cancellation),
            |socket| socket.send_to(&payload, peer),
        ) {
            Ok(sent) => crate::ok_result(unsafe { crate::net_box_i64(sent as i64) }),
            Err(failure) => socket_operation_error("udp.send_to", failure),
        }
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_net_value_release_v1(value: *mut c_void) {
    if !value.is_null() {
        unsafe { crate::dec_ref(value) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launch_capability_abi::{
        reml_capture_launch_capabilities_v1, reml_release_launch_capabilities_v1,
        with_native_launch_capabilities,
    };
    use std::sync::atomic::AtomicBool;

    unsafe fn ok_payload(result: *mut c_void) -> *mut c_void {
        if !unsafe { crate::reml_is_ctor_tag(result, crate::RESULT_TAG_OK) } {
            let error = unsafe { crate::reml_adt_payload(result) };
            let key = crate::p50_record_field(error, 0, 5)
                .and_then(|value| unsafe { crate::net_string_from_value(value) })
                .unwrap_or_else(|| "<missing diagnostic key>".into());
            let message = crate::p50_record_field(error, 2, 5)
                .and_then(|value| unsafe { crate::net_string_from_value(value) })
                .unwrap_or_else(|| "<missing message>".into());
            panic!("expected profile.net Ok, got {key}: {message}");
        }
        unsafe { crate::reml_adt_payload(result) }
    }

    fn listen_options(backlog: i64, reuse: bool) -> *mut c_void {
        unsafe {
            let backlog = crate::reml_box_i64(backlog);
            let reuse = crate::reml_box_bool(u8::from(reuse));
            let mut fields = [backlog, reuse];
            let record = crate::reml_record_from(2, fields.as_mut_ptr());
            crate::dec_ref(backlog);
            crate::dec_ref(reuse);
            record
        }
    }

    fn connect_options(cancellation: *mut c_void, deadline: *mut c_void) -> *mut c_void {
        unsafe {
            let mut fields = [deadline, cancellation];
            crate::reml_record_from(2, fields.as_mut_ptr())
        }
    }

    fn udp_options_value(reuse: bool, broadcast: bool) -> *mut c_void {
        unsafe {
            let reuse = crate::reml_box_bool(u8::from(reuse));
            let broadcast = crate::reml_box_bool(u8::from(broadcast));
            let mut fields = [reuse, broadcast];
            let record = crate::reml_record_from(2, fields.as_mut_ptr());
            crate::dec_ref(reuse);
            crate::dec_ref(broadcast);
            record
        }
    }

    fn address(value: std::net::SocketAddr) -> *mut c_void {
        crate::net_address_abi::portable_socket_address_owner(value.ip(), value.port())
    }

    fn granted_launch() -> u64 {
        with_native_launch_capabilities("net.tcp.connect@stable".into(), || {
            reml_capture_launch_capabilities_v1()
        })
    }

    #[test]
    fn tcp_connect_audits_the_capability_and_the_returned_result() {
        let _guard = crate::test_support::lock();
        let registry = crate::capability::CapabilityRegistry::registry();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let peer = listener.local_addr().unwrap();
        let address = address(peer);
        let cancellation =
            crate::p50_cancellation_owner(std::sync::Arc::new(AtomicBool::new(false)));
        let deadline = crate::p50_deadline_owner(std::time::Duration::from_secs(30));
        let options = connect_options(cancellation, deadline);
        let baseline = registry.capability_checks().len();

        let launch = granted_launch();
        let connected = reml_profile_net_tcp_connect_v2(address, options, launch);
        assert!(unsafe { crate::reml_is_ctor_tag(connected, crate::RESULT_TAG_OK) });
        drop(listener.accept().unwrap());
        drop(listener);
        let refused = reml_profile_net_tcp_connect_v2(address, options, launch);
        reml_release_launch_capabilities_v1(launch);
        assert!(unsafe { crate::reml_is_ctor_tag(refused, crate::RESULT_TAG_ERR) });

        let events = registry.capability_checks();
        let mut events = events[baseline..]
            .iter()
            .filter(|event| event.envelope.capability.as_deref() == Some(TCP_CONNECT_CAPABILITY));
        for (outcome, error) in [
            ("success", None),
            ("error", Some("profile.net.tcp.connect_connection_refused")),
        ] {
            let check = events.next().unwrap();
            check.validate().unwrap();
            assert_eq!(check.event_kind(), Some("capability_check"));
            assert_eq!(
                check.envelope.metadata["capability.source"],
                "native-operation"
            );
            assert_eq!(check.envelope.metadata["capability.result"], "success");
            let operation = events.next().unwrap();
            operation.validate().unwrap();
            assert_eq!(operation.event_kind(), Some(TCP_CONNECT_CAPABILITY));
            assert_eq!(
                operation.envelope.metadata["capability.id"],
                TCP_CONNECT_CAPABILITY
            );
            assert_eq!(operation.envelope.metadata["net.peer"], peer.to_string());
            assert_eq!(operation.envelope.metadata["net.outcome"], outcome);
            assert_eq!(
                operation
                    .envelope
                    .metadata
                    .get("error.code")
                    .and_then(serde_json::Value::as_str),
                error
            );
        }
        assert!(events.next().is_none());
        for value in [connected, refused, options, cancellation, address, deadline] {
            unsafe { crate::dec_ref(value) };
        }
    }

    #[test]
    fn tcp_read_checks_size_bounds_before_using_the_stream() {
        let _guard = crate::test_support::lock();
        for (max_bytes, expected_key) in [
            (0, "profile.net.tcp.invalid_read_limit"),
            (1, "profile.net.tcp.invalid_stream"),
            (READ_MAX_BYTES, "profile.net.tcp.invalid_stream"),
            (READ_MAX_BYTES + 1, "profile.net.tcp.invalid_read_limit"),
            (usize::MAX, "profile.net.tcp.invalid_read_limit"),
        ] {
            let result =
                reml_profile_net_tcp_read_v1(std::ptr::null_mut(), max_bytes, std::ptr::null_mut());
            unsafe {
                assert!(crate::reml_is_ctor_tag(result, crate::RESULT_TAG_ERR));
                let error = crate::reml_adt_payload(result);
                let key = crate::p50_record_field(error, 0, 5)
                    .and_then(|field| crate::net_string_from_value(field));
                assert_eq!(key.as_deref(), Some(expected_key), "{max_bytes}");
                crate::dec_ref(result);
            }
        }
    }

    #[test]
    fn tcp_bind_connect_accept_read_shutdown_close_lifecycle() {
        let _guard = crate::test_support::lock();
        let cancellation =
            crate::p50_cancellation_owner(std::sync::Arc::new(AtomicBool::new(false)));
        let options = listen_options(32, true);
        let bind_address = address("127.0.0.1:0".parse().unwrap());
        let bound = reml_profile_net_tcp_bind_v1(bind_address, options);
        let listener = unsafe { ok_payload(bound) };
        unsafe { crate::inc_ref(listener) };
        let native_address =
            unsafe { crate::net_socket_abi::tcp_listener_handle_from_value(listener) }
                .unwrap()
                .once(TcpListener::local_addr)
                .unwrap();
        let connect_address = address(native_address);
        let connect_options = connect_options(cancellation, std::ptr::null_mut());
        let launch = granted_launch();
        let connected = reml_profile_net_tcp_connect_v2(connect_address, connect_options, launch);
        reml_release_launch_capabilities_v1(launch);
        let client = unsafe { ok_payload(connected) };
        unsafe { crate::inc_ref(client) };
        let accepted = reml_profile_net_tcp_accept_v1(listener, cancellation);
        let tuple = unsafe { ok_payload(accepted) };
        let server = unsafe { crate::reml_tuple_get(tuple, 0) };
        let payload = unsafe { crate::net_box_bytes(b"ping") };
        let written = reml_profile_net_tcp_write_v1(client, payload, cancellation);
        assert_eq!(unsafe { crate::reml_unbox_i64(ok_payload(written)) }, 4);
        let received = reml_profile_net_tcp_read_v1(server, 4, cancellation);
        assert!(unsafe { crate::reml_is_ctor_tag(received, crate::RESULT_TAG_OK) });
        let read_cancelled =
            crate::p50_cancellation_owner(std::sync::Arc::new(AtomicBool::new(true)));
        let rejected = reml_profile_net_tcp_read_v1(server, 4, read_cancelled);
        assert!(unsafe { crate::reml_is_ctor_tag(rejected, crate::RESULT_TAG_ERR) });
        let both = unsafe { crate::reml_adt_new(2, std::ptr::null_mut()) };
        let shutdown = reml_profile_net_tcp_shutdown_v1(client, both);
        assert!(unsafe { crate::reml_is_ctor_tag(shutdown, crate::RESULT_TAG_OK) });
        let closed = reml_profile_net_tcp_close_v1(client, &DESCRIPTOR_BUNDLE);
        assert!(unsafe { crate::reml_is_ctor_tag(closed, crate::RESULT_TAG_OK) });
        unsafe { crate::inc_ref(listener) };
        let listener_closed = reml_profile_net_tcp_close_v1(listener, &DESCRIPTOR_BUNDLE);
        assert!(unsafe { crate::reml_is_ctor_tag(listener_closed, crate::RESULT_TAG_OK) });
        for value in [
            bound,
            options,
            bind_address,
            connect_address,
            connect_options,
            connected,
            accepted,
            payload,
            written,
            received,
            cancellation,
            read_cancelled,
            rejected,
            both,
            shutdown,
            closed,
            listener_closed,
        ] {
            reml_profile_net_value_release_v1(value);
        }
    }

    #[cfg(unix)]
    #[test]
    fn local_bind_connect_and_name_limits() {
        let _guard = crate::test_support::lock();
        let directory = tempfile::Builder::new()
            .prefix("reml-profile-net-")
            .tempdir_in("/tmp")
            .unwrap();
        let path = directory.path().join("profile-net.sock");
        let name = unsafe { crate::net_box_string(path.to_str().unwrap()) };
        let bound = reml_profile_net_local_bind_v1(name);
        let _listener = unsafe { ok_payload(bound) };
        let none = unsafe { crate::reml_adt_new(0, std::ptr::null_mut()) };
        let connected = reml_profile_net_local_connect_v1(name, none);
        assert!(unsafe { crate::reml_is_ctor_tag(connected, crate::RESULT_TAG_OK) });
        let invalid = unsafe { crate::net_box_string("") };
        let rejected = reml_profile_net_local_bind_v1(invalid);
        assert!(unsafe { crate::reml_is_ctor_tag(rejected, crate::RESULT_TAG_ERR) });
        for value in [bound, connected, name, none, invalid, rejected] {
            reml_profile_net_value_release_v1(value);
        }
        assert!(!path.exists(), "listener last-drop removes its socket node");
    }

    #[test]
    fn udp_bind_send_receive_and_bounds() {
        let _guard = crate::test_support::lock();
        let options = udp_options_value(false, false);
        let sender_address = address("127.0.0.1:0".parse().unwrap());
        let receiver_address = address("127.0.0.1:0".parse().unwrap());
        let sender_result = reml_profile_net_udp_bind_v1(sender_address, options);
        let receiver_result = reml_profile_net_udp_bind_v1(receiver_address, options);
        let sender = unsafe { ok_payload(sender_result) };
        let receiver = unsafe { ok_payload(receiver_result) };
        let peer = unsafe { crate::net_socket_abi::udp_socket_handle_from_value(receiver) }
            .unwrap()
            .once(UdpSocket::local_addr)
            .unwrap();
        let peer_value = address(peer);
        let bytes = unsafe { crate::net_box_bytes(b"pong") };
        let none = unsafe { crate::reml_adt_new(0, std::ptr::null_mut()) };
        let sent = reml_profile_net_udp_send_to_v1(sender, bytes, peer_value, none);
        assert_eq!(unsafe { crate::reml_unbox_i64(ok_payload(sent)) }, 4);
        let received = reml_profile_net_udp_receive_from_v1(receiver, 4, none);
        assert!(unsafe { crate::reml_is_ctor_tag(received, crate::RESULT_TAG_OK) });
        let rejected = reml_profile_net_udp_receive_from_v1(receiver, 0, none);
        assert!(unsafe { crate::reml_is_ctor_tag(rejected, crate::RESULT_TAG_ERR) });
        for value in [
            options,
            sender_address,
            receiver_address,
            sender_result,
            receiver_result,
            peer_value,
            bytes,
            none,
            sent,
            received,
            rejected,
        ] {
            reml_profile_net_value_release_v1(value);
        }
    }
}
