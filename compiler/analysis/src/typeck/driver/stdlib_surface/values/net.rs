//! Registers `std.net` bindings for URLs, HTTP, and sockets, including the TCP data path.

use super::*;

pub(in super::super::super) fn apply_std_net(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let int_ty = Type::builtin(BuiltinType::Int);
    let bytes_ty = Type::builtin(BuiltinType::Bytes);
    let unit_ty = Type::builtin(BuiltinType::Unit);
    let url_ty = Type::app("Url", Vec::new());
    let request_ty = Type::app("Request", Vec::new());
    let response_ty = Type::app("Response", Vec::new());
    let client_config_ty = Type::app("ClientConfig", Vec::new());
    let client_ty = Type::app("Client", Vec::new());
    let http_error_ty = Type::app("HttpError", Vec::new());
    let tcp_listener_ty = Type::app("TcpListener", Vec::new());
    let tcp_stream_ty = Type::app("TcpStream", Vec::new());
    let shutdown_mode_ty = Type::app("ShutdownMode", Vec::new());
    let socket_addr_ty = Type::app("SocketAddr", Vec::new());
    let udp_socket_ty = Type::app("UdpSocket", Vec::new());
    let datagram_ty = Type::app("Datagram", Vec::new());
    let net_error_ty = Type::app("NetError", Vec::new());
    let result_of = |ok, err| Type::app("Result", vec![ok, err]);

    registry.register_poly(
        "std.net.http.client",
        Vec::new(),
        Type::arrow(vec![client_config_ty], client_ty.clone()),
    )?;
    registry.register_poly(
        "std.net.http.request",
        Vec::new(),
        Type::arrow(
            vec![client_ty, request_ty],
            result_of(response_ty, http_error_ty),
        ),
    )?;
    registry.register_poly(
        "std.net.socket.tcp.connect",
        Vec::new(),
        Type::arrow(
            vec![url_ty.clone()],
            result_of(tcp_stream_ty.clone(), net_error_ty.clone()),
        ),
    )?;
    registry.register_poly(
        "std.net.socket.tcp.listen",
        Vec::new(),
        Type::arrow(
            vec![url_ty.clone()],
            result_of(tcp_listener_ty.clone(), net_error_ty.clone()),
        ),
    )?;
    registry.register_poly(
        "std.net.socket.tcp.accept",
        Vec::new(),
        Type::arrow(
            vec![tcp_listener_ty.clone()],
            result_of(
                Type::app("Tuple", vec![tcp_stream_ty.clone(), socket_addr_ty.clone()]),
                net_error_ty.clone(),
            ),
        ),
    )?;
    registry.register_poly(
        "std.net.socket.tcp.read",
        Vec::new(),
        Type::arrow(
            vec![tcp_stream_ty.clone(), int_ty.clone()],
            result_of(bytes_ty.clone(), net_error_ty.clone()),
        ),
    )?;
    registry.register_poly(
        "std.net.socket.tcp.write",
        Vec::new(),
        Type::arrow(
            vec![tcp_stream_ty.clone(), bytes_ty.clone()],
            result_of(int_ty.clone(), net_error_ty.clone()),
        ),
    )?;
    registry.register_poly(
        "std.net.socket.tcp.shutdown",
        Vec::new(),
        Type::arrow(
            vec![tcp_stream_ty.clone(), shutdown_mode_ty],
            result_of(unit_ty.clone(), net_error_ty.clone()),
        ),
    )?;
    registry.register_poly(
        "std.net.socket.tcp.close",
        Vec::new(),
        Type::arrow(
            vec![tcp_stream_ty],
            result_of(unit_ty.clone(), net_error_ty.clone()),
        ),
    )?;
    registry.register_poly(
        "std.net.socket.tcp.listener.close",
        Vec::new(),
        Type::arrow(
            vec![tcp_listener_ty],
            result_of(unit_ty.clone(), net_error_ty.clone()),
        ),
    )?;
    registry.register_poly(
        "std.net.socket.udp.bind",
        Vec::new(),
        Type::arrow(
            vec![url_ty],
            result_of(udp_socket_ty.clone(), net_error_ty.clone()),
        ),
    )?;
    registry.register_poly(
        "std.net.socket.udp.send_to",
        Vec::new(),
        Type::arrow(
            vec![udp_socket_ty.clone(), bytes_ty, socket_addr_ty],
            result_of(int_ty, net_error_ty.clone()),
        ),
    )?;
    registry.register_poly(
        "std.net.socket.udp.recv_from",
        Vec::new(),
        Type::arrow(
            vec![udp_socket_ty.clone()],
            result_of(datagram_ty, net_error_ty.clone()),
        ),
    )?;
    Ok(())
}
