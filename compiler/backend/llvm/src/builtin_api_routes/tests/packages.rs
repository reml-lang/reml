//! Tests package route outputs, rejected inputs, and boundaries.
use super::*;

#[test]
fn socket_operations_resolve_versioned_symbols_and_share_their_handles() {
    for name in [
        "tcp.accept",
        "tcp.bind",
        "tcp.close",
        "tcp.close_listener",
        "tcp.connect",
        "tcp.local_address",
        "tcp.read",
        "tcp.shutdown",
        "tcp.write",
        "udp.bind",
        "udp.close",
        "udp.local_address",
        "udp.receive_from",
        "udp.send_to",
    ] {
        let path = format!("std.net.{name}");
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(&path)),
            Some(format!("reml_std_net_{}_v1", name.replace('.', "_")).as_str()),
            "{path}"
        );
    }
    for ty in ["TcpListener", "TcpStream", "UdpSocket"] {
        let lifecycle = resolve_type_lifecycle(ty).expect(ty);
        assert!(lifecycle.is_declared_shared_pointer(), "{ty}");
        assert_eq!(lifecycle.release_symbol, Some("dec_ref"), "{ty}");
    }
    assert!(generated_v3_net::ROUTES
        .iter()
        .all(|route| !route.canonical_path.starts_with("std.net.socket.")));
}

#[test]
fn http_server_operations_resolve_symbols_and_release_their_handles() {
    for name in [
        "close",
        "listen",
        "require_one",
        "route",
        "serve",
        "serve_at",
    ] {
        let path = format!("std.net.http.server.{name}");
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(&path)),
            Some(format!("reml_std_net_http_server_{name}_v1").as_str()),
            "{path}"
        );
    }
    assert_eq!(
        resolve_direct_symbol(StdApiId::from_canonical_path(
            reml_contracts::stdlib::v3::RESPONSE_STATUS_FROM_INT
        )),
        Some("reml_std_net_http_server_response_status_from_int_v1")
    );
    for name in ["Server", "Router"] {
        let lifecycle = resolve_type_lifecycle(name).expect(name);
        assert_eq!(
            lifecycle.release_symbol,
            Some("reml_std_net_http_server_value_release_v1")
        );
        assert_eq!(lifecycle.clone_strategy, "forbidden");
    }
}

#[test]
fn os_routes_are_all_direct() {
    for route in generated_v3_os::ROUTES {
        assert_eq!(route.route, "direct_native", "{}", route.canonical_path);
        assert_eq!(
            resolve_direct_symbol(StdApiId(route.id)),
            route.symbol,
            "{}",
            route.canonical_path
        );
    }
}
