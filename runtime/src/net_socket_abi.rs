//! Opaque native owners, socket state, and bridge control for UDP and TCP.
use super::{
    dec_ref, net_box_bytes, net_box_i64, net_box_string, net_bytes_from_value, net_field_ptr,
    net_option_i64, net_string_from_value, ok_result, reml_box_i64, reml_foreign_owner_new,
    reml_foreign_owner_payload_for, reml_get_type_tag, reml_is_ctor_tag, reml_record_from,
    reml_runtime_net_tcp_connect_audit, reml_runtime_net_tcp_listen_audit,
    reml_runtime_net_udp_receive_audit, reml_runtime_net_udp_send_audit, reml_tuple_from,
    reml_unbox_i64, RuntimeAbiString, REML_TAG_RECORD,
};
use crate::net_error_abi::stable_io_error_message;
use crate::net_error_abi::{net_error_result, NetErrorKindTag};
pub(super) use crate::net_socket_state::{connect_until_cancelled, SocketError, SocketState};
use crate::net_url_abi::{load_url_handle, url_id_from_boxed_value};
use std::{
    ffi::c_void,
    io::{self, Read, Write},
    net::{Shutdown, TcpListener, TcpStream, ToSocketAddrs, UdpSocket},
};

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

pub(super) fn build_socket_addr_record(host: &str, port: i64) -> *mut c_void {
    unsafe {
        let host = net_box_string(host);
        let port = reml_box_i64(port);
        let mut fields = [host, port];
        let record = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
        dec_ref(host);
        dec_ref(port);
        record
    }
}
fn build_datagram_record(bytes: &[u8], host: &str, port: i64) -> *mut c_void {
    unsafe {
        let bytes = net_box_bytes(bytes);
        let peer = build_socket_addr_record(host, port);
        let mut fields = [bytes, peer];
        let record = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
        dec_ref(bytes);
        dec_ref(peer);
        record
    }
}
unsafe fn decode_socket_addr(peer: *mut c_void) -> Result<(String, u16), *mut c_void> {
    if peer.is_null() || unsafe { reml_get_type_tag(peer) } != REML_TAG_RECORD {
        return Err(net_error_result(
            NetErrorKindTag::InvalidAddress,
            "socket address must be record",
            "net.address.invalid",
            false,
            std::ptr::null_mut(),
        ));
    }
    let host = unsafe { net_string_from_value(net_field_ptr(peer, 0)) }.ok_or_else(|| {
        net_error_result(
            NetErrorKindTag::InvalidAddress,
            "socket address host is invalid",
            "net.address.invalid",
            false,
            std::ptr::null_mut(),
        )
    })?;
    let port = unsafe {
        net_option_i64(net_field_ptr(peer, 1))
            .unwrap_or_else(|| reml_unbox_i64(net_field_ptr(peer, 1)))
    };
    let port = u16::try_from(port).map_err(|_| {
        net_error_result(
            NetErrorKindTag::InvalidAddress,
            "socket address port is invalid",
            "net.address.invalid",
            false,
            std::ptr::null_mut(),
        )
    })?;
    Ok((host, port))
}
#[no_mangle]
pub extern "C" fn Udp_u002Ebind(url: *mut c_void) -> *mut c_void {
    if let Err(error) = check_socket_capability(
        "net.udp.bind",
        crate::stage::StageId::Beta,
        "net.udp.capability_denied",
        url,
    ) {
        return error;
    }
    let url = match checked_udp_bind_url(url) {
        Ok(url) => url,
        Err(error) => return error,
    };
    match UdpSocket::bind(format!("{}:{}", url.host(), url.effective_port()))
        .and_then(make_udp_socket_handle)
    {
        Ok(socket) => ok_result(socket),
        Err(error) => net_error_result(
            NetErrorKindTag::InvalidAddress,
            &error.to_string(),
            "net.udp.bind_failed",
            false,
            std::ptr::null_mut(),
        ),
    }
}

#[no_mangle]
pub extern "C" fn Udp_u002Esend_to(
    socket: *mut c_void,
    bytes: *mut c_void,
    peer: *mut c_void,
) -> *mut c_void {
    if let Err(error) = check_socket_capability(
        "net.udp.send",
        crate::stage::StageId::Beta,
        "net.udp.capability_denied",
        std::ptr::null_mut(),
    ) {
        return error;
    }
    let socket = match unsafe { checked_udp_socket(socket) } {
        Ok(handle) => handle,
        Err(error) => return error,
    };
    let payload = match unsafe { decode_udp_send_bytes(bytes) } {
        Ok(bytes) => bytes,
        Err(error) => return error,
    };
    let (host, port) = match unsafe { decode_socket_addr(peer) } {
        Ok(peer) => peer,
        Err(error) => return error,
    };
    if port == 0 {
        return net_error_result(
            NetErrorKindTag::InvalidAddress,
            "UDP send destination port must be between 1 and 65535",
            "net.address.invalid",
            false,
            std::ptr::null_mut(),
        );
    }
    let peer_text = format!("{host}:{port}");
    let started = std::time::Instant::now();
    let sent = peer_text
        .to_socket_addrs()
        .map(|peers| peers.collect::<Vec<_>>());
    let sent = sent.map_err(SocketError::Io).and_then(|peers| {
        socket.run(None, crate::current_task_cancelled, |socket| {
            socket.send_to(&payload, peers.as_slice())
        })
    });
    match sent {
        Ok(sent) => {
            audit_udp_send(&peer_text, sent, &started);
            ok_result(unsafe { net_box_i64(sent as i64) })
        }
        Err(SocketError::Io(error)) => net_error_result(
            NetErrorKindTag::ConnectionRefused,
            &error.to_string(),
            "net.udp.send_failed",
            false,
            std::ptr::null_mut(),
        ),
        Err(SocketError::Cancelled) => net_wait_cancelled(),
        Err(_) => invalid_udp_socket(),
    }
}

#[no_mangle]
pub extern "C" fn Udp_u002Erecv_from(socket: *mut c_void) -> *mut c_void {
    if let Err(error) = check_socket_capability(
        "net.udp.receive",
        crate::stage::StageId::Beta,
        "net.udp.capability_denied",
        std::ptr::null_mut(),
    ) {
        return error;
    }
    let socket = match unsafe { checked_udp_socket(socket) } {
        Ok(handle) => handle,
        Err(error) => return error,
    };
    let started = std::time::Instant::now();
    let mut buffer = vec![0_u8; u16::MAX as usize];
    match socket.run(None, crate::current_task_cancelled, |socket| {
        socket.recv_from(&mut buffer)
    }) {
        Ok((received, peer)) => {
            buffer.truncate(received);
            let peer_text = peer.to_string();
            audit_udp_receive(&peer_text, received, &started);
            ok_result(build_datagram_record(
                &buffer,
                &peer.ip().to_string(),
                i64::from(peer.port()),
            ))
        }
        Err(SocketError::Io(error)) => net_error_result(
            NetErrorKindTag::Unsupported,
            &error.to_string(),
            "net.udp.receive_failed",
            false,
            std::ptr::null_mut(),
        ),
        Err(SocketError::Cancelled) => net_wait_cancelled(),
        Err(_) => invalid_udp_socket(),
    }
}

#[no_mangle]
pub extern "C" fn Udp_u002Eclose(socket: *mut c_void) -> *mut c_void {
    if let Err(error) = check_socket_capability(
        "net.udp.bind",
        crate::stage::StageId::Stable,
        "net.udp.capability_denied",
        std::ptr::null_mut(),
    ) {
        return error;
    }
    match unsafe { udp_socket_handle_from_value(socket) }.and_then(|handle| handle.take().ok()) {
        Some(_) => ok_result(std::ptr::null_mut()),
        None => invalid_udp_socket(),
    }
}

#[no_mangle]
pub extern "C" fn Tcp_u002Econnect(url: *mut c_void) -> *mut c_void {
    if let Err(error) = check_socket_capability(
        "net.tcp.connect",
        crate::stage::StageId::Beta,
        "net.tcp.capability_denied",
        url,
    ) {
        return error;
    }
    let (url_id, url_handle) = match checked_tcp_connect_url(url) {
        Ok(url) => url,
        Err(error) => return error,
    };
    let peer = format!("{}:{}", url_handle.host(), url_handle.effective_port());
    let started = std::time::Instant::now();
    let target = peer.clone();
    let connected =
        match connect_until_cancelled(std::ptr::null_mut(), move || TcpStream::connect(target)) {
            Ok(stream) => make_tcp_stream_handle(stream),
            Err(SocketError::Io(error)) => Err(error),
            Err(_) => return net_wait_cancelled(),
        };
    match connected {
        Ok(stream) => {
            audit_tcp_connect(url_handle.raw(), &peer, &started);
            ok_result(stream)
        }
        Err(error) => tcp_connect_error_result(&error, url_id),
    }
}

#[no_mangle]
pub extern "C" fn Tcp_u002Elisten(url: *mut c_void) -> *mut c_void {
    if let Err(error) = check_socket_capability(
        "net.tcp.listen",
        crate::stage::StageId::Beta,
        "net.tcp.capability_denied",
        url,
    ) {
        return error;
    }
    let (url_id, url_handle) = match checked_tcp_listen_url(url) {
        Ok(url) => url,
        Err(error) => return error,
    };
    let bind_addr = format!("{}:{}", url_handle.host(), url_handle.effective_port());
    match TcpListener::bind(&bind_addr) {
        Ok(listener) => {
            let listen_port = listener
                .local_addr()
                .ok()
                .map(|addr| addr.port())
                .unwrap_or(url_handle.effective_port());
            match make_tcp_listener_handle(listener) {
                Ok(listener) => {
                    audit_tcp_listen(url_handle.raw(), listen_port);
                    ok_result(listener)
                }
                Err(error) => tcp_listen_error_result(&error, url_id),
            }
        }
        Err(error) => tcp_listen_error_result(&error, url_id),
    }
}

#[no_mangle]
pub extern "C" fn Tcp_u002Eaccept(listener: *mut c_void) -> *mut c_void {
    if let Err(error) = check_socket_capability(
        "net.tcp.listen",
        crate::stage::StageId::Beta,
        "net.tcp.capability_denied",
        std::ptr::null_mut(),
    ) {
        return error;
    }
    let Some(listener) = (unsafe { tcp_listener_handle_from_value(listener) }) else {
        return invalid_tcp_listener();
    };
    let outcome = listener
        .run(None, crate::current_task_cancelled, TcpListener::accept)
        .and_then(|(stream, peer)| {
            build_tcp_accept_tuple(stream, &peer.ip().to_string(), i64::from(peer.port()))
                .map_err(SocketError::Io)
        });
    match outcome {
        Ok(accepted) => ok_result(accepted),
        Err(SocketError::Io(error)) => tcp_accept_error(&error),
        Err(SocketError::Cancelled) => net_wait_cancelled(),
        Err(_) => invalid_tcp_listener(),
    }
}

fn tcp_accept_error(error: &io::Error) -> *mut c_void {
    net_error_result(
        NetErrorKindTag::Unsupported,
        &error.to_string(),
        "net.tcp.accept_failed",
        false,
        std::ptr::null_mut(),
    )
}

const TCP_READ_MAX_BYTES: usize = 16 * 1024 * 1024;

fn tcp_io_error_result(error: &std::io::Error, operation: &str) -> *mut c_void {
    let (kind, suffix, retryable) = match error.kind() {
        std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::BrokenPipe => {
            (NetErrorKindTag::ConnectionReset, "connection_reset", false)
        }
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => {
            (NetErrorKindTag::Timeout, "timeout", true)
        }
        std::io::ErrorKind::PermissionDenied => (
            NetErrorKindTag::PermissionDenied,
            "permission_denied",
            false,
        ),
        std::io::ErrorKind::InvalidInput => {
            (NetErrorKindTag::ProtocolViolation, "invalid_input", false)
        }
        _ => (NetErrorKindTag::Unsupported, "failed", false),
    };
    net_error_result(
        kind,
        &stable_io_error_message(error),
        &format!("net.tcp.{operation}_{suffix}"),
        retryable,
        std::ptr::null_mut(),
    )
}

#[no_mangle]
pub extern "C" fn Tcp_u002Eread(stream: *mut c_void, max_bytes: i64) -> *mut c_void {
    if let Err(error) = check_socket_capability(
        "net.tcp.connect",
        crate::stage::StageId::Beta,
        "net.tcp.capability_denied",
        std::ptr::null_mut(),
    ) {
        return error;
    }
    let max_bytes = match decode_tcp_read_limit(max_bytes) {
        Ok(limit) => limit,
        Err(error) => return error,
    };
    let stream_handle = match unsafe { checked_tcp_io_stream(stream) } {
        Ok(handle) => handle,
        Err(error) => return error,
    };
    let mut buffer = vec![0_u8; max_bytes];
    match stream_handle.run(None, crate::current_task_cancelled, |mut stream| {
        stream.read(&mut buffer)
    }) {
        Ok(received) => {
            buffer.truncate(received);
            ok_result(unsafe { net_box_bytes(&buffer) })
        }
        Err(SocketError::Io(error)) => tcp_io_error_result(&error, "read"),
        Err(SocketError::Cancelled) => net_wait_cancelled(),
        Err(_) => invalid_tcp_stream(),
    }
}

#[no_mangle]
pub extern "C" fn Tcp_u002Ewrite(stream: *mut c_void, bytes: *mut c_void) -> *mut c_void {
    if let Err(error) = check_socket_capability(
        "net.tcp.connect",
        crate::stage::StageId::Beta,
        "net.tcp.capability_denied",
        std::ptr::null_mut(),
    ) {
        return error;
    }
    let stream_handle = match unsafe { checked_tcp_io_stream(stream) } {
        Ok(handle) => handle,
        Err(error) => return error,
    };
    let bytes = match unsafe { decode_tcp_write_bytes(bytes) } {
        Ok(bytes) => bytes,
        Err(error) => return error,
    };
    match stream_handle.run(None, crate::current_task_cancelled, |mut stream| {
        stream.write(&bytes)
    }) {
        Ok(written) => ok_result(unsafe { net_box_i64(written as i64) }),
        Err(SocketError::Io(error)) => tcp_io_error_result(&error, "write"),
        Err(SocketError::Cancelled) => net_wait_cancelled(),
        Err(_) => invalid_tcp_stream(),
    }
}

#[no_mangle]
pub extern "C" fn Tcp_u002Eshutdown(stream: *mut c_void, mode: *mut c_void) -> *mut c_void {
    if let Err(error) = check_socket_capability(
        "net.tcp.connect",
        crate::stage::StageId::Beta,
        "net.tcp.capability_denied",
        std::ptr::null_mut(),
    ) {
        return error;
    }
    let stream_handle = match unsafe { checked_tcp_io_stream(stream) } {
        Ok(handle) => handle,
        Err(error) => return error,
    };
    let mode = match decode_tcp_shutdown_mode(mode) {
        Ok(mode) => mode,
        Err(error) => return error,
    };
    match stream_handle.once(|stream| stream.shutdown(mode)) {
        Ok(()) => ok_result(std::ptr::null_mut()),
        Err(SocketError::Io(error)) => tcp_io_error_result(&error, "shutdown"),
        Err(_) => invalid_tcp_stream(),
    }
}

#[no_mangle]
pub extern "C" fn Tcp_u002Eclose(stream: *mut c_void) -> *mut c_void {
    if let Err(error) = check_socket_capability(
        "net.tcp.connect",
        crate::stage::StageId::Beta,
        "net.tcp.capability_denied",
        std::ptr::null_mut(),
    ) {
        return error;
    }
    let Some(stream) =
        (unsafe { tcp_stream_handle_from_value(stream) }).and_then(|handle| handle.take().ok())
    else {
        return net_error_result(
            NetErrorKindTag::InvalidAddress,
            "tcp stream handle is invalid",
            "net.address.invalid",
            false,
            std::ptr::null_mut(),
        );
    };
    let _ = stream.shutdown(Shutdown::Both);
    drop(stream);
    ok_result(std::ptr::null_mut())
}

#[no_mangle]
pub extern "C" fn TcpListener_u002Eclose(listener: *mut c_void) -> *mut c_void {
    if let Err(error) = check_socket_capability(
        "net.tcp.listen",
        crate::stage::StageId::Beta,
        "net.tcp.capability_denied",
        std::ptr::null_mut(),
    ) {
        return error;
    }
    match unsafe { tcp_listener_handle_from_value(listener) }.and_then(|handle| handle.take().ok())
    {
        Some(_) => ok_result(std::ptr::null_mut()),
        None => invalid_tcp_listener(),
    }
}

pub(super) unsafe fn close_profile_tcp_resource(
    resource: *mut c_void,
) -> Option<Result<(), SocketError>> {
    if let Some(stream) = unsafe { tcp_stream_handle_from_value(resource) } {
        return Some(stream.take().and_then(|stream| {
            let shutdown = stream.shutdown(Shutdown::Both);
            let released = release_socket(stream);
            match shutdown {
                Err(error) if error.kind() != io::ErrorKind::NotConnected => {
                    Err(SocketError::Io(error))
                }
                _ => released,
            }
        }));
    }
    unsafe { tcp_listener_handle_from_value(resource) }
        .map(|listener| listener.take().and_then(release_socket))
}

#[cfg(unix)]
pub(super) fn release_socket(socket: impl std::os::fd::IntoRawFd) -> Result<(), SocketError> {
    // 失敗しても記述子番号を保持しない。番号がOSで再利用され得るため再試行しない。
    if unsafe { libc::close(socket.into_raw_fd()) } == 0 {
        Ok(())
    } else {
        Err(SocketError::Io(io::Error::last_os_error()))
    }
}

#[cfg(not(unix))]
pub(super) fn release_socket<S>(socket: S) -> Result<(), SocketError> {
    drop(socket);
    Ok(())
}

fn check_socket_capability(
    action: &'static str,
    stage: crate::stage::StageId,
    key: &str,
    url: *mut c_void,
) -> Result<(), *mut c_void> {
    let guard = crate::runtime::api::guard_net_capability(
        action,
        crate::stage::StageRequirement::AtLeast(stage),
        &["net"],
    );
    if let Err(error) = guard {
        return Err(net_error_result(
            NetErrorKindTag::PermissionDenied,
            &error.to_string(),
            key,
            false,
            url,
        ));
    }
    Ok(())
}

fn checked_udp_bind_url(
    url: *mut c_void,
) -> Result<crate::net_url_abi::RuntimeUrlHandle, *mut c_void> {
    let Some(url_id) = (unsafe { url_id_from_boxed_value(url) }) else {
        return Err(net_error_result(
            NetErrorKindTag::InvalidAddress,
            "udp bind url handle is invalid",
            "net.address.invalid",
            false,
            url,
        ));
    };
    let Some(url) = load_url_handle(url_id) else {
        return Err(net_error_result(
            NetErrorKindTag::InvalidAddress,
            "udp bind url handle is missing",
            "net.address.invalid",
            false,
            std::ptr::null_mut(),
        ));
    };
    if url.scheme() != "udp" {
        return Err(net_error_result(
            NetErrorKindTag::Unsupported,
            "udp.bind requires udp url",
            "net.udp.unsupported_scheme",
            false,
            std::ptr::null_mut(),
        ));
    }
    Ok(url)
}
fn checked_tcp_connect_url(
    url: *mut c_void,
) -> Result<(usize, crate::net_url_abi::RuntimeUrlHandle), *mut c_void> {
    let Some(url_id) = (unsafe { url_id_from_boxed_value(url) }) else {
        return Err(net_error_result(
            NetErrorKindTag::InvalidAddress,
            "tcp connect url handle is invalid",
            "net.address.invalid",
            false,
            url,
        ));
    };
    let Some(url_handle) = load_url_handle(url_id) else {
        return Err(net_error_result(
            NetErrorKindTag::InvalidAddress,
            "tcp connect url handle is missing",
            "net.address.invalid",
            false,
            std::ptr::null_mut(),
        ));
    };
    if url_handle.scheme() != "http" {
        return Err(net_error_result(
            NetErrorKindTag::InvalidAddress,
            "tcp.connect requires http-style host:port url in current bridge",
            "net.address.invalid",
            false,
            unsafe { net_box_i64(url_id as i64) },
        ));
    }
    Ok((url_id, url_handle))
}
fn tcp_connect_error_result(error: &std::io::Error, url_id: usize) -> *mut c_void {
    let (kind, diagnostic_key, retryable) = match error.kind() {
        std::io::ErrorKind::ConnectionRefused => (
            NetErrorKindTag::ConnectionRefused,
            "net.tcp.connect_refused",
            false,
        ),
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => {
            (NetErrorKindTag::Timeout, "net.tcp.timeout", true)
        }
        std::io::ErrorKind::InvalidInput
        | std::io::ErrorKind::AddrNotAvailable
        | std::io::ErrorKind::AddrInUse => (
            NetErrorKindTag::InvalidAddress,
            "net.address.invalid",
            false,
        ),
        _ => (
            NetErrorKindTag::Unsupported,
            "net.tcp.connect_failed",
            false,
        ),
    };
    net_error_result(
        kind,
        &stable_io_error_message(error),
        diagnostic_key,
        retryable,
        unsafe { net_box_i64(url_id as i64) },
    )
}
fn checked_tcp_listen_url(
    url: *mut c_void,
) -> Result<(usize, crate::net_url_abi::RuntimeUrlHandle), *mut c_void> {
    let Some(url_id) = (unsafe { url_id_from_boxed_value(url) }) else {
        return Err(net_error_result(
            NetErrorKindTag::InvalidAddress,
            "tcp listen url handle is invalid",
            "net.address.invalid",
            false,
            url,
        ));
    };
    let Some(url_handle) = load_url_handle(url_id) else {
        return Err(net_error_result(
            NetErrorKindTag::InvalidAddress,
            "tcp listen url handle is missing",
            "net.address.invalid",
            false,
            std::ptr::null_mut(),
        ));
    };
    if url_handle.scheme() != "http" {
        return Err(net_error_result(
            NetErrorKindTag::InvalidAddress,
            "tcp.listen requires http-style host:port url in current bridge",
            "net.address.invalid",
            false,
            unsafe { net_box_i64(url_id as i64) },
        ));
    }
    Ok((url_id, url_handle))
}
fn tcp_listen_error_result(error: &std::io::Error, url_id: usize) -> *mut c_void {
    let (kind, diagnostic_key) = match error.kind() {
        std::io::ErrorKind::PermissionDenied => (
            NetErrorKindTag::PermissionDenied,
            "net.tcp.listen_permission_denied",
        ),
        std::io::ErrorKind::AddrInUse => (NetErrorKindTag::Unsupported, "net.tcp.listen_failed"),
        std::io::ErrorKind::AddrNotAvailable | std::io::ErrorKind::InvalidInput => {
            (NetErrorKindTag::InvalidAddress, "net.address.invalid")
        }
        _ => (NetErrorKindTag::Unsupported, "net.tcp.listen_failed"),
    };
    net_error_result(
        kind,
        &stable_io_error_message(error),
        diagnostic_key,
        false,
        unsafe { net_box_i64(url_id as i64) },
    )
}
/// 実行中のタスクが取り消され、完了を待たずに戻るときの結果。
fn net_wait_cancelled() -> *mut c_void {
    net_error_result(
        NetErrorKindTag::Timeout,
        "network operation cancelled",
        "net.cancelled",
        false,
        std::ptr::null_mut(),
    )
}

fn invalid_udp_socket() -> *mut c_void {
    net_error_result(
        NetErrorKindTag::InvalidAddress,
        "udp socket handle is invalid",
        "net.address.invalid",
        false,
        std::ptr::null_mut(),
    )
}

fn invalid_tcp_listener() -> *mut c_void {
    net_error_result(
        NetErrorKindTag::InvalidAddress,
        "tcp listener handle is invalid",
        "net.address.invalid",
        false,
        std::ptr::null_mut(),
    )
}

fn invalid_tcp_stream() -> *mut c_void {
    net_error_result(
        NetErrorKindTag::InvalidAddress,
        "tcp stream handle is invalid",
        "net.tcp.invalid_stream",
        false,
        std::ptr::null_mut(),
    )
}

unsafe fn checked_udp_socket(
    socket: *mut c_void,
) -> Result<&'static SocketState<UdpSocket>, *mut c_void> {
    unsafe { udp_socket_handle_from_value(socket) }
        .filter(|socket| socket.is_open())
        .ok_or_else(invalid_udp_socket)
}

unsafe fn checked_tcp_io_stream(
    stream: *mut c_void,
) -> Result<&'static SocketState<TcpStream>, *mut c_void> {
    unsafe { tcp_stream_handle_from_value(stream) }
        .filter(|stream| stream.is_open())
        .ok_or_else(invalid_tcp_stream)
}

unsafe fn decode_udp_send_bytes(bytes: *mut c_void) -> Result<Vec<u8>, *mut c_void> {
    let payload = match unsafe { net_bytes_from_value(bytes) } {
        Ok(bytes) => bytes,
        Err(message) => {
            return Err(net_error_result(
                NetErrorKindTag::ProtocolViolation,
                &message,
                "net.udp.invalid_payload",
                false,
                std::ptr::null_mut(),
            ))
        }
    };
    Ok(payload)
}
unsafe fn decode_tcp_write_bytes(bytes: *mut c_void) -> Result<Vec<u8>, *mut c_void> {
    let bytes = match unsafe { net_bytes_from_value(bytes) } {
        Ok(bytes) => bytes,
        Err(message) => {
            return Err(net_error_result(
                NetErrorKindTag::ProtocolViolation,
                &message,
                "net.tcp.write_invalid_bytes",
                false,
                std::ptr::null_mut(),
            ))
        }
    };
    Ok(bytes)
}
fn decode_tcp_read_limit(max_bytes: i64) -> Result<usize, *mut c_void> {
    let Ok(max_bytes) = usize::try_from(max_bytes) else {
        return Err(net_error_result(
            NetErrorKindTag::ProtocolViolation,
            "tcp read max_bytes must be positive",
            "net.tcp.read_invalid_limit",
            false,
            std::ptr::null_mut(),
        ));
    };
    if max_bytes == 0 || max_bytes > TCP_READ_MAX_BYTES {
        return Err(net_error_result(
            NetErrorKindTag::ProtocolViolation,
            "tcp read max_bytes must be between 1 and 16777216",
            "net.tcp.read_invalid_limit",
            false,
            std::ptr::null_mut(),
        ));
    }
    Ok(max_bytes)
}
fn decode_tcp_shutdown_mode(mode: *mut c_void) -> Result<Shutdown, *mut c_void> {
    let mode = if unsafe { reml_is_ctor_tag(mode, 0) } {
        Shutdown::Read
    } else if unsafe { reml_is_ctor_tag(mode, 1) } {
        Shutdown::Write
    } else if unsafe { reml_is_ctor_tag(mode, 2) } {
        Shutdown::Both
    } else {
        return Err(net_error_result(
            NetErrorKindTag::ProtocolViolation,
            "tcp shutdown mode is invalid",
            "net.tcp.shutdown_invalid_mode",
            false,
            std::ptr::null_mut(),
        ));
    };
    Ok(mode)
}
fn audit_udp_send(peer_text: &str, sent: usize, started: &std::time::Instant) {
    let _ = reml_runtime_net_udp_send_audit(
        RuntimeAbiString {
            data: peer_text.as_ptr() as *const i8,
            length: peer_text.len() as i64,
        },
        sent as i64,
        started.elapsed().as_millis() as i64,
    );
}
fn audit_udp_receive(peer_text: &str, received: usize, started: &std::time::Instant) {
    let _ = reml_runtime_net_udp_receive_audit(
        RuntimeAbiString {
            data: peer_text.as_ptr() as *const i8,
            length: peer_text.len() as i64,
        },
        received as i64,
        started.elapsed().as_millis() as i64,
    );
}
fn audit_tcp_connect(raw: &str, peer: &str, started: &std::time::Instant) {
    let _ = reml_runtime_net_tcp_connect_audit(
        RuntimeAbiString {
            data: raw.as_ptr() as *const i8,
            length: raw.len() as i64,
        },
        RuntimeAbiString {
            data: peer.as_ptr() as *const i8,
            length: peer.len() as i64,
        },
        started.elapsed().as_millis() as i64,
    );
}
fn audit_tcp_listen(raw: &str, listen_port: u16) {
    let _ = reml_runtime_net_tcp_listen_audit(
        RuntimeAbiString {
            data: raw.as_ptr() as *const i8,
            length: raw.len() as i64,
        },
        listen_port as i64,
    );
}
fn build_tcp_accept_tuple(stream: TcpStream, host: &str, port: i64) -> io::Result<*mut c_void> {
    let stream = make_tcp_stream_handle(stream)?;
    Ok(unsafe {
        let peer = build_socket_addr_record(host, port);
        let mut fields = [stream, peer];
        let accepted = reml_tuple_from(fields.len() as i64, fields.as_mut_ptr());
        dec_ref(stream);
        dec_ref(peer);
        accepted
    })
}

#[cfg(all(test, not(feature = "metrics")))]
pub(crate) mod socket_runtime_tests {
    use super::*;
    use crate::net_url_abi::url_runtime_tests::normalize_url_error;
    use crate::runtime_abi_tests::{
        boxed_string_value, decode_err_payload, decode_ok_payload, normalize_audit_event,
        normalize_net_error, normalize_warning_event, normalized_timing_oracle, read_json_lines,
        unused_loopback_port,
    };
    use crate::*;
    use serde_json::Value;
    use std::{fs, net::UdpSocket as StdUdpSocket, path::PathBuf, thread, time::Duration};
    unsafe extern "C" {
        fn reml_is_ctor_Ok(value: *mut c_void) -> bool;
        fn reml_is_ctor_Err(value: *mut c_void) -> bool;
    }
    pub(crate) fn normalize_tcp_connect_event(event: &crate::audit::AuditEvent) -> Value {
        serde_json::json!({
            "event.kind": event.event_kind(),
            "event.domain": event.envelope.metadata.get("event.domain"),
            "capability": event.envelope.capability,
            "net.url": event.envelope.metadata.get("net.url"),
            "net.peer": event.envelope.metadata.get("net.peer"),
            "net.elapsed_ms": event.envelope.metadata.get("net.elapsed_ms"),
        })
    }
    pub(crate) fn normalize_tcp_listen_event(event: &crate::audit::AuditEvent) -> Value {
        serde_json::json!({
            "event.kind": event.event_kind(),
            "event.domain": event.envelope.metadata.get("event.domain"),
            "capability": event.envelope.capability,
            "net.url": event.envelope.metadata.get("net.url"),
            "net.listen_port": event.envelope.metadata.get("net.listen_port"),
        })
    }
    fn normalize_udp_recv_result(payload: *mut c_void) -> Value {
        serde_json::json!({
            "bytes_len": unsafe { crate::net_bytes_from_value(crate::net_field_ptr(payload, 0)) }
                .expect("udp recv bytes")
                .len(),
            "peer.host": unsafe { crate::net_string_from_value(crate::net_field_ptr(crate::net_field_ptr(payload, 1), 0)) },
            "peer.port": unsafe { reml_unbox_i64(crate::net_field_ptr(crate::net_field_ptr(payload, 1), 1)) },
        })
    }
    fn normalize_udp_close_result(payload: *mut c_void) -> Value {
        assert!(
            payload.is_null(),
            "udp close ok payload should be unit/null in current bridge"
        );
        serde_json::json!({
            "result": "ok",
        })
    }
    fn normalize_tcp_accept_result(payload: *mut c_void) -> Value {
        let tuple = payload as *mut crate::RemlTuple;
        assert!(!tuple.is_null(), "tcp accept payload should be tuple");
        let tuple = unsafe { &*tuple };
        assert_eq!(tuple.len, 2, "tcp accept payload should have 2 items");
        assert!(
            !tuple.items.is_null(),
            "tcp accept tuple items should exist"
        );

        let stream = unsafe { *tuple.items.add(0) };
        let peer = unsafe { *tuple.items.add(1) };
        let host = unsafe { crate::net_string_from_value(crate::net_field_ptr(peer, 0)) };
        let port = unsafe { reml_unbox_i64(crate::net_field_ptr(peer, 1)) };

        serde_json::json!({
            "stream_handle": if unsafe { super::tcp_stream_handle_from_value(stream) }.is_some() {
                "present"
            } else {
                "missing"
            },
            "peer.host": host,
            "peer.port": port,
        })
    }
    fn normalize_tcp_close_result(payload: *mut c_void) -> Value {
        assert!(
            payload.is_null(),
            "tcp close ok payload should be unit/null in current bridge"
        );
        serde_json::json!({
            "result": "ok",
        })
    }
    fn normalize_tcp_listener_close_result(payload: *mut c_void) -> Value {
        assert!(
            payload.is_null(),
            "tcp listener close ok payload should be unit/null in current bridge"
        );
        serde_json::json!({
            "result": "ok",
        })
    }
    #[test]
    fn net_bridge_practical_udp_send_audit_matches_current_oracle() {
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.capability_checks().len();

        let listener = StdUdpSocket::bind("127.0.0.1:19000").expect("bind canonical udp loopback");
        listener
            .set_read_timeout(Some(Duration::from_secs(2)))
            .expect("udp read timeout");
        let receiver = thread::spawn(move || {
            let mut buffer = [0_u8; 32];
            let (size, peer) = listener.recv_from(&mut buffer).expect("recv canonical udp");
            (buffer[..size].to_vec(), peer)
        });

        let bind_url = crate::Url_u002Eparse(RuntimeAbiString {
            data: "udp://0.0.0.0:0/".as_ptr() as *const i8,
            length: "udp://0.0.0.0:0/".len() as i64,
        });
        let bind_url = decode_ok_payload(bind_url);
        let socket = crate::Udp_u002Ebind(bind_url);
        let socket = decode_ok_payload(socket);
        let result = crate::Udp_u002Esend_to(
            socket,
            boxed_string_value("ping"),
            super::build_socket_addr_record("127.0.0.1", 19000),
        );
        let sent = unsafe { reml_unbox_i64(decode_ok_payload(result)) };
        assert_eq!(sent, 4);

        let (received, _) = receiver.join().expect("join canonical udp receiver");
        assert_eq!(received, b"ping");

        let events = registry.capability_checks();
        let normalized: Vec<Value> = events[baseline..]
            .iter()
            .filter(|event| matches!(event.event_kind(), Some("net.udp.send")))
            .map(normalize_audit_event)
            .collect();
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/expected/practical/std_net/udp_send/canonical.audit.jsonl");
        let expected = read_json_lines(&expected_path);
        assert_eq!(
            normalized_timing_oracle(Value::Array(normalized)),
            normalized_timing_oracle(Value::Array(expected)),
            "std_net/udp_send practical oracle drifted"
        );
        assert!(
            !events[baseline..]
                .iter()
                .any(|event| event.event_kind() == Some("net.audit.missing_metadata")),
            "success path must not emit net.audit.missing_metadata"
        );
    }
    #[test]
    fn udp_foreign_owner_and_datagram_nested_values_survive_outer_results() {
        let registry_baseline = crate::net_url_abi::url_registry_len();
        let probe = StdUdpSocket::bind("127.0.0.1:0").expect("reserve udp lifecycle port");
        let port = probe.local_addr().expect("udp lifecycle addr").port();
        drop(probe);

        let url_text = format!("udp://127.0.0.1:{port}/");
        let url_result = crate::Url_u002Eparse(RuntimeAbiString {
            data: url_text.as_ptr().cast(),
            length: url_text.len() as i64,
        });
        let url_owner = decode_ok_payload(url_result);
        let bind_result = crate::Udp_u002Ebind(url_owner);
        let socket_owner = decode_ok_payload(bind_result);
        assert_eq!(
            unsafe { crate::reml_get_type_tag(socket_owner) },
            crate::REML_TAG_FOREIGN_OWNER
        );
        unsafe {
            crate::inc_ref(socket_owner);
            crate::dec_ref(bind_result);
            crate::dec_ref(url_result);
        }
        assert_eq!(crate::net_url_abi::url_registry_len(), registry_baseline);
        assert!(unsafe { super::udp_socket_handle_from_value(socket_owner) }.is_some());

        let sender = StdUdpSocket::bind("127.0.0.1:0").expect("bind udp lifecycle sender");
        let sender_port = sender.local_addr().expect("udp sender addr").port();
        sender
            .send_to(b"pong", ("127.0.0.1", port))
            .expect("send udp lifecycle payload");
        let recv_result = crate::Udp_u002Erecv_from(socket_owner);
        let datagram = decode_ok_payload(recv_result);
        let bytes = crate::net_field_ptr(datagram, 0);
        let peer = crate::net_field_ptr(datagram, 1);
        unsafe {
            crate::inc_ref(bytes);
            crate::inc_ref(peer);
            crate::dec_ref(recv_result);
        }
        assert_eq!(
            unsafe { crate::net_bytes_from_value(bytes) }.unwrap(),
            b"pong"
        );
        assert_eq!(
            unsafe { crate::net_string_from_value(crate::net_field_ptr(peer, 0)) }.as_deref(),
            Some("127.0.0.1")
        );
        assert_eq!(
            unsafe { crate::reml_unbox_i64(crate::net_field_ptr(peer, 1)) },
            i64::from(sender_port)
        );
        unsafe {
            crate::dec_ref(bytes);
            crate::dec_ref(peer);
            crate::dec_ref(socket_owner);
        }

        let rebound = StdUdpSocket::bind(("127.0.0.1", port));
        assert!(rebound.is_ok(), "last owner drop must close the UDP socket");
    }
    #[test]
    fn udp_send_borrows_inputs_and_explicit_close_is_idempotent_with_owner_drop() {
        let probe = StdUdpSocket::bind("127.0.0.1:0").expect("reserve udp close port");
        let bind_port = probe.local_addr().expect("udp close addr").port();
        drop(probe);
        let receiver = StdUdpSocket::bind("127.0.0.1:0").expect("bind udp close receiver");
        receiver
            .set_read_timeout(Some(Duration::from_secs(2)))
            .expect("udp close receiver timeout");
        let receiver_port = receiver.local_addr().expect("udp receiver addr").port();

        let url_text = format!("udp://127.0.0.1:{bind_port}/");
        let url_result = crate::Url_u002Eparse(RuntimeAbiString {
            data: url_text.as_ptr().cast(),
            length: url_text.len() as i64,
        });
        let bind_result = crate::Udp_u002Ebind(decode_ok_payload(url_result));
        let socket_owner = decode_ok_payload(bind_result);
        unsafe { crate::inc_ref(socket_owner) };
        unsafe {
            crate::dec_ref(bind_result);
            crate::dec_ref(url_result);
        }

        let bytes = boxed_string_value("ping");
        let peer = super::build_socket_addr_record("127.0.0.1", i64::from(receiver_port));
        let send_result = crate::Udp_u002Esend_to(socket_owner, bytes, peer);
        assert_eq!(
            unsafe { crate::reml_unbox_i64(decode_ok_payload(send_result)) },
            4
        );
        unsafe { crate::dec_ref(send_result) };
        let mut received = [0_u8; 4];
        receiver
            .recv_from(&mut received)
            .expect("receive udp borrowed payload");
        assert_eq!(&received, b"ping");
        assert_eq!(
            unsafe { crate::net_bytes_from_value(bytes) }.unwrap(),
            b"ping"
        );
        assert_eq!(
            unsafe { crate::net_string_from_value(crate::net_field_ptr(peer, 0)) }.as_deref(),
            Some("127.0.0.1")
        );

        let close_result = crate::Udp_u002Eclose(socket_owner);
        assert!(unsafe { reml_is_ctor_Ok(close_result) });
        unsafe { crate::dec_ref(close_result) };
        let second_close = crate::Udp_u002Eclose(socket_owner);
        assert!(unsafe { reml_is_ctor_Err(second_close) });
        unsafe {
            crate::dec_ref(second_close);
            crate::dec_ref(bytes);
            crate::dec_ref(peer);
            crate::dec_ref(socket_owner);
        }
        assert!(StdUdpSocket::bind(("127.0.0.1", bind_port)).is_ok());
    }
    #[test]
    fn udp_invalid_results_are_owned_and_drop_without_double_free() {
        let results = [
            crate::Udp_u002Ebind(std::ptr::null_mut()),
            crate::Udp_u002Esend_to(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            crate::Udp_u002Erecv_from(std::ptr::null_mut()),
            crate::Udp_u002Eclose(std::ptr::null_mut()),
        ];
        for result in results {
            assert!(unsafe { reml_is_ctor_Err(result) });
            unsafe { crate::dec_ref(result) };
        }
    }
    #[test]
    fn net_bridge_udp_send_records_loopback_audit_and_delivers_payload() {
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.capability_checks().len();

        let listener = StdUdpSocket::bind("127.0.0.1:0").expect("bind udp loopback");
        listener
            .set_read_timeout(Some(Duration::from_secs(2)))
            .expect("udp read timeout");
        let port = listener.local_addr().expect("udp addr").port();
        let receiver = thread::spawn(move || {
            let mut buffer = [0_u8; 32];
            let (size, peer) = listener.recv_from(&mut buffer).expect("recv udp");
            (buffer[..size].to_vec(), peer)
        });

        let bind_url = crate::Url_u002Eparse(RuntimeAbiString {
            data: "udp://0.0.0.0:0/".as_ptr() as *const i8,
            length: "udp://0.0.0.0:0/".len() as i64,
        });
        let bind_url = decode_ok_payload(bind_url);
        let socket = crate::Udp_u002Ebind(bind_url);
        let socket = decode_ok_payload(socket);
        let result = crate::Udp_u002Esend_to(
            socket,
            boxed_string_value("ping"),
            super::build_socket_addr_record("127.0.0.1", port as i64),
        );
        let sent = unsafe { reml_unbox_i64(decode_ok_payload(result)) };
        assert_eq!(sent, 4);

        let (received, _) = receiver.join().expect("udp thread");
        assert_eq!(received, b"ping");

        let events = registry.capability_checks();
        let new_events: Vec<_> = events[baseline..]
            .iter()
            .filter(|event| event.event_kind() == Some("net.udp.send"))
            .collect();
        assert_eq!(new_events.len(), 1);
        assert_eq!(new_events[0].event_kind(), Some("net.udp.send"));
        assert_eq!(
            new_events[0].envelope.metadata.get("net.peer"),
            Some(&Value::String(format!("127.0.0.1:{port}")))
        );
        assert_eq!(
            new_events[0].envelope.metadata.get("net.request_bytes"),
            Some(&Value::from(4))
        );
    }
    #[test]
    fn net_bridge_practical_udp_recv_audit_matches_current_oracle() {
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.capability_checks().len();

        let bind_url = crate::Url_u002Eparse(RuntimeAbiString {
            data: "udp://127.0.0.1:19001/".as_ptr() as *const i8,
            length: "udp://127.0.0.1:19001/".len() as i64,
        });
        let bind_url = decode_ok_payload(bind_url);
        let socket = crate::Udp_u002Ebind(bind_url);
        let socket = decode_ok_payload(socket);

        let sender = thread::spawn(move || {
            let sender = StdUdpSocket::bind("127.0.0.1:19002").expect("bind canonical udp sender");
            sender
                .send_to(b"pong", "127.0.0.1:19001")
                .expect("send canonical udp payload");
        });

        let result = crate::Udp_u002Erecv_from(socket);
        let payload = decode_ok_payload(result);
        let normalized_result = normalize_udp_recv_result(payload);
        assert_eq!(
            normalized_result.get("bytes_len"),
            Some(&Value::from(4)),
            "udp recv should return datagram bytes"
        );

        sender.join().expect("join canonical udp sender");

        let events = registry.capability_checks();
        let normalized: Vec<Value> = events[baseline..]
            .iter()
            .filter(|event| matches!(event.event_kind(), Some("net.udp.receive")))
            .map(normalize_audit_event)
            .collect();
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/expected/practical/std_net/udp_recv/canonical.audit.jsonl");
        let expected = read_json_lines(&expected_path);
        assert_eq!(
            normalized_timing_oracle(Value::Array(normalized)),
            normalized_timing_oracle(Value::Array(expected)),
            "std_net/udp_recv practical oracle drifted"
        );
        assert!(
            !events[baseline..]
                .iter()
                .any(|event| event.event_kind() == Some("net.audit.missing_metadata")),
            "success path must not emit net.audit.missing_metadata"
        );
    }
    #[test]
    fn net_bridge_udp_recv_records_loopback_audit_and_returns_datagram() {
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.capability_checks().len();

        let listener = StdUdpSocket::bind("127.0.0.1:19012").expect("bind udp sender loopback");
        let bind_url_text = "udp://127.0.0.1:19011/".to_string();
        let bind_url = crate::Url_u002Eparse(RuntimeAbiString {
            data: bind_url_text.as_ptr() as *const i8,
            length: bind_url_text.len() as i64,
        });
        let bind_url = decode_ok_payload(bind_url);
        let socket = crate::Udp_u002Ebind(bind_url);
        let socket = decode_ok_payload(socket);

        let sender = thread::spawn(move || {
            listener
                .send_to(b"pong", "127.0.0.1:19011")
                .expect("send udp payload");
        });

        let result = crate::Udp_u002Erecv_from(socket);
        let payload = decode_ok_payload(result);
        let normalized = normalize_udp_recv_result(payload);
        sender.join().expect("join udp sender");

        assert_eq!(normalized.get("bytes_len"), Some(&Value::from(4)));
        assert_eq!(
            normalized.get("peer.host"),
            Some(&Value::String("127.0.0.1".into()))
        );
        assert_eq!(normalized.get("peer.port"), Some(&Value::from(19012)));

        let events = registry.capability_checks();
        let normalized_events: Vec<Value> = events[baseline..]
            .iter()
            .filter(|event| event.event_kind() == Some("net.udp.receive"))
            .map(normalize_audit_event)
            .collect();
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/current/std-canonical-net-udp-recv.audit.json",
        );
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            normalized_timing_oracle(Value::Array(normalized_events)),
            normalized_timing_oracle(expected),
            "udp recv success oracle drifted"
        );
    }
    #[test]
    fn net_bridge_udp_recv_invalid_socket_matches_failure_oracle() {
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.capability_checks().len();

        let result = crate::Udp_u002Erecv_from(std::ptr::null_mut());
        let payload = decode_err_payload(result);
        let normalized = normalize_net_error(payload);
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/failure/current/udp-recv-invalid-socket.error.json",
        );
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            normalized, expected,
            "udp recv invalid socket oracle drifted"
        );
        let events = registry.capability_checks();
        assert!(
            !events[baseline..]
                .iter()
                .any(|event| event.event_kind() == Some("net.udp.receive")),
            "udp recv invalid socket must not emit success audit events"
        );
    }
    #[test]
    fn net_bridge_udp_close_success_matches_current_oracle() {
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.capability_checks().len();

        let bind_url_text = "udp://127.0.0.1:19003/".to_string();
        let bind_url = crate::Url_u002Eparse(RuntimeAbiString {
            data: bind_url_text.as_ptr() as *const i8,
            length: bind_url_text.len() as i64,
        });
        let bind_url = decode_ok_payload(bind_url);
        let socket = crate::Udp_u002Ebind(bind_url);
        let socket = decode_ok_payload(socket);

        let result = crate::Udp_u002Eclose(socket);
        let payload = decode_ok_payload(result);
        let normalized = normalize_udp_close_result(payload);

        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/expected/runtime_smoke/net/current/udp-close-success.result.json");
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(normalized, expected, "udp close success oracle drifted");

        let events = registry.capability_checks();
        let new_events: Vec<_> = events[baseline..]
            .iter()
            .filter_map(|event| event.event_kind())
            .filter(|kind| *kind == "net.udp.send" || *kind == "net.udp.receive")
            .collect();
        assert!(
            new_events.is_empty(),
            "udp close should not add send/receive audit events"
        );
    }
    #[test]
    fn net_bridge_udp_close_invalid_socket_matches_failure_oracle() {
        let result = crate::Udp_u002Eclose(std::ptr::null_mut());
        let payload = decode_err_payload(result);
        let normalized = normalize_net_error(payload);
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/failure/current/udp-close-invalid-socket.error.json",
        );
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            normalized, expected,
            "udp close invalid socket oracle drifted"
        );
    }
    #[test]
    fn net_bridge_udp_close_double_close_normalizes_to_invalid_socket() {
        let bind_url_text = "udp://127.0.0.1:19004/".to_string();
        let bind_url = crate::Url_u002Eparse(RuntimeAbiString {
            data: bind_url_text.as_ptr() as *const i8,
            length: bind_url_text.len() as i64,
        });
        let bind_url = decode_ok_payload(bind_url);
        let socket = crate::Udp_u002Ebind(bind_url);
        let socket = decode_ok_payload(socket);

        let first = crate::Udp_u002Eclose(socket);
        let _ = decode_ok_payload(first);
        let second = crate::Udp_u002Eclose(socket);
        let payload = decode_err_payload(second);
        let normalized = normalize_net_error(payload);

        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/failure/current/udp-close-invalid-socket.error.json",
        );
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            normalized, expected,
            "udp close double-close oracle drifted"
        );
    }
    #[test]
    fn net_bridge_udp_bind_invalid_address_matches_failure_oracle() {
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.capability_checks().len();

        let invalid = crate::Url_u002Eparse(RuntimeAbiString {
            data: "udp://0.0.0.0:70000/".as_ptr() as *const i8,
            length: "udp://0.0.0.0:70000/".len() as i64,
        });
        let normalized = normalize_url_error(decode_err_payload(invalid));
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/failure/current/udp-bind-invalid-address.error.json",
        );
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            normalized, expected,
            "udp bind invalid address oracle drifted"
        );

        let events = registry.capability_checks();
        assert!(
            events[baseline..].is_empty(),
            "udp bind invalid address must not emit audit events"
        );
        assert!(
            !events[baseline..]
                .iter()
                .any(|event| event.event_kind() == Some("net.audit.missing_metadata")),
            "failure path must not emit net.audit.missing_metadata"
        );
    }
    #[test]
    fn net_bridge_tcp_connect_records_success_oracle() {
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.capability_checks().len();

        let listener = TcpListener::bind("127.0.0.1:20001").expect("bind tcp loopback");
        let server = thread::spawn(move || {
            let (_stream, _peer) = listener.accept().expect("accept tcp loopback");
        });

        let url_text = "http://127.0.0.1:20001/".to_string();
        let url = crate::Url_u002Eparse(RuntimeAbiString {
            data: url_text.as_ptr() as *const i8,
            length: url_text.len() as i64,
        });
        let url = decode_ok_payload(url);
        let result = crate::Tcp_u002Econnect(url);
        let payload = decode_ok_payload(result);
        assert!(unsafe { super::tcp_stream_handle_from_value(payload) }.is_some());
        server.join().expect("join tcp loopback");

        let events = registry.capability_checks();
        let normalized: Vec<Value> = events[baseline..]
            .iter()
            .filter(|event| event.event_kind() == Some("net.tcp.connect"))
            .map(normalize_tcp_connect_event)
            .collect();
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/current/std-canonical-net-tcp-connect.audit.json",
        );
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            normalized_timing_oracle(Value::Array(normalized)),
            normalized_timing_oracle(expected),
            "tcp connect success oracle drifted"
        );
    }
    #[test]
    fn net_bridge_tcp_connect_refused_matches_failure_oracle() {
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.capability_checks().len();

        let url_text = format!("http://127.0.0.1:{}/", unused_loopback_port());
        let url = crate::Url_u002Eparse(RuntimeAbiString {
            data: url_text.as_ptr() as *const i8,
            length: url_text.len() as i64,
        });
        let url = decode_ok_payload(url);
        let result = crate::Tcp_u002Econnect(url);
        let payload = decode_err_payload(result);
        let normalized = normalize_net_error(payload);
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/failure/current/tcp-connect-refused.error.json",
        );
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let mut expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        expected["url"] = Value::String(url_text);
        assert_eq!(normalized, expected, "tcp connect refused oracle drifted");

        let events = registry.capability_checks();
        assert!(
            !events[baseline..]
                .iter()
                .any(|event| event.event_kind() == Some("net.tcp.connect")),
            "tcp connect failure should not emit success audit events"
        );
    }
    #[test]
    fn net_bridge_tcp_connect_invalid_scheme_returns_invalid_address() {
        let url = crate::Url_u002Eparse(RuntimeAbiString {
            data: "udp://127.0.0.1:19000/".as_ptr() as *const i8,
            length: "udp://127.0.0.1:19000/".len() as i64,
        });
        let url = decode_ok_payload(url);
        let result = crate::Tcp_u002Econnect(url);
        let payload = decode_err_payload(result);
        let normalized = normalize_net_error(payload);
        assert_eq!(
            normalized.get("kind"),
            Some(&Value::String("InvalidAddress".into()))
        );
        assert_eq!(
            normalized.get("diagnostic_key"),
            Some(&Value::String("net.address.invalid".into()))
        );
    }
    #[test]
    fn net_bridge_tcp_listen_records_success_oracle() {
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.capability_checks().len();

        let url_text = "http://127.0.0.1:20002/".to_string();
        let url = crate::Url_u002Eparse(RuntimeAbiString {
            data: url_text.as_ptr() as *const i8,
            length: url_text.len() as i64,
        });
        let url = decode_ok_payload(url);
        let result = crate::Tcp_u002Elisten(url);
        let payload = decode_ok_payload(result);
        let handle = unsafe { super::tcp_listener_handle_from_value(payload) };
        assert!(handle.is_some());
        let local_port = handle
            .and_then(|value| value.once(TcpListener::local_addr).ok())
            .map(|addr| addr.port())
            .expect("tcp listener local port");
        assert_eq!(local_port, 20002);

        let events = registry.capability_checks();
        let normalized: Vec<Value> = events[baseline..]
            .iter()
            .filter(|event| event.event_kind() == Some("net.tcp.listen"))
            .map(normalize_tcp_listen_event)
            .collect();
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/current/std-canonical-net-tcp-listen.audit.json",
        );
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            Value::Array(normalized),
            expected,
            "tcp listen success oracle drifted"
        );
        // Free the port for the bind failure test.
        unsafe { crate::dec_ref(payload) };
    }
    #[test]
    fn net_bridge_tcp_listen_bind_failed_matches_failure_oracle() {
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.capability_checks().len();

        let guard_listener = TcpListener::bind("127.0.0.1:20002").expect("bind tcp listen guard");
        let url = crate::Url_u002Eparse(RuntimeAbiString {
            data: "http://127.0.0.1:20002/".as_ptr() as *const i8,
            length: "http://127.0.0.1:20002/".len() as i64,
        });
        let url = decode_ok_payload(url);
        let result = crate::Tcp_u002Elisten(url);
        drop(guard_listener);
        let payload = decode_err_payload(result);
        let normalized = normalize_net_error(payload);
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/failure/current/tcp-listen-bind-failed.error.json",
        );
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            normalized, expected,
            "tcp listen bind failure oracle drifted"
        );

        let events = registry.capability_checks();
        assert!(
            !events[baseline..]
                .iter()
                .any(|event| event.event_kind() == Some("net.tcp.listen")),
            "tcp listen failure should not emit success audit events"
        );
    }
    #[test]
    fn net_bridge_tcp_listen_invalid_scheme_returns_invalid_address() {
        let url = crate::Url_u002Eparse(RuntimeAbiString {
            data: "udp://127.0.0.1:19000/".as_ptr() as *const i8,
            length: "udp://127.0.0.1:19000/".len() as i64,
        });
        let url = decode_ok_payload(url);
        let result = crate::Tcp_u002Elisten(url);
        let payload = decode_err_payload(result);
        let normalized = normalize_net_error(payload);
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/expected/runtime_smoke/net/failure/current/tcp-listen-invalid-address.error.json");
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            normalized, expected,
            "tcp listen invalid address oracle drifted"
        );
    }
    #[test]
    fn net_bridge_tcp_accept_success_matches_current_oracle() {
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.capability_checks().len();

        let url_text = "http://127.0.0.1:20003/".to_string();
        let url = crate::Url_u002Eparse(RuntimeAbiString {
            data: url_text.as_ptr() as *const i8,
            length: url_text.len() as i64,
        });
        let url = decode_ok_payload(url);
        let listener = crate::Tcp_u002Elisten(url);
        let listener = decode_ok_payload(listener);

        let connector = thread::spawn(|| {
            TcpStream::connect("127.0.0.1:20003").expect("connect tcp accept loopback")
        });
        let result = crate::Tcp_u002Eaccept(listener);
        if unsafe { reml_is_ctor_Err(result) } {
            let payload = decode_err_payload(result);
            panic!(
                "tcp accept success returned error: {}",
                normalize_net_error(payload)
            );
        }
        let payload = decode_ok_payload(result);
        let normalized = normalize_tcp_accept_result(payload);
        let _client = connector.join().expect("join tcp accept connector");

        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/expected/runtime_smoke/net/current/tcp-accept-success.result.json");
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            normalized.get("stream_handle"),
            expected.get("stream_handle"),
            "tcp accept stream handle oracle drifted"
        );
        assert_eq!(
            normalized.get("peer.host"),
            expected.get("peer.host"),
            "tcp accept peer host oracle drifted"
        );
        let peer_port = normalized
            .get("peer.port")
            .and_then(Value::as_i64)
            .expect("peer.port should be integer");
        assert!(peer_port > 0, "tcp accept peer port should be positive");

        let events = registry.capability_checks();
        let new_events: Vec<_> = events[baseline..]
            .iter()
            .filter(|event| event.event_kind() == Some("net.tcp.listen"))
            .collect();
        assert_eq!(
            new_events.len(),
            1,
            "tcp accept path must only reuse tcp listen audit"
        );
    }
    #[test]
    fn net_bridge_tcp_accept_invalid_listener_matches_failure_oracle() {
        let result = crate::Tcp_u002Eaccept(std::ptr::null_mut());
        let payload = decode_err_payload(result);
        let normalized = normalize_net_error(payload);
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/expected/runtime_smoke/net/failure/current/tcp-accept-invalid-listener.error.json");
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            normalized, expected,
            "tcp accept invalid listener oracle drifted"
        );
    }
    #[test]
    fn net_bridge_tcp_accept_failed_matches_failure_oracle() {
        let result = super::tcp_accept_error(&std::io::ErrorKind::WouldBlock.into());
        let payload = decode_err_payload(result);
        let normalized = normalize_net_error(payload);
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/failure/current/tcp-accept-failed.error.json",
        );
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            normalized.get("diagnostic_key"),
            expected.get("diagnostic_key"),
            "tcp accept failed diagnostic key drifted"
        );
        assert_eq!(
            normalized.get("kind"),
            expected.get("kind"),
            "tcp accept failed kind drifted"
        );
    }
    #[test]
    fn net_bridge_tcp_close_success_matches_current_oracle() {
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.capability_checks().len();

        let listener = TcpListener::bind("127.0.0.1:20006").expect("bind tcp close loopback");
        let server = thread::spawn(move || {
            let (_stream, _peer) = listener.accept().expect("accept tcp close loopback");
        });

        let url_text = "http://127.0.0.1:20006/".to_string();
        let url = crate::Url_u002Eparse(RuntimeAbiString {
            data: url_text.as_ptr() as *const i8,
            length: url_text.len() as i64,
        });
        let url = decode_ok_payload(url);
        let stream = crate::Tcp_u002Econnect(url);
        let stream = decode_ok_payload(stream);

        let result = crate::Tcp_u002Eclose(stream);
        let payload = decode_ok_payload(result);
        let normalized = normalize_tcp_close_result(payload);
        server.join().expect("join tcp close loopback");

        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/expected/runtime_smoke/net/current/tcp-close-success.result.json");
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(normalized, expected, "tcp close success oracle drifted");

        let events = registry.capability_checks();
        let new_events: Vec<_> = events[baseline..]
            .iter()
            .filter_map(|event| {
                let kind = event.event_kind()?;
                (kind == "net.tcp.connect").then_some(kind)
            })
            .collect();
        assert_eq!(new_events, vec!["net.tcp.connect"]);
    }
    #[test]
    fn net_bridge_tcp_close_invalid_stream_matches_failure_oracle() {
        let result = crate::Tcp_u002Eclose(std::ptr::null_mut());
        let payload = decode_err_payload(result);
        let normalized = normalize_net_error(payload);
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/failure/current/tcp-close-invalid-stream.error.json",
        );
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            normalized, expected,
            "tcp close invalid stream oracle drifted"
        );
    }
    #[test]
    fn tcp_data_plane_handles_partial_reads_eof_shutdown_and_close() {
        crate::capability::registry::reset_for_tests();
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind tcp data-plane loopback");
        let address = listener.local_addr().expect("tcp data-plane local addr");
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept tcp data-plane loopback");
            stream.write_all(b"pong").expect("write tcp response");
            let mut request = [0_u8; 4];
            stream.read_exact(&mut request).expect("read tcp request");
            assert_eq!(&request, b"ping");
            let _ = stream.shutdown(std::net::Shutdown::Both);
        });

        let stream = TcpStream::connect(address).expect("connect tcp data-plane loopback");
        let handle = super::make_tcp_stream_handle(stream).unwrap();

        let first = decode_ok_payload(crate::Tcp_u002Eread(handle, 2));
        assert_eq!(
            unsafe { crate::net_bytes_from_value(first) }.unwrap(),
            b"po"
        );
        let second = decode_ok_payload(crate::Tcp_u002Eread(handle, 2));
        assert_eq!(
            unsafe { crate::net_bytes_from_value(second) }.unwrap(),
            b"ng"
        );

        let request = unsafe { crate::net_box_bytes(b"ping") };
        let written = decode_ok_payload(crate::Tcp_u002Ewrite(handle, request));
        assert_eq!(unsafe { reml_unbox_i64(written) }, 4);

        let write_mode = unsafe { reml_adt_new(1, std::ptr::null_mut()) };
        let _ = decode_ok_payload(crate::Tcp_u002Eshutdown(handle, write_mode));
        let eof = decode_ok_payload(crate::Tcp_u002Eread(handle, 8));
        assert!(unsafe { crate::net_bytes_from_value(eof) }
            .unwrap()
            .is_empty());

        server.join().expect("join tcp data-plane server");
        let _ = decode_ok_payload(crate::Tcp_u002Eclose(handle));
        assert!(unsafe { reml_is_ctor_tag(crate::Tcp_u002Eread(handle, 1), RESULT_TAG_ERR) });
    }
    #[test]
    fn tcp_read_rejects_invalid_limits_before_io() {
        crate::capability::registry::reset_for_tests();
        let result = crate::Tcp_u002Eread(std::ptr::null_mut(), 0);
        let payload = decode_err_payload(result);
        let normalized = normalize_net_error(payload);
        assert_eq!(
            normalized.get("diagnostic_key").and_then(Value::as_str),
            Some("net.tcp.read_invalid_limit")
        );
        assert_eq!(
            normalized.get("kind").and_then(Value::as_str),
            Some("ProtocolViolation")
        );
    }
    #[test]
    fn net_bridge_tcp_close_double_close_normalizes_to_invalid_stream() {
        let listener = TcpListener::bind("127.0.0.1:20007").expect("bind tcp close double-close");
        let server = thread::spawn(move || {
            let (_stream, _peer) = listener
                .accept()
                .expect("accept tcp close double-close loopback");
        });

        let url_text = "http://127.0.0.1:20007/".to_string();
        let url = crate::Url_u002Eparse(RuntimeAbiString {
            data: url_text.as_ptr() as *const i8,
            length: url_text.len() as i64,
        });
        let url = decode_ok_payload(url);
        let stream = crate::Tcp_u002Econnect(url);
        let stream = decode_ok_payload(stream);

        let first = crate::Tcp_u002Eclose(stream);
        let _ = decode_ok_payload(first);
        let second = crate::Tcp_u002Eclose(stream);
        let payload = decode_err_payload(second);
        let normalized = normalize_net_error(payload);
        server.join().expect("join tcp close double-close loopback");

        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/failure/current/tcp-close-invalid-stream.error.json",
        );
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            normalized, expected,
            "tcp close double-close oracle drifted"
        );
    }
    #[test]
    fn tcp_stream_owns_foreign_handle_and_read_write_results() {
        crate::capability::registry::reset_for_tests();
        let baseline_urls = crate::net_url_abi::url_registry_len();
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind tcp owner loopback");
        let port = listener.local_addr().expect("tcp owner address").port();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept tcp owner loopback");
            stream.write_all(b"pong").expect("write tcp owner response");
            let mut request = [0_u8; 4];
            stream
                .read_exact(&mut request)
                .expect("read tcp owner request");
            assert_eq!(&request, b"ping");
            let mut eof = [0_u8; 1];
            assert_eq!(stream.read(&mut eof).expect("read owner eof"), 0);
        });

        let url_text = format!("http://127.0.0.1:{port}/");
        let url_result = crate::Url_u002Eparse(RuntimeAbiString {
            data: url_text.as_ptr() as *const i8,
            length: url_text.len() as i64,
        });
        let url = decode_ok_payload(url_result);
        let url_id =
            unsafe { crate::net_url_abi::url_id_from_boxed_value(url) }.expect("tcp owner url id");
        let connect_result = crate::Tcp_u002Econnect(url);
        let stream = decode_ok_payload(connect_result);
        assert_eq!(
            unsafe { crate::reml_get_type_tag(stream) },
            crate::REML_TAG_FOREIGN_OWNER
        );
        unsafe {
            crate::inc_ref(stream);
            crate::dec_ref(connect_result);
            crate::dec_ref(url_result);
        }
        assert!(unsafe { super::tcp_stream_handle_from_value(stream) }.is_some());
        assert!(!crate::net_url_abi::url_registry_contains(url_id));
        assert_eq!(crate::net_url_abi::url_registry_len(), baseline_urls);

        let read_result = crate::Tcp_u002Eread(stream, 4);
        let response = decode_ok_payload(read_result);
        unsafe {
            crate::inc_ref(response);
            crate::dec_ref(read_result);
        }
        assert_eq!(
            unsafe { crate::net_bytes_from_value(response) }.unwrap(),
            b"pong"
        );

        let request = unsafe { crate::net_box_bytes(b"ping") };
        let write_result = crate::Tcp_u002Ewrite(stream, request);
        let written = decode_ok_payload(write_result);
        assert_eq!(unsafe { reml_unbox_i64(written) }, 4);
        unsafe { crate::dec_ref(write_result) };
        assert_eq!(
            unsafe { crate::net_bytes_from_value(request) }.unwrap(),
            b"ping"
        );

        unsafe {
            crate::dec_ref(request);
            crate::dec_ref(response);
            crate::dec_ref(stream);
        }
        server.join().expect("join tcp owner server");
    }
    #[test]
    fn tcp_shutdown_close_and_drop_release_the_stream_once() {
        crate::capability::registry::reset_for_tests();
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind tcp close owner loopback");
        let port = listener
            .local_addr()
            .expect("tcp close owner address")
            .port();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept tcp close owner loopback");
            let mut eof = [0_u8; 1];
            assert_eq!(stream.read(&mut eof).expect("read close eof"), 0);
        });

        let url_text = format!("http://127.0.0.1:{port}/");
        let url_result = crate::Url_u002Eparse(RuntimeAbiString {
            data: url_text.as_ptr() as *const i8,
            length: url_text.len() as i64,
        });
        let connect_result = crate::Tcp_u002Econnect(decode_ok_payload(url_result));
        let stream = decode_ok_payload(connect_result);
        let write_mode = unsafe { reml_adt_new(1, std::ptr::null_mut()) };
        let shutdown_result = crate::Tcp_u002Eshutdown(stream, write_mode);
        assert!(decode_ok_payload(shutdown_result).is_null());
        let close_result = crate::Tcp_u002Eclose(stream);
        assert!(decode_ok_payload(close_result).is_null());
        let second_close = crate::Tcp_u002Eclose(stream);
        assert!(unsafe { reml_is_ctor_tag(second_close, RESULT_TAG_ERR) });
        unsafe {
            crate::dec_ref(second_close);
            crate::dec_ref(close_result);
            crate::dec_ref(shutdown_result);
            crate::dec_ref(write_mode);
            crate::dec_ref(connect_result);
            crate::dec_ref(url_result);
        }
        server.join().expect("join tcp close owner server");
    }
    #[test]
    fn tcp_stream_error_results_are_owned_and_safe_to_drop() {
        crate::capability::registry::reset_for_tests();
        let invalid_bytes = unsafe { crate::net_box_string("not-bytes") };
        let invalid_mode = unsafe { reml_adt_new(99, std::ptr::null_mut()) };
        let results = [
            crate::Tcp_u002Econnect(std::ptr::null_mut()),
            crate::Tcp_u002Eread(std::ptr::null_mut(), 1),
            crate::Tcp_u002Ewrite(std::ptr::null_mut(), invalid_bytes),
            crate::Tcp_u002Eshutdown(std::ptr::null_mut(), invalid_mode),
            crate::Tcp_u002Eclose(std::ptr::null_mut()),
        ];
        for result in results {
            assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
            unsafe { crate::dec_ref(result) };
        }
        unsafe {
            crate::dec_ref(invalid_mode);
            crate::dec_ref(invalid_bytes);
        }
    }
    #[test]
    fn net_bridge_tcp_listener_close_success_matches_current_oracle() {
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.capability_checks().len();

        let url_text = "http://127.0.0.1:20005/".to_string();
        let url = crate::Url_u002Eparse(RuntimeAbiString {
            data: url_text.as_ptr() as *const i8,
            length: url_text.len() as i64,
        });
        let url = decode_ok_payload(url);
        let listener = crate::Tcp_u002Elisten(url);
        let listener = decode_ok_payload(listener);

        let result = crate::TcpListener_u002Eclose(listener);
        let payload = decode_ok_payload(result);
        let normalized = normalize_tcp_listener_close_result(payload);

        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/current/tcp-listener-close-success.result.json",
        );
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            normalized, expected,
            "tcp listener close success oracle drifted"
        );

        let events = registry.capability_checks();
        let new_events: Vec<_> = events[baseline..]
            .iter()
            .filter_map(|event| {
                let kind = event.event_kind()?;
                (kind == "net.tcp.listen").then_some(kind)
            })
            .collect();
        assert_eq!(new_events, vec!["net.tcp.listen"]);
    }
    #[test]
    fn net_bridge_tcp_listener_close_invalid_listener_matches_failure_oracle() {
        let result = crate::TcpListener_u002Eclose(std::ptr::null_mut());
        let payload = decode_err_payload(result);
        let normalized = normalize_net_error(payload);
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/failure/current/tcp-listener-close-invalid-listener.error.json",
        );
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            normalized, expected,
            "tcp listener close invalid listener oracle drifted"
        );
    }
    #[test]
    fn net_bridge_tcp_listener_close_double_close_normalizes_to_invalid_listener() {
        let url_text = "http://127.0.0.1:20008/".to_string();
        let url = crate::Url_u002Eparse(RuntimeAbiString {
            data: url_text.as_ptr() as *const i8,
            length: url_text.len() as i64,
        });
        let url = decode_ok_payload(url);
        let listener = crate::Tcp_u002Elisten(url);
        let listener = decode_ok_payload(listener);

        let first = crate::TcpListener_u002Eclose(listener);
        let _ = decode_ok_payload(first);
        let second = crate::TcpListener_u002Eclose(listener);
        let payload = decode_err_payload(second);
        let normalized = normalize_net_error(payload);

        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/failure/current/tcp-listener-close-invalid-listener.error.json",
        );
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            normalized, expected,
            "tcp listener close double-close oracle drifted"
        );
    }
    #[test]
    fn dropping_the_last_tcp_listener_owner_releases_the_port() {
        crate::capability::registry::reset_for_tests();
        let reservation = TcpListener::bind("127.0.0.1:0").expect("reserve tcp listener port");
        let address = reservation.local_addr().expect("reserved listener address");
        drop(reservation);

        let url_text = format!("http://{address}/");
        let url_result = crate::Url_u002Eparse(RuntimeAbiString {
            data: url_text.as_ptr() as *const i8,
            length: url_text.len() as i64,
        });
        let listen_result = crate::Tcp_u002Elisten(decode_ok_payload(url_result));
        let listener = decode_ok_payload(listen_result);
        assert_eq!(
            unsafe { crate::reml_get_type_tag(listener) },
            crate::REML_TAG_FOREIGN_OWNER
        );
        unsafe {
            crate::inc_ref(listener);
            crate::dec_ref(listen_result);
            crate::dec_ref(url_result);
        }
        assert!(unsafe { super::tcp_listener_handle_from_value(listener) }.is_some());

        unsafe { crate::dec_ref(listener) };
        let rebound = TcpListener::bind(address).expect("listener last-drop must release port");
        drop(rebound);
    }
    #[test]
    fn tcp_accept_tuple_retains_nested_owner_after_result_drop() {
        crate::capability::registry::reset_for_tests();
        let native_listener = TcpListener::bind("127.0.0.1:0").expect("bind accept owner loopback");
        let address = native_listener.local_addr().expect("accept owner address");
        let listener = super::make_tcp_listener_handle(native_listener).unwrap();
        let connector = thread::spawn(move || {
            let mut client = TcpStream::connect(address).expect("connect accept owner loopback");
            let mut eof = [0_u8; 1];
            assert_eq!(client.read(&mut eof).expect("read accepted owner eof"), 0);
        });

        let accept_result = crate::Tcp_u002Eaccept(listener);
        let accepted = decode_ok_payload(accept_result);
        let stream = unsafe { crate::reml_tuple_get(accepted, 0) };
        let peer = unsafe { crate::reml_tuple_get(accepted, 1) };
        unsafe {
            crate::inc_ref(stream);
            crate::inc_ref(peer);
            crate::dec_ref(accept_result);
        }
        assert!(unsafe { super::tcp_stream_handle_from_value(stream) }.is_some());
        assert!(
            !unsafe { crate::net_string_from_value(crate::net_field_ptr(peer, 0)) }
                .expect("accepted peer host")
                .is_empty()
        );
        assert!(unsafe { reml_unbox_i64(crate::net_field_ptr(peer, 1)) } > 0);

        unsafe {
            crate::dec_ref(peer);
            crate::dec_ref(stream);
            crate::dec_ref(listener);
        }
        connector.join().expect("join accept owner connector");
    }
    #[test]
    fn tcp_listener_close_and_error_results_can_be_dropped_once() {
        crate::capability::registry::reset_for_tests();
        let native_listener = TcpListener::bind("127.0.0.1:0").expect("bind listener close owner");
        let address = native_listener
            .local_addr()
            .expect("listener close owner address");
        let listener = super::make_tcp_listener_handle(native_listener).unwrap();

        let first = crate::TcpListener_u002Eclose(listener);
        assert!(decode_ok_payload(first).is_null());
        let second = crate::TcpListener_u002Eclose(listener);
        assert!(unsafe { reml_is_ctor_tag(second, RESULT_TAG_ERR) });
        let accept_after_close = crate::Tcp_u002Eaccept(listener);
        assert!(unsafe { reml_is_ctor_tag(accept_after_close, RESULT_TAG_ERR) });
        let invalid_accept = crate::Tcp_u002Eaccept(std::ptr::null_mut());
        let invalid_close = crate::TcpListener_u002Eclose(std::ptr::null_mut());
        for result in [
            first,
            second,
            accept_after_close,
            invalid_accept,
            invalid_close,
        ] {
            unsafe { crate::dec_ref(result) };
        }
        unsafe { crate::dec_ref(listener) };

        let rebound =
            TcpListener::bind(address).expect("explicit listener close must release port");
        drop(rebound);
    }
    #[test]
    fn net_bridge_udp_missing_metadata_warning_matches_current_oracle() {
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.capability_checks().len();

        let mut envelope = crate::audit::AuditEnvelope::new();
        crate::audit::insert_net_udp_audit_metadata(
            &mut envelope,
            &crate::audit::NetUdpAuditInfo {
                event: crate::audit::NetUdpAuditEvent::Send,
                peer: Some("127.0.0.1:19000"),
                request_bytes: Some(4),
                response_bytes: None,
                elapsed_ms: Some(0),
            },
        );
        envelope.metadata.remove("net.peer");
        let warning =
            crate::audit::build_net_missing_metadata_warning(&envelope, "std.net.socket.udp")
                .expect("udp warning should exist");

        let _ = crate::net_audit_abi::record_net_audit_event(envelope, "net.udp.send");
        let _ = crate::net_audit_abi::record_net_audit_event(warning, "net.udp.send");

        let events = registry.capability_checks();
        let new_events = &events[baseline..];
        assert_eq!(new_events.len(), 2);
        assert_eq!(new_events[0].event_kind(), Some("net.udp.send"));
        assert_eq!(
            new_events[1].event_kind(),
            Some("net.audit.missing_metadata")
        );
        let normalized = normalize_warning_event(&new_events[1]);
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/warning/current/udp-send-missing-metadata.audit.json",
        );
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(normalized, expected, "udp warning oracle drifted");
    }
}

#[cfg(test)]
mod socket_boundary_tests {
    use super::*;

    fn assert_error(result: *mut c_void, key: &str, message: Option<&str>, kind: Option<i64>) {
        unsafe {
            assert!(crate::reml_is_ctor_tag(result, crate::RESULT_TAG_ERR));
            // The ADT payload is borrowed. Keep the outer Result alive while reading it and drop only that Result.
            let error = crate::reml_adt_payload(result);
            assert_eq!(
                net_string_from_value(net_field_ptr(error, 0)).as_deref(),
                Some(key)
            );
            if let Some(message) = message {
                assert_eq!(
                    net_string_from_value(net_field_ptr(error, 2)).as_deref(),
                    Some(message)
                );
            }
            if let Some(kind) = kind {
                assert_eq!(reml_unbox_i64(net_field_ptr(error, 1)), kind);
            }
            dec_ref(result);
        }
    }

    #[test]
    fn transferred_stream_preserves_legacy_profile_close() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let stream = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let owner = make_tcp_stream_handle(stream).unwrap();
        unsafe {
            let state = tcp_stream_handle_from_value(owner).unwrap();
            let native = state
                .transfer(|socket| socket.set_nonblocking(false))
                .unwrap();
            assert!(!state.is_open());
            assert!(matches!(
                close_profile_tcp_resource(owner),
                Some(Err(SocketError::Closed))
            ));
            assert!(state.finish_legacy_transfer());
            assert!(!state.finish_legacy_transfer());
            dec_ref(owner);
            drop(native);
        }
    }

    #[test]
    fn public_rejection_priority_keeps_limit_before_handle_and_handle_before_payload_or_mode() {
        crate::capability::registry::reset_for_tests();
        let null = std::ptr::null_mut();
        assert_error(
            Tcp_u002Eread(null, -1),
            "net.tcp.read_invalid_limit",
            Some("tcp read max_bytes must be positive"),
            Some(7),
        );
        for limit in [0, TCP_READ_MAX_BYTES as i64 + 1] {
            assert_error(
                Tcp_u002Eread(null, limit),
                "net.tcp.read_invalid_limit",
                Some("tcp read max_bytes must be between 1 and 16777216"),
                Some(7),
            );
        }
        assert_error(
            Tcp_u002Eread(null, 1),
            "net.tcp.invalid_stream",
            None,
            Some(5),
        );
        assert_error(
            Tcp_u002Ewrite(null, null),
            "net.tcp.invalid_stream",
            None,
            Some(5),
        );
        assert_error(
            Tcp_u002Eshutdown(null, null),
            "net.tcp.invalid_stream",
            None,
            Some(5),
        );
        assert_error(
            Udp_u002Esend_to(null, null, null),
            "net.address.invalid",
            Some("udp socket handle is invalid"),
            Some(5),
        );
        assert_error(
            Udp_u002Erecv_from(null),
            "net.address.invalid",
            None,
            Some(5),
        );
    }

    #[test]
    fn io_failure_classification_and_native_payload_layout_keep_current_tags() {
        use std::io::ErrorKind;
        for (kind, tag, key) in [
            (ErrorKind::ConnectionRefused, 1, "net.tcp.connect_refused"),
            (ErrorKind::TimedOut, 3, "net.tcp.timeout"),
            (ErrorKind::WouldBlock, 3, "net.tcp.timeout"),
            (ErrorKind::InvalidInput, 5, "net.address.invalid"),
            (ErrorKind::AddrNotAvailable, 5, "net.address.invalid"),
            (ErrorKind::AddrInUse, 5, "net.address.invalid"),
            (ErrorKind::Other, 8, "net.tcp.connect_failed"),
        ] {
            assert_error(
                tcp_connect_error_result(&std::io::Error::from(kind), 7),
                key,
                None,
                Some(tag),
            );
        }
        for (kind, tag, key) in [
            (
                ErrorKind::PermissionDenied,
                6,
                "net.tcp.listen_permission_denied",
            ),
            (ErrorKind::AddrInUse, 8, "net.tcp.listen_failed"),
            (ErrorKind::AddrNotAvailable, 5, "net.address.invalid"),
            (ErrorKind::InvalidInput, 5, "net.address.invalid"),
            (ErrorKind::Other, 8, "net.tcp.listen_failed"),
        ] {
            assert_error(
                tcp_listen_error_result(&std::io::Error::from(kind), 7),
                key,
                None,
                Some(tag),
            );
        }
        for (kind, tag, key) in [
            (
                ErrorKind::ConnectionReset,
                2,
                "net.tcp.read_connection_reset",
            ),
            (ErrorKind::BrokenPipe, 2, "net.tcp.read_connection_reset"),
            (ErrorKind::TimedOut, 3, "net.tcp.read_timeout"),
            (ErrorKind::WouldBlock, 3, "net.tcp.read_timeout"),
            (
                ErrorKind::PermissionDenied,
                6,
                "net.tcp.read_permission_denied",
            ),
            (ErrorKind::InvalidInput, 7, "net.tcp.read_invalid_input"),
            (ErrorKind::Other, 8, "net.tcp.read_failed"),
        ] {
            assert_error(
                tcp_io_error_result(&std::io::Error::from(kind), "read"),
                key,
                None,
                Some(tag),
            );
        }
    }
}
