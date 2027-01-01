//! Checked-in frontend projections of standard library contracts.

#[path = "v3/builtin.rs"]
mod v3_builtin;
#[path = "v3/cli.rs"]
mod v3_cli;
#[path = "v3/collections.rs"]
mod v3_collections;
#[path = "v3/concurrency.rs"]
mod v3_concurrency;
#[path = "v3/encode.rs"]
mod v3_encode;
#[path = "v3/errors.rs"]
mod v3_errors;
#[path = "v3/interop.rs"]
mod v3_interop;
#[path = "v3/interop-platform.rs"]
mod v3_interop_platform;
#[path = "v3/intrinsics.rs"]
mod v3_intrinsics;
#[path = "v3/io.rs"]
mod v3_io;
#[path = "v3/math.rs"]
mod v3_math;
#[path = "v3/net.rs"]
mod v3_net;
#[path = "v3/observability.rs"]
mod v3_observability;
#[path = "v3/parse.rs"]
mod v3_parse;
#[path = "v3/path.rs"]
mod v3_path;
#[path = "v3/platform.rs"]
mod v3_platform;
#[path = "v3/random-crypto-identity.rs"]
mod v3_random_crypto_identity;
#[path = "v3/system.rs"]
mod v3_system;
#[path = "v3/testing-tooling.rs"]
mod v3_testing_tooling;
#[path = "v3/text.rs"]
mod v3_text;
#[path = "v3/time.rs"]
mod v3_time;

pub(super) type V3RegistrationProjection = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);

pub(super) fn v3_registrations() -> impl Iterator<Item = V3RegistrationProjection> {
    v3_collections::REGISTRATIONS
        .iter()
        .map(|registration| {
            (
                registration.surface_key,
                registration.canonical_path,
                registration.signature_id,
                registration.binding,
                registration.phase,
            )
        })
        .chain(v3_builtin::REGISTRATIONS.iter().map(|registration| {
            (
                registration.surface_key,
                registration.canonical_path,
                registration.signature_id,
                registration.binding,
                registration.phase,
            )
        }))
        .chain(v3_math::REGISTRATIONS.iter().map(|registration| {
            (
                registration.surface_key,
                registration.canonical_path,
                registration.signature_id,
                registration.binding,
                registration.phase,
            )
        }))
        .chain(
            v3_concurrency::REGISTRATIONS
                .iter()
                .filter_map(|registration| {
                    (registration.category == "value").then_some((
                        registration.surface_key,
                        registration.canonical_path,
                        registration.signature_id,
                        registration.binding,
                        registration.phase,
                    ))
                }),
        )
        .chain(v3_net::REGISTRATIONS.iter().filter_map(|registration| {
            (registration.category == "value").then_some((
                registration.surface_key,
                registration.canonical_path,
                registration.signature_id,
                registration.binding,
                registration.phase,
            ))
        }))
        .chain(
            v3_observability::REGISTRATIONS
                .iter()
                .filter_map(|registration| {
                    (registration.category == "value").then_some((
                        registration.surface_key,
                        registration.canonical_path,
                        registration.signature_id,
                        registration.binding,
                        registration.phase,
                    ))
                }),
        )
        .chain(v3_parse::REGISTRATIONS.iter().filter_map(|registration| {
            (registration.category == "value").then_some((
                registration.surface_key,
                registration.canonical_path,
                registration.signature_id,
                registration.binding,
                registration.phase,
            ))
        }))
        .chain(v3_io::REGISTRATIONS.iter().filter_map(|registration| {
            (registration.category == "value").then_some((
                registration.surface_key,
                registration.canonical_path,
                registration.signature_id,
                registration.binding,
                registration.phase,
            ))
        }))
        .chain(v3_interop::REGISTRATIONS.iter().filter_map(|registration| {
            (registration.category == "value").then_some((
                registration.surface_key,
                registration.canonical_path,
                registration.signature_id,
                registration.binding,
                registration.phase,
            ))
        }))
        .chain(
            v3_intrinsics::REGISTRATIONS
                .iter()
                .filter_map(|registration| {
                    (registration.category == "value").then_some((
                        registration.surface_key,
                        registration.canonical_path,
                        registration.signature_id,
                        registration.binding,
                        registration.phase,
                    ))
                }),
        )
        .chain(
            v3_interop_platform::REGISTRATIONS
                .iter()
                .filter_map(|registration| {
                    (registration.category == "value").then_some((
                        registration.surface_key,
                        registration.canonical_path,
                        registration.signature_id,
                        registration.binding,
                        registration.phase,
                    ))
                }),
        )
        .chain(v3_encode::REGISTRATIONS.iter().filter_map(|registration| {
            (registration.category == "value").then_some((
                registration.surface_key,
                registration.canonical_path,
                registration.signature_id,
                registration.binding,
                registration.phase,
            ))
        }))
        .chain(v3_errors::REGISTRATIONS.iter().filter_map(|registration| {
            (registration.category == "value").then_some((
                registration.surface_key,
                registration.canonical_path,
                registration.signature_id,
                registration.binding,
                registration.phase,
            ))
        }))
        .chain(v3_path::REGISTRATIONS.iter().filter_map(|registration| {
            (registration.category == "value").then_some((
                registration.surface_key,
                registration.canonical_path,
                registration.signature_id,
                registration.binding,
                registration.phase,
            ))
        }))
        .chain(
            v3_platform::REGISTRATIONS
                .iter()
                .filter_map(|registration| {
                    (registration.category == "value").then_some((
                        registration.surface_key,
                        registration.canonical_path,
                        registration.signature_id,
                        registration.binding,
                        registration.phase,
                    ))
                }),
        )
        .chain(v3_cli::REGISTRATIONS.iter().filter_map(|registration| {
            (registration.category == "value").then_some((
                registration.surface_key,
                registration.canonical_path,
                registration.signature_id,
                registration.binding,
                registration.phase,
            ))
        }))
        .chain(v3_system::REGISTRATIONS.iter().filter_map(|registration| {
            (registration.category == "value").then_some((
                registration.surface_key,
                registration.canonical_path,
                registration.signature_id,
                registration.binding,
                registration.phase,
            ))
        }))
        .chain(
            v3_random_crypto_identity::REGISTRATIONS
                .iter()
                .filter_map(|registration| {
                    (registration.category == "value").then_some((
                        registration.surface_key,
                        registration.canonical_path,
                        registration.signature_id,
                        registration.binding,
                        registration.phase,
                    ))
                }),
        )
        .chain(v3_time::REGISTRATIONS.iter().filter_map(|registration| {
            (registration.category == "value").then_some((
                registration.surface_key,
                registration.canonical_path,
                registration.signature_id,
                registration.binding,
                registration.phase,
            ))
        }))
        .chain(
            v3_testing_tooling::REGISTRATIONS
                .iter()
                .filter_map(|registration| {
                    (registration.category == "value").then_some((
                        registration.surface_key,
                        registration.canonical_path,
                        registration.signature_id,
                        registration.binding,
                        registration.phase,
                    ))
                }),
        )
        .chain(v3_text::REGISTRATIONS.iter().filter_map(|registration| {
            (registration.category == "value").then_some((
                registration.surface_key,
                registration.canonical_path,
                registration.signature_id,
                registration.binding,
                registration.phase,
            ))
        }))
}

pub(super) fn v3_io_type_registrations(
) -> impl Iterator<Item = (&'static str, &'static [&'static str])> {
    v3_io::REGISTRATIONS
        .iter()
        .filter(|registration| registration.category == "type")
        .map(|registration| (registration.canonical_path, registration.type_parameters))
}

pub(super) fn v3_path_type_registrations(
) -> impl Iterator<Item = (&'static str, &'static [&'static str])> {
    v3_path::REGISTRATIONS
        .iter()
        .filter(|registration| registration.category == "type")
        .map(|registration| (registration.canonical_path, registration.type_parameters))
}

pub(super) fn v3_random_crypto_identity_type_registrations(
) -> impl Iterator<Item = (&'static str, &'static [&'static str])> {
    v3_random_crypto_identity::REGISTRATIONS
        .iter()
        .filter(|registration| registration.category == "type")
        .map(|registration| (registration.canonical_path, registration.type_parameters))
}
