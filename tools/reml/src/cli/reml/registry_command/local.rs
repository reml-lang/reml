//! 隔離レジストリで公開元と移管を管理し、ロックした成果物を取得する。

use std::collections::BTreeMap;
use std::path::Path;

use super::super::{command_failed, fail, take_value};
use reml_execution::project::restore_registry_dependencies;
use reml_execution::registry::ownership::{
    self, Channel, MutationRequest, Operation, RenameRequest,
};

pub(super) fn run(action: &str, args: &[String]) -> ! {
    let (expects_target, flags, usage): (bool, &[&str], &str) = match action {
        "init" => (false, &["--policy"], "--registry-dir PATH --policy PATH"),
        "inspect" => (true, &[], "NAME --registry-dir PATH"),
        "propose-transfer" => (true, &["--to", "--new-name", "--until", "--token"],
            "NAME --registry-dir PATH --to PUBLISHER --token TOKEN [--new-name NAME --until UNIX_SECONDS]"),
        "accept-transfer" => (true, &["--token"], "ID --registry-dir PATH --token TOKEN"),
        "fetch" => (false, &["--project"], "--registry-dir PATH [--project PATH]"),
        "update-release" => (true, &["--token", "--key", "--expected-revision", "--deadline", "--operation", "--reason", "--channel"],
            "NAME@VERSION --registry-dir PATH --token TOKEN --key KEY --expected-revision N --deadline UNIX_SECONDS --operation deprecate|promote|restore|yank [--reason TEXT | --channel stable|beta|canary]"),
        "mutation-result" => (true, &["--token", "--key"],
            "NAME@VERSION --registry-dir PATH --token TOKEN --key KEY"),
        _ => unreachable!("隔離レジストリの操作"),
    };
    let mut positional = None;
    let mut options = BTreeMap::new();
    let mut index = 0;
    while index < args.len() {
        let value = args[index].as_str();
        if matches!(value, "--help" | "-h") {
            println!("usage: reml registry {action} {usage}");
            std::process::exit(0);
        }
        if value == "--registry-dir" || flags.contains(&value) {
            let parsed = take_value(args, &mut index, value).unwrap_or_else(|error| fail(error));
            if options.insert(value, parsed).is_some() {
                fail(format!("registry.option.duplicate: {value}"));
            }
        } else if !value.starts_with('-') && expects_target && positional.is_none() {
            positional = Some(value);
        } else {
            fail(format!("registry.argument.unexpected: {value}"));
        }
        index += 1;
    }
    let required = |name: &str| {
        options
            .get(name)
            .map(String::as_str)
            .unwrap_or_else(|| fail(format!("registry.option.missing: {name}")))
    };
    let target = || positional.unwrap_or_else(|| fail("registry.argument.missing".into()));
    let registry = Path::new(required("--registry-dir"));
    let result = match action {
        "init" => ownership::initialize(registry, Path::new(required("--policy")))
            .map(|()| serde_json::json!({"index": registry.join("index.json")})),
        "inspect" => ownership::inspect(registry, target()),
        "propose-transfer" => {
            let rename = match (options.get("--new-name"), options.get("--until")) {
                (None, None) => None,
                (Some(name), Some(until)) => Some(RenameRequest {
                    destination: name.clone(),
                    until_unix: until
                        .parse()
                        .unwrap_or_else(|_| fail("registry.migration.period_invalid".into())),
                }),
                _ => fail("registry.migration.options_required".into()),
            };
            ownership::propose_transfer(
                registry,
                required("--token"),
                target(),
                required("--to"),
                rename,
            )
            .map(|transfer| serde_json::json!(transfer))
        }
        "accept-transfer" => {
            let id = target()
                .parse()
                .unwrap_or_else(|_| fail("registry.transfer.id_invalid".into()));
            ownership::accept_transfer(registry, required("--token"), id)
                .map(|transfer| serde_json::json!(transfer))
        }
        "fetch" => {
            let project = options.get("--project").map_or_else(
                || std::env::current_dir().unwrap_or_else(|error| fail(error.to_string())),
                std::path::PathBuf::from,
            );
            restore_registry_dependencies(&project, registry)
                .map(|packages| serde_json::json!({"packages": packages}))
        }
        "update-release" => {
            let parse_number = |flag| required(flag).parse()
                .unwrap_or_else(|_| fail(format!("registry.mutation.number_invalid: {flag}")));
            let operation = match required("--operation") {
                "deprecate" if !options.contains_key("--channel") => Operation::Deprecate { reason: required("--reason").into() },
                "yank" if !options.contains_key("--channel") => Operation::Yank { reason: required("--reason").into() },
                "promote" if !options.contains_key("--reason") => Operation::Promote {
                    channel: match required("--channel") {
                        "stable" => Channel::Stable,
                        "beta" => Channel::Beta,
                        "canary" => Channel::Canary,
                        _ => fail("registry.mutation.channel_invalid".into()),
                    },
                },
                "restore" if !options.contains_key("--reason") && !options.contains_key("--channel") => Operation::Restore,
                _ => fail("registry.mutation.operation_invalid".into()),
            };
            ownership::mutate(registry, required("--token"), MutationRequest {
                release: target(), key: required("--key"), expected_revision: parse_number("--expected-revision"),
                deadline_unix: parse_number("--deadline"), operation,
            }).map(|receipt| serde_json::json!(receipt))
        }
        "mutation-result" => ownership::mutation_result(registry, required("--token"), target(), required("--key"))
            .map(|receipt| match receipt {
                Some(receipt) => serde_json::json!(receipt),
                None => serde_json::json!({"schema":"reml.registry-mutation-result/1", "status":"unknown", "message":"結果不明です。最新の状態を読み直してください。"}),
            }),
        _ => unreachable!("隔離レジストリの操作"),
    }
    .unwrap_or_else(|error| command_failed(error));
    println!("{result}");
    std::process::exit(0);
}
