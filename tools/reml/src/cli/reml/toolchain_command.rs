//! Owns argument values and the home resolver and dispatches the four operations.
mod arguments;
mod install;
mod prune;
mod read;
use super::fail;

pub(super) fn run(args: &[String]) -> ! {
    let arguments::Arguments {
        action,
        value,
        home,
        output,
        install:
            arguments::InstallOptions {
                manifest_source,
                public_key,
                allowed_capabilities,
            },
        cache:
            arguments::CacheOptions {
                cache_root,
                keep_latest,
                audit_log,
            },
    } = arguments::parse(args);
    let home_required = || {
        home.clone()
            .unwrap_or_else(|| fail("toolchain.home.missing".into()))
    };
    match action {
        "list" => read::list(&home_required, output),
        "install" | "update" => install::run(
            manifest_source,
            &home_required,
            public_key,
            allowed_capabilities,
            output,
        ),
        "verify" => read::verify(
            value,
            &home_required,
            public_key,
            &allowed_capabilities,
            output,
        ),
        "prune" => prune::run(cache_root, keep_latest, audit_log, output),
        _ => fail(format!("toolchain.action.unknown: {action}")),
    }
    std::process::exit(0);
}
