//! Shared type and constructor declarations for `std.net`.

use super::*;
use crate::stdlib::*;

const URL_ERROR: &[&str] = &[
    "InvalidScheme",
    "InvalidHost",
    "InvalidPort",
    "InvalidPath",
    "InvalidQuery",
    "InvalidFragment",
    "MissingAuthority",
    "UnsupportedScheme",
    "InvalidEncoding",
];
const HTTP_METHOD: &[&str] = &["Get", "Post", "Put", "Patch", "Delete", "Head", "Options"];
const SHUTDOWN: &[&str] = &["Read", "Write", "Both"];
const HTTP_ERROR: &[&str] = &[
    "Timeout",
    "ConnectionFailed",
    "InvalidResponse",
    "RedirectLoop",
    "BodyTooLarge",
    "TlsUnavailable",
    "ProtocolViolation",
    "InvalidUrl",
];
const HTTP_REQUEST_PROGRESS: &[&str] = &["Unknown", "NotSent", "PossiblySent", "ResponseStarted"];
const NET_ERROR: &[&str] = &[
    "DnsFailure",
    "ConnectionRefused",
    "ConnectionReset",
    "Timeout",
    "NetworkUnreachable",
    "InvalidAddress",
    "PermissionDenied",
    "ProtocolViolation",
    "Unsupported",
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = Vec::new();
    surfaces.extend([
        record(
            "UrlAuthority",
            vec![
                f("user_info", option("Str"), 0),
                f("host", named("Str"), 1),
                f("port", option("Int"), 2),
            ],
        ),
        record(
            "Url",
            vec![
                f("scheme", named("Str"), 0),
                f("authority", named("UrlAuthority"), 1),
                f("path", named("Str"), 2),
                f("query", option("Str"), 3),
                f("fragment", option("Str"), 4),
            ],
        ),
        record(
            "UrlParts",
            vec![
                f("scheme", named("Str"), 0),
                f("user_info", option("Str"), 1),
                f("host", named("Str"), 2),
                f("port", option("Int"), 3),
                f("path", named("Str"), 4),
                f("query", option("Str"), 5),
                f("fragment", option("Str"), 6),
            ],
        ),
        record(
            "UrlError",
            vec![
                f("kind", named("UrlErrorKind"), 0),
                f("message", named("Str"), 1),
                f("diagnostic_key", named("Str"), 2),
            ],
        ),
        record(
            "ClientConfig",
            vec![
                f("timeout_ms", option("Int"), 0),
                f("max_redirects", named("Int"), 1),
                f("default_headers", map_str_str(), 2),
            ],
        ),
        record(
            "Request",
            vec![
                f("method", named("HttpMethod"), 0),
                f("url", named("Url"), 1),
                f("headers", map_str_str(), 2),
                f("body", named("Bytes"), 3),
            ],
        ),
        record(
            "RequestOptions",
            vec![
                f("max_body_bytes", named("UInt"), 0),
                f("max_json_depth", named("UInt"), 1),
                f("cancellation", named("Cancellation"), 2),
            ],
        ),
        record(
            "Response",
            vec![
                f("status", named("Int"), 0),
                f("headers", map_str_str(), 1),
                f("body", named("Bytes"), 2),
            ],
        ),
        record(
            "HttpError",
            vec![
                f("cause", option("NetError"), 0),
                f("diagnostic_key", named("Str"), 1),
                f("kind", named("HttpErrorKind"), 2),
                f("message", named("Str"), 3),
                f("status", option("Int"), 4),
                f("progress", named("HttpRequestProgress"), 5),
                f(
                    "response_headers",
                    TypeExpr::named("Option", vec![map_str_str()]),
                    6,
                ),
            ],
        ),
        record(
            "SocketAddress",
            vec![
                f("address", named("IpAddress"), 0),
                f("port", named("UInt"), 1),
            ],
        ),
        record(
            "ResolveOptions",
            vec![
                f("ipv4", named("Bool"), 0),
                f("ipv6", named("Bool"), 1),
                f("max_results", named("UInt"), 2),
                f("deadline", option("Deadline"), 3),
                f("cancellation", named("Cancellation"), 4),
            ],
        ),
        record(
            "Datagram",
            vec![
                f("bytes", named("Bytes"), 0),
                f("peer", named("SocketAddress"), 1),
            ],
        ),
        record(
            "ListenOptions",
            vec![
                f("backlog", named("Int"), 0),
                f("reuse_address", named("Bool"), 1),
            ],
        ),
        record(
            "ConnectOptions",
            vec![
                f("deadline", option("Deadline"), 0),
                f("cancellation", named("Cancellation"), 1),
            ],
        ),
        record(
            "UdpOptions",
            vec![
                f("reuse_address", named("Bool"), 0),
                f("broadcast", named("Bool"), 1),
            ],
        ),
        record(
            "NetError",
            vec![
                f("kind", named("NetErrorKind"), 0),
                f("message", named("Str"), 1),
                f("diagnostic_key", named("Str"), 2),
                f("retryable", named("Bool"), 3),
                f("url", option("Url"), 4),
            ],
        ),
    ]);
    surfaces.extend(
        [
            "AddressError",
            "Client",
            "IpAddress",
            "ResolveError",
            "TcpListener",
            "TcpStream",
            "UdpSocket",
        ]
        .into_iter()
        .map(opaque),
    );
    for (owner, variants) in [
        ("UrlErrorKind", URL_ERROR),
        ("HttpMethod", HTTP_METHOD),
        ("ShutdownDirection", SHUTDOWN),
        ("HttpErrorKind", HTTP_ERROR),
        ("HttpRequestProgress", HTTP_REQUEST_PROGRESS),
    ] {
        let keys = variants
            .iter()
            .map(|variant| format!("{owner}::{variant}"))
            .collect::<Vec<_>>();
        surfaces.push(sum(owner, &keys));
        surfaces.extend(keys.into_iter().map(|path| {
            let variant = path.rsplit([':', '.']).next().expect("constructor variant");
            let tag = variants
                .iter()
                .position(|candidate| candidate == &variant)
                .expect("known variant") as u32;
            constructor(owner, &path, tag)
        }));
    }
    let net_error_keys = NET_ERROR
        .iter()
        .map(|variant| format!("NetErrorKind::{variant}"))
        .collect::<Vec<_>>();
    surfaces.push(sum("NetErrorKind", &net_error_keys));
    surfaces.extend(
        NET_ERROR
            .iter()
            .enumerate()
            .map(|(tag, variant)| net_error_constructor(variant, tag as u32)),
    );
    surfaces.sort_by(|a, b| a.key.cmp(&b.key));
    let frontend = surfaces
        .iter()
        .map(|surface| FrontendSemantics {
            surface_key: surface.key.clone(),
            signature: None,
            binding: FrontendBinding::None,
            registration_phase: RegistrationPhase::StdlibType,
            depends_on: Vec::new(),
            produces: Vec::new(),
            aliases: Vec::new(),
            fingerprint_policy: FingerprintPolicy::Exact,
            source_owner:
                "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs::apply_contract_types"
                    .into(),
        })
        .collect();
    StdlibContractV3 {
        surfaces,
        frontend,
        execution: Vec::new(),
        artifact_abis: Vec::new(),
    }
}

fn base(
    category: StdlibCategory,
    path: &str,
    declaration: SurfaceDeclaration,
) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(category, path),
        canonical_path: path.into(),
        category,
        stability: Stability::Stable,
        namespace: "std.net".into(),
        catalog_family: "net".into(),
        subfamily: Some("declarations".into()),
        aliases: Vec::new(),
        declaration,
        specification_owner: "libraries/std/net/reference.md".into(),
    }
}
fn record(path: &str, fields: Vec<RecordField>) -> SurfaceCatalogEntry {
    base(
        StdlibCategory::Type,
        path,
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration: TypeDeclarationKind::Record { fields },
        }),
    )
}
fn opaque(path: &str) -> SurfaceCatalogEntry {
    base(
        StdlibCategory::Type,
        path,
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration: TypeDeclarationKind::Opaque {
                layout_owner: "runtime/src/stdlib/net".into(),
            },
        }),
    )
}
fn sum(path: &str, constructors: &[String]) -> SurfaceCatalogEntry {
    base(
        StdlibCategory::Type,
        path,
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration: TypeDeclarationKind::Sum {
                constructors: constructors
                    .iter()
                    .map(|p| SurfaceKey::from_category_path(StdlibCategory::Constructor, p))
                    .collect(),
            },
        }),
    )
}
fn constructor(owner: &str, path: &str, tag: u32) -> SurfaceCatalogEntry {
    base(
        StdlibCategory::Constructor,
        path,
        SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
            parameters: Vec::new(),
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(tag),
        }),
    )
}

fn net_error_constructor(variant: &str, tag: u32) -> SurfaceCatalogEntry {
    let path = format!("NetErrorKind::{variant}");
    constructor("NetErrorKind", &path, tag)
}
fn named(path: &str) -> TypeExpr {
    TypeExpr::Named {
        path: path.into(),
        arguments: Vec::new(),
    }
}
fn option(path: &str) -> TypeExpr {
    TypeExpr::Named {
        path: "Option".into(),
        arguments: vec![named(path)],
    }
}
fn map_str_str() -> TypeExpr {
    TypeExpr::Named {
        path: "Map".into(),
        arguments: vec![named("Str"), named("Str")],
    }
}
fn f(name: &str, ty: TypeExpr, layout_index: usize) -> RecordField {
    RecordField {
        name: name.into(),
        ty,
        layout_index,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn net_declarations_uniquely_classify_types_and_canonical_constructors() {
        let c = catalog_contract();
        validate_contract_v3(&c).unwrap();
        assert_eq!(
            c.surfaces
                .iter()
                .filter(|s| s.category == StdlibCategory::Type)
                .count(),
            29
        );
        assert_eq!(
            c.surfaces
                .iter()
                .filter(|s| s.category == StdlibCategory::Constructor)
                .count(),
            40
        );
        let net_error = c
            .surfaces
            .iter()
            .find(|surface| surface.canonical_path == "NetErrorKind")
            .expect("NetErrorKind");
        let SurfaceDeclaration::Type(TypeDeclaration {
            declaration: TypeDeclarationKind::Sum { constructors },
            ..
        }) = &net_error.declaration
        else {
            panic!("NetErrorKind must be a closed sum")
        };
        assert_eq!(constructors.len(), 9);
        let mut tags = c
            .surfaces
            .iter()
            .filter(|surface| surface.canonical_path.starts_with("NetErrorKind::"))
            .map(|surface| {
                let SurfaceDeclaration::Constructor(declaration) = &surface.declaration else {
                    panic!("NetErrorKind variant must remain a constructor")
                };
                (surface.canonical_path.as_str(), declaration.explicit_tag)
            })
            .collect::<Vec<_>>();
        tags.sort_by_key(|(_, tag)| *tag);
        assert_eq!(
            tags,
            vec![
                ("NetErrorKind::DnsFailure", Some(0)),
                ("NetErrorKind::ConnectionRefused", Some(1)),
                ("NetErrorKind::ConnectionReset", Some(2)),
                ("NetErrorKind::Timeout", Some(3)),
                ("NetErrorKind::NetworkUnreachable", Some(4)),
                ("NetErrorKind::InvalidAddress", Some(5)),
                ("NetErrorKind::PermissionDenied", Some(6)),
                ("NetErrorKind::ProtocolViolation", Some(7)),
                ("NetErrorKind::Unsupported", Some(8)),
            ]
        );
        assert!(c.surfaces.iter().all(|surface| surface.aliases.is_empty()));
    }
}
