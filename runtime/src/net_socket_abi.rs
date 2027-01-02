//! `std.net.tcp` and `std.net.udp`: socket owners, limits, capability checks, and audit records.
//!
//! Every handle is a shared owner. Waiting operations borrow it, so closing one copy wakes the
//! operations that wait on the others.
use super::{
    dec_ref, net_box_bytes, net_box_i64, net_bytes_from_value, ok_result, reml_foreign_owner_new,
    reml_foreign_owner_payload_for, reml_get_type_tag, reml_is_ctor_tag, reml_record_from,
    reml_tuple_from, REML_TAG_BOOL, REML_TAG_INT,
};
use crate::audit::NetUdpAuditEvent;
use crate::net_address_abi::{portable_socket_address_from_value, portable_socket_address_owner};
use crate::net_audit_abi::{record_tcp_connect, record_tcp_listen, record_udp};
use crate::net_error_abi::{net_error_result, stable_io_error_message, NetErrorKindTag};
pub(super) use crate::net_socket_state::{connect_until_cancelled, SocketError, SocketState};
use crate::runtime::api::{
    check_capability_for_launch, TCP_CONNECT_CAPABILITY, TCP_LISTEN_CAPABILITY,
    UDP_BIND_CAPABILITY, UDP_RECEIVE_CAPABILITY, UDP_SEND_CAPABILITY,
};
use crate::stage::StageId;
use std::{
    ffi::c_void,
    io::{self, Read, Write},
    net::{Shutdown, SocketAddr, TcpListener, TcpStream, UdpSocket},
    panic::{catch_unwind, AssertUnwindSafe},
    ptr::null_mut,
    time::Instant,
};

const TCP_MAX_BYTES: usize = 16 * 1024 * 1024;
const UDP_MAX_BYTES: usize = 65_507;

type Value = *mut c_void;
/// The error side is an owned `Err(NetError)` that the operation returns as it is.
type Checked<T> = Result<T, Value>;

macro_rules! socket_owner {
    ($socket:ty, $make:ident, $get:ident, $release:ident) => {
        pub(super) fn $make(socket: $socket) -> io::Result<*mut c_void> {
            socket.set_nonblocking(true)?;
            let payload = Box::into_raw(Box::new(SocketState::new(socket))).cast();
            let owner = unsafe { reml_foreign_owner_new(payload, $release as *mut c_void) };
            if owner.is_null() {
                $release(payload);
                return Err(io::ErrorKind::OutOfMemory.into());
            }
            Ok(owner)
        }

        extern "C" fn $release(payload: *mut c_void) {
            drop(unsafe { Box::from_raw(payload.cast::<SocketState<$socket>>()) });
        }

        pub(super) unsafe fn $get(value: *mut c_void) -> Option<&'static SocketState<$socket>> {
            let payload = unsafe { reml_foreign_owner_payload_for(value, $release as *mut c_void) };
            unsafe { payload.cast::<SocketState<$socket>>().as_ref() }
        }
    };
}

socket_owner!(
    UdpSocket,
    make_udp_socket_handle,
    udp_socket_handle_from_value,
    release_udp_socket_owner
);
socket_owner!(
    TcpStream,
    make_tcp_stream_handle,
    tcp_stream_handle_from_value,
    release_tcp_stream_owner
);
socket_owner!(
    TcpListener,
    make_tcp_listener_handle,
    tcp_listener_handle_from_value,
    release_tcp_listener_owner
);

fn error(kind: NetErrorKindTag, key: &str, message: &str, retryable: bool) -> Value {
    net_error_result(kind, message, key, retryable, null_mut())
}

fn violation(key: &str, message: &str) -> Value {
    error(NetErrorKindTag::ProtocolViolation, key, message, false)
}

fn invalid_address(key: &str, message: &str) -> Value {
    error(NetErrorKindTag::InvalidAddress, key, message, false)
}

fn guarded(operation: impl FnOnce() -> Checked<Value>) -> Value {
    match catch_unwind(AssertUnwindSafe(operation)) {
        Ok(Ok(value)) => ok_result(value),
        Ok(Err(error)) => error,
        Err(_) => error(
            NetErrorKindTag::Unsupported,
            "net.provider_panic",
            "network provider panicked",
            false,
        ),
    }
}

/// Checks the grant captured at launch, records the decision, and returns the code of a denial.
pub(crate) fn launch_denial(launch: u64, capability: &'static str) -> Option<&'static str> {
    const STAGE: StageId = StageId::Stable;
    let verdict = check_capability_for_launch(launch, capability, STAGE, "native");
    let (actual, key) = match verdict {
        Ok(actual) => (Some(actual), None),
        Err(failure) => (failure.actual_stage, Some(failure.kind.diagnostic_code())),
    };
    crate::launch_capability_abi::record_native_capability_check(
        capability,
        STAGE.as_str(),
        actual.as_ref().map(StageId::as_str),
        "native-operation",
        key,
    );
    key
}

fn authorize(launch: u64, capability: &'static str) -> Result<(), (&'static str, Value)> {
    match launch_denial(launch, capability) {
        None => Ok(()),
        Some(key) => Err((
            key,
            error(
                NetErrorKindTag::PermissionDenied,
                key,
                &format!("the launch does not grant {capability}"),
                false,
            ),
        )),
    }
}

fn io_error(operation: &str, value: io::Error) -> Value {
    use NetErrorKindTag::*;
    let (kind, suffix) = match value.kind() {
        io::ErrorKind::ConnectionRefused => (ConnectionRefused, "connection_refused"),
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => (Timeout, "timeout"),
        io::ErrorKind::PermissionDenied => (PermissionDenied, "permission_denied"),
        io::ErrorKind::AddrInUse => (InvalidAddress, "address_in_use"),
        io::ErrorKind::InvalidInput | io::ErrorKind::AddrNotAvailable => {
            (InvalidAddress, "invalid_address")
        }
        io::ErrorKind::ConnectionReset
        | io::ErrorKind::ConnectionAborted
        | io::ErrorKind::BrokenPipe => (ConnectionReset, "connection_reset"),
        io::ErrorKind::NetworkUnreachable
        | io::ErrorKind::HostUnreachable
        | io::ErrorKind::NetworkDown => (NetworkUnreachable, "unreachable"),
        _ => (Unsupported, "failed"),
    };
    error(
        kind,
        &format!("net.{operation}_{suffix}"),
        &stable_io_error_message(&value),
        matches!(kind, Timeout),
    )
}

fn socket_error(operation: &str, failure: SocketError) -> Value {
    match failure {
        SocketError::Closed => error(
            NetErrorKindTag::ConnectionReset,
            "net.socket.closed",
            "socket is closed",
            false,
        ),
        SocketError::Cancelled => error(
            NetErrorKindTag::Timeout,
            "net.cancelled",
            "network operation cancelled",
            false,
        ),
        SocketError::DeadlineExpired => error(
            NetErrorKindTag::Timeout,
            "net.deadline_expired",
            "network deadline expired",
            true,
        ),
        SocketError::Io(value) => io_error(operation, value),
    }
}

fn check_cancellation(value: Value) -> Checked<()> {
    if value.is_null() || crate::p50_cancellation_from_value(value).is_some() {
        return Ok(());
    }
    Err(violation(
        "net.invalid_cancellation",
        "cancellation handle is invalid",
    ))
}

fn deadline_value(option: Value) -> Checked<Option<Instant>> {
    if option.is_null() || unsafe { reml_is_ctor_tag(option, 0) } {
        return Ok(None);
    }
    crate::p50_deadline_from_value(option)
        .map(|deadline| Some(deadline.expires_at()))
        .ok_or_else(|| violation("net.invalid_deadline", "deadline handle is invalid"))
}

fn address_value(value: Value) -> Checked<SocketAddr> {
    portable_socket_address_from_value(value)
        .ok_or_else(|| invalid_address("net.address.invalid", "socket address is invalid"))
}

fn address_owner(address: SocketAddr) -> Value {
    portable_socket_address_owner(address.ip(), address.port())
}

fn option_field(options: Value, index: usize, tag: u32) -> Checked<Value> {
    crate::p50_record_field(options, index, 2)
        .filter(|field| unsafe { reml_get_type_tag(*field) } == tag)
        .ok_or_else(|| violation("net.invalid_options", "socket options are invalid"))
}

fn bool_option(options: Value, index: usize) -> Checked<bool> {
    let field = option_field(options, index, REML_TAG_BOOL)?;
    Ok(unsafe { crate::reml_unbox_bool(field) })
}

fn tcp_stream(value: Value) -> Checked<&'static SocketState<TcpStream>> {
    unsafe { tcp_stream_handle_from_value(value) }
        .ok_or_else(|| invalid_address("net.tcp.invalid_stream", "tcp stream handle is invalid"))
}

fn tcp_listener(value: Value) -> Checked<&'static SocketState<TcpListener>> {
    unsafe { tcp_listener_handle_from_value(value) }.ok_or_else(|| {
        invalid_address("net.tcp.invalid_listener", "tcp listener handle is invalid")
    })
}

fn udp_socket(value: Value) -> Checked<&'static SocketState<UdpSocket>> {
    unsafe { udp_socket_handle_from_value(value) }
        .ok_or_else(|| invalid_address("net.udp.invalid_socket", "udp socket handle is invalid"))
}

/// Returns a bound socket. `std::net` always reuses TCP addresses and never reuses UDP ones, so the
/// option has to be applied here, before the bind.
#[cfg(unix)]
fn bound_socket(
    address: SocketAddr,
    kind: libc::c_int,
    reuse_address: bool,
) -> io::Result<std::os::fd::OwnedFd> {
    use std::mem::{size_of, zeroed};
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

    fn check(status: libc::c_int) -> io::Result<libc::c_int> {
        if status == -1 {
            Err(io::Error::last_os_error())
        } else {
            Ok(status)
        }
    }

    let family = if address.is_ipv4() {
        libc::AF_INET
    } else {
        libc::AF_INET6
    };
    let socket = unsafe { OwnedFd::from_raw_fd(check(libc::socket(family, kind, 0))?) };
    let fd = socket.as_raw_fd();
    check(unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) })?;
    let set = |name: libc::c_int, enabled: bool| {
        let enabled = libc::c_int::from(enabled);
        check(unsafe {
            libc::setsockopt(
                fd,
                libc::SOL_SOCKET,
                name,
                (&raw const enabled).cast(),
                size_of::<libc::c_int>() as libc::socklen_t,
            )
        })
    };
    set(libc::SO_REUSEADDR, reuse_address)?;
    #[cfg(target_vendor = "apple")]
    set(libc::SO_NOSIGPIPE, true)?;
    match address {
        SocketAddr::V4(address) => {
            let mut native: libc::sockaddr_in = unsafe { zeroed() };
            native.sin_family = libc::AF_INET as libc::sa_family_t;
            native.sin_port = address.port().to_be();
            native.sin_addr.s_addr = u32::from_ne_bytes(address.ip().octets());
            check(unsafe {
                libc::bind(
                    fd,
                    (&raw const native).cast(),
                    size_of::<libc::sockaddr_in>() as libc::socklen_t,
                )
            })?;
        }
        SocketAddr::V6(address) => {
            let mut native: libc::sockaddr_in6 = unsafe { zeroed() };
            native.sin6_family = libc::AF_INET6 as libc::sa_family_t;
            native.sin6_port = address.port().to_be();
            native.sin6_addr.s6_addr = address.ip().octets();
            native.sin6_flowinfo = address.flowinfo();
            native.sin6_scope_id = address.scope_id();
            check(unsafe {
                libc::bind(
                    fd,
                    (&raw const native).cast(),
                    size_of::<libc::sockaddr_in6>() as libc::socklen_t,
                )
            })?;
        }
    }
    Ok(socket)
}

#[cfg(unix)]
fn bind_tcp(address: SocketAddr, backlog: i32, reuse_address: bool) -> io::Result<TcpListener> {
    use std::os::fd::AsRawFd;
    let socket = bound_socket(address, libc::SOCK_STREAM, reuse_address)?;
    if unsafe { libc::listen(socket.as_raw_fd(), backlog) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(socket.into())
}

#[cfg(unix)]
fn bind_udp(address: SocketAddr, reuse_address: bool) -> io::Result<UdpSocket> {
    bound_socket(address, libc::SOCK_DGRAM, reuse_address).map(Into::into)
}

#[cfg(not(unix))]
fn bind_tcp(_: SocketAddr, _: i32, _: bool) -> io::Result<TcpListener> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(not(unix))]
fn bind_udp(_: SocketAddr, _: bool) -> io::Result<UdpSocket> {
    Err(io::ErrorKind::Unsupported.into())
}

#[no_mangle]
pub extern "C" fn reml_std_net_tcp_connect_v1(
    address: Value,
    options: Value,
    launch: u64,
) -> Value {
    let started = Instant::now();
    if let Err((key, denied)) = authorize(launch, TCP_CONNECT_CAPABILITY) {
        record_tcp_connect(None, started.elapsed(), Some(key));
        return denied;
    }
    let peer = portable_socket_address_from_value(address);
    let result = guarded(|| connect(address_value(address)?, options));
    let key = unsafe { reml_is_ctor_tag(result, crate::RESULT_TAG_ERR) }.then(|| {
        crate::p50_record_field(unsafe { crate::reml_adt_payload(result) }, 0, 5)
            .and_then(|field| unsafe { crate::net_string_from_value(field) })
            .unwrap_or_else(|| "net.tcp.connect_failed".into())
    });
    record_tcp_connect(peer, started.elapsed(), key.as_deref());
    result
}

fn connect(peer: SocketAddr, options: Value) -> Checked<Value> {
    if peer.port() == 0 {
        return Err(invalid_address(
            "net.tcp.invalid_destination_port",
            "TCP connect destination port must be between 1 and 65535",
        ));
    }
    let field = |index| {
        crate::p50_record_field(options, index, 2)
            .ok_or_else(|| violation("net.invalid_options", "socket options are invalid"))
    };
    let deadline = deadline_value(field(0)?)?;
    let cancellation = field(1)?;
    check_cancellation(cancellation)?;
    let failed = |failure| socket_error("tcp.connect", failure);
    // 接続が先に成立しても、取消しや期限切れの後に新しいソケットを渡さない。
    let gate = || {
        if crate::p50_wait_cancelled(cancellation) {
            Err(SocketError::Cancelled)
        } else if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            Err(SocketError::DeadlineExpired)
        } else {
            Ok(())
        }
    };
    gate().map_err(failed)?;
    let connected = connect_until_cancelled(cancellation, move || match deadline {
        // 0 の待ち時間は OS へ渡せない。直前に切れた期限は、接続後の確認で拒否する。
        Some(deadline) => TcpStream::connect_timeout(
            &peer,
            deadline
                .saturating_duration_since(Instant::now())
                .max(std::time::Duration::from_millis(1)),
        ),
        None => TcpStream::connect(peer),
    });
    // 期限による待機の終了は、OS のエラーではなく期限切れとして返す。
    let stream = match connected {
        Ok(stream) => stream,
        Err(SocketError::Io(error)) if error.kind() == io::ErrorKind::TimedOut => {
            gate().map_err(failed)?;
            return Err(failed(SocketError::Io(error)));
        }
        Err(failure) => return Err(failed(failure)),
    };
    gate().map_err(failed)?;
    make_tcp_stream_handle(stream).map_err(|error| io_error("tcp.connect", error))
}

#[no_mangle]
pub extern "C" fn reml_std_net_tcp_bind_v1(address: Value, options: Value, launch: u64) -> Value {
    guarded(|| {
        authorize(launch, TCP_LISTEN_CAPABILITY).map_err(|(_, denied)| denied)?;
        let address = address_value(address)?;
        let backlog = unsafe { crate::reml_unbox_i64(option_field(options, 0, REML_TAG_INT)?) };
        if !(1..=4096).contains(&backlog) {
            return Err(violation(
                "net.tcp.invalid_backlog",
                "listen backlog must be between 1 and 4096",
            ));
        }
        let listener = bind_tcp(address, backlog as i32, bool_option(options, 1)?)
            .and_then(|listener| {
                let port = listener.local_addr()?.port();
                Ok((make_tcp_listener_handle(listener)?, port))
            })
            .map_err(|error| io_error("tcp.bind", error))?;
        record_tcp_listen(listener.1);
        Ok(listener.0)
    })
}

#[no_mangle]
pub extern "C" fn reml_std_net_tcp_local_address_v1(listener: Value) -> Value {
    guarded(|| {
        tcp_listener(listener)?
            .once(TcpListener::local_addr)
            .map(address_owner)
            .map_err(|failure| socket_error("tcp.local_address", failure))
    })
}

#[no_mangle]
pub extern "C" fn reml_std_net_tcp_accept_v1(listener: Value, cancellation: Value) -> Value {
    guarded(|| {
        check_cancellation(cancellation)?;
        let (stream, peer) = tcp_listener(listener)?
            .run(
                None,
                || crate::p50_wait_cancelled(cancellation),
                TcpListener::accept,
            )
            .map_err(|failure| socket_error("tcp.accept", failure))?;
        let stream =
            make_tcp_stream_handle(stream).map_err(|error| io_error("tcp.accept", error))?;
        let peer = address_owner(peer);
        let mut fields = [stream, peer];
        let accepted = unsafe { reml_tuple_from(2, fields.as_mut_ptr()) };
        unsafe {
            dec_ref(stream);
            dec_ref(peer);
        }
        Ok(accepted)
    })
}

#[no_mangle]
pub extern "C" fn reml_std_net_tcp_read_v1(
    stream: Value,
    max_bytes: u64,
    cancellation: Value,
) -> Value {
    guarded(|| {
        let max_bytes = usize::try_from(max_bytes)
            .ok()
            .filter(|limit| (1..=TCP_MAX_BYTES).contains(limit))
            .ok_or_else(|| {
                violation(
                    "net.tcp.invalid_read_limit",
                    "read max_bytes must be between 1 and 16777216",
                )
            })?;
        check_cancellation(cancellation)?;
        let stream = tcp_stream(stream)?;
        let mut bytes = vec![0; max_bytes];
        let read = stream
            .run(
                None,
                || crate::p50_wait_cancelled(cancellation),
                |mut stream| stream.read(&mut bytes),
            )
            .map_err(|failure| socket_error("tcp.read", failure))?;
        Ok(unsafe { net_box_bytes(&bytes[..read]) })
    })
}

#[no_mangle]
pub extern "C" fn reml_std_net_tcp_write_v1(
    stream: Value,
    bytes: Value,
    cancellation: Value,
) -> Value {
    guarded(|| {
        check_cancellation(cancellation)?;
        let payload = unsafe { net_bytes_from_value(bytes) }
            .map_err(|message| violation("net.tcp.invalid_payload", &message))?;
        if payload.len() > TCP_MAX_BYTES {
            return Err(violation(
                "net.tcp.invalid_write_limit",
                "tcp write exceeds 16777216 bytes",
            ));
        }
        let written = tcp_stream(stream)?
            .run(
                None,
                || crate::p50_wait_cancelled(cancellation),
                |mut stream| stream.write(&payload),
            )
            .map_err(|failure| socket_error("tcp.write", failure))?;
        Ok(unsafe { net_box_i64(written as i64) })
    })
}

#[no_mangle]
pub extern "C" fn reml_std_net_tcp_shutdown_v1(stream: Value, direction: Value) -> Value {
    guarded(|| {
        let direction = [Shutdown::Read, Shutdown::Write, Shutdown::Both]
            .into_iter()
            .zip(0..)
            .find(|(_, tag)| unsafe { reml_is_ctor_tag(direction, *tag) })
            .ok_or_else(|| {
                violation(
                    "net.tcp.invalid_shutdown_direction",
                    "shutdown direction is invalid",
                )
            })?
            .0;
        tcp_stream(stream)?
            .once(|stream| stream.shutdown(direction))
            .map(|()| null_mut())
            .map_err(|failure| socket_error("tcp.shutdown", failure))
    })
}

#[no_mangle]
pub extern "C" fn reml_std_net_tcp_close_v1(stream: Value) -> Value {
    guarded(|| {
        let failed = |failure| socket_error("tcp.close", failure);
        let stream = tcp_stream(stream)?.take().map_err(failed)?;
        let shutdown = stream.shutdown(Shutdown::Both);
        let released = release_socket(stream);
        match shutdown {
            Err(error) if error.kind() != io::ErrorKind::NotConnected => {
                Err(failed(SocketError::Io(error)))
            }
            _ => released.map(|()| null_mut()).map_err(failed),
        }
    })
}

#[no_mangle]
pub extern "C" fn reml_std_net_tcp_close_listener_v1(listener: Value) -> Value {
    guarded(|| {
        tcp_listener(listener)?
            .take()
            .and_then(release_socket)
            .map(|()| null_mut())
            .map_err(|failure| socket_error("tcp.close_listener", failure))
    })
}

#[cfg(unix)]
fn release_socket(socket: impl std::os::fd::IntoRawFd) -> Result<(), SocketError> {
    // 失敗しても記述子番号を保持しない。番号がOSで再利用され得るため再試行しない。
    if unsafe { libc::close(socket.into_raw_fd()) } == 0 {
        Ok(())
    } else {
        Err(SocketError::Io(io::Error::last_os_error()))
    }
}

#[cfg(not(unix))]
fn release_socket<S>(socket: S) -> Result<(), SocketError> {
    drop(socket);
    Ok(())
}

#[no_mangle]
pub extern "C" fn reml_std_net_udp_bind_v1(address: Value, options: Value, launch: u64) -> Value {
    guarded(|| {
        authorize(launch, UDP_BIND_CAPABILITY).map_err(|(_, denied)| denied)?;
        let address = address_value(address)?;
        let (reuse_address, broadcast) = (bool_option(options, 0)?, bool_option(options, 1)?);
        bind_udp(address, reuse_address)
            .and_then(|socket| {
                socket.set_broadcast(broadcast)?;
                make_udp_socket_handle(socket)
            })
            .map_err(|error| io_error("udp.bind", error))
    })
}

#[no_mangle]
pub extern "C" fn reml_std_net_udp_local_address_v1(socket: Value) -> Value {
    guarded(|| {
        udp_socket(socket)?
            .once(UdpSocket::local_addr)
            .map(address_owner)
            .map_err(|failure| socket_error("udp.local_address", failure))
    })
}

#[no_mangle]
pub extern "C" fn reml_std_net_udp_send_to_v1(
    socket: Value,
    bytes: Value,
    peer: Value,
    deadline: Value,
    cancellation: Value,
    launch: u64,
) -> Value {
    guarded(|| {
        authorize(launch, UDP_SEND_CAPABILITY).map_err(|(_, denied)| denied)?;
        let payload = unsafe { net_bytes_from_value(bytes) }
            .map_err(|message| violation("net.udp.invalid_payload", &message))?;
        if payload.len() > UDP_MAX_BYTES {
            return Err(violation(
                "net.udp.invalid_payload_limit",
                "udp payload exceeds 65507 bytes",
            ));
        }
        let peer = address_value(peer)?;
        if peer.port() == 0 {
            return Err(invalid_address(
                "net.udp.invalid_destination_port",
                "UDP send destination port must be between 1 and 65535",
            ));
        }
        let deadline = deadline_value(deadline)?;
        check_cancellation(cancellation)?;
        let started = Instant::now();
        let sent = udp_socket(socket)?
            .run(
                deadline,
                || crate::p50_wait_cancelled(cancellation),
                |socket| socket.send_to(&payload, peer),
            )
            .map_err(|failure| socket_error("udp.send_to", failure))?;
        record_udp(NetUdpAuditEvent::Send, peer, sent, started.elapsed());
        Ok(unsafe { net_box_i64(sent as i64) })
    })
}

#[no_mangle]
pub extern "C" fn reml_std_net_udp_receive_from_v1(
    socket: Value,
    limit: u64,
    deadline: Value,
    cancellation: Value,
    launch: u64,
) -> Value {
    guarded(|| {
        authorize(launch, UDP_RECEIVE_CAPABILITY).map_err(|(_, denied)| denied)?;
        let limit = usize::try_from(limit)
            .ok()
            .filter(|limit| (1..=UDP_MAX_BYTES).contains(limit))
            .ok_or_else(|| {
                violation(
                    "net.udp.invalid_limit",
                    "udp receive limit must be between 1 and 65507",
                )
            })?;
        let deadline = deadline_value(deadline)?;
        check_cancellation(cancellation)?;
        let socket = udp_socket(socket)?;
        let started = Instant::now();
        // OS は入りきらない分を黙って捨てる。1バイト多く用意して、上限を超えたことを見分ける。
        let mut buffer = vec![0; limit + 1];
        let (received, peer) = socket
            .run(
                deadline,
                || crate::p50_wait_cancelled(cancellation),
                |socket| socket.recv_from(&mut buffer),
            )
            .map_err(|failure| socket_error("udp.receive_from", failure))?;
        if received > limit {
            return Err(violation(
                "net.udp.datagram_too_large",
                &format!("datagram exceeds the receive limit of {limit} bytes"),
            ));
        }
        record_udp(NetUdpAuditEvent::Receive, peer, received, started.elapsed());
        let bytes = unsafe { net_box_bytes(&buffer[..received]) };
        let peer = address_owner(peer);
        let mut fields = [bytes, peer];
        let datagram = unsafe { reml_record_from(2, fields.as_mut_ptr()) };
        unsafe {
            dec_ref(bytes);
            dec_ref(peer);
        }
        Ok(datagram)
    })
}

#[no_mangle]
pub extern "C" fn reml_std_net_udp_close_v1(socket: Value) -> Value {
    guarded(|| {
        udp_socket(socket)?
            .take()
            .and_then(release_socket)
            .map(|()| null_mut())
            .map_err(|failure| socket_error("udp.close", failure))
    })
}

#[cfg(test)]
#[path = "runtime_tests/net_socket_abi_tests.rs"]
mod tests;
