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
fn profile_service_resolves_to_versioned_symbols_and_resource_releases() {
    for (path, symbol) in [
        (
            "profile.service.form.require_one",
            "reml_profile_service_http_form_require_one_v1",
        ),
        (
            reml_contracts::stdlib::v3::RESPONSE_STATUS_FROM_INT,
            "reml_profile_service_http_response_status_from_int_v1",
        ),
        (
            "profile.service.http.close",
            "reml_profile_service_http_close_v1",
        ),
        (
            "profile.service.http.form",
            "reml_profile_service_http_form_v1",
        ),
        (
            "profile.service.http.get",
            "reml_profile_service_http_get_v1",
        ),
        (
            "profile.service.http.header",
            "reml_profile_service_http_header_v1",
        ),
        (
            "profile.service.http.html",
            "reml_profile_service_http_html_v1",
        ),
        (
            "profile.service.http.input_error",
            "reml_profile_service_http_input_error_v1",
        ),
        (
            "profile.service.http.json",
            "reml_profile_service_http_json_v2",
        ),
        (
            "profile.service.http.json_body",
            "reml_profile_service_http_json_body_v1",
        ),
        (
            "profile.service.http.listen",
            "reml_profile_service_http_listen_v1",
        ),
        (
            "profile.service.http.post",
            "reml_profile_service_http_post_v1",
        ),
        (
            "profile.service.http.query",
            "reml_profile_service_http_query_v1",
        ),
        (
            "profile.service.http.read_body",
            "reml_profile_service_http_read_body_v1",
        ),
        (
            "profile.service.http.redirect",
            "reml_profile_service_http_redirect_v1",
        ),
        (
            "profile.service.http.route",
            "reml_profile_service_http_route_v1",
        ),
        (
            "profile.service.http.routes",
            "reml_profile_service_http_routes_v1",
        ),
        (
            "profile.service.http.router",
            "reml_profile_service_http_router_v1",
        ),
        (
            "profile.service.http.safe_options",
            "reml_profile_service_http_safe_options_v1",
        ),
        (
            "profile.service.http.serve",
            "reml_profile_service_http_serve_v2",
        ),
        (
            "profile.service.http.serve_at",
            "reml_profile_service_http_serve_at_v1",
        ),
        (
            "profile.service.http.text",
            "reml_profile_service_http_text_v2",
        ),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol),
            "{path}"
        );
    }
    for name in ["profile.service.Server", "profile.service.Router"] {
        let lifecycle = resolve_type_lifecycle(name).expect("service resource lifecycle");
        assert_eq!(
            lifecycle.release_symbol,
            Some("reml_profile_service_value_release_v1")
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
