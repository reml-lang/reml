//! レジストリの検索と依存候補の表示を同じ適合判定で行う。

use super::{command_failed, fail, registry_audit, take_value};
use reml_execution::registry::{auth, discovery, fetch_registry_index};
use semver::Version;
use std::{collections::BTreeSet, fs, path::PathBuf};

#[derive(Default)]
struct Options {
    query: Option<String>,
    index: Option<PathBuf>,
    registry_dir: Option<PathBuf>,
    registry: Option<String>,
    config: Option<PathBuf>,
    audit_log: Option<PathBuf>,
    network_capability: bool,
    capability: Option<String>,
    effect: Option<String>,
    approvals: BTreeSet<String>,
    runtime: Option<Version>,
    no_wasm: bool,
    json: bool,
}

pub(super) fn run(args: &[String], suggest: bool) -> ! {
    let command = if suggest {
        "add --suggest"
    } else {
        "registry search"
    };
    let options = parse(args, command);
    let query = options.query.as_deref().unwrap_or_default();
    let bytes = read_index(&options, query).unwrap_or_else(|error| command_failed(error));
    let runtime = options.runtime.unwrap_or_else(|| {
        Version::parse(env!("CARGO_PKG_VERSION")).expect("CARGO_PKG_VERSION は SemVer")
    });
    let environment = discovery::Environment::current(runtime, !options.no_wasm, options.approvals);
    let rows = discovery::search(
        &bytes,
        query,
        options.capability.as_deref(),
        options.effect.as_deref(),
        &environment,
        suggest,
    )
    .unwrap_or_else(|error| command_failed(error));
    if options.json {
        let result = serde_json::json!({
            "schema": "reml.registry-search/1",
            "mode": if suggest { "suggest" } else { "search" },
            "query": query,
            "environment": environment,
            "results": rows,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&result).expect("検索結果をJSONに変換")
        );
    } else {
        emit_human(&rows, suggest);
    }
    std::process::exit(0)
}

fn parse(args: &[String], command: &str) -> Options {
    let mut options = Options::default();
    let mut index = 0;
    while let Some(argument) = args.get(index) {
        let mut value =
            || take_value(args, &mut index, argument).unwrap_or_else(|error| fail(error));
        match argument.as_str() {
            "--offline-index" => options.index = Some(value().into()),
            "--registry-dir" => options.registry_dir = Some(value().into()),
            "--registry" => options.registry = Some(value()),
            "--config" => options.config = Some(value().into()),
            "--audit-log" => options.audit_log = Some(value().into()),
            "--network-capability" => options.network_capability = true,
            "--dsl-capability" => options.capability = Some(value()),
            "--effect" => options.effect = Some(value()),
            "--capability" => {
                let id = value();
                if !reml_mir::is_canonical_capability_id(&id) {
                    fail(format!("registry.search.capability_invalid: {id}"));
                }
                options.approvals.insert(id);
            }
            "--runtime-version" => {
                options.runtime = Some(Version::parse(&value()).unwrap_or_else(|error| {
                    fail(format!("registry.search.runtime_invalid: {error}"))
                }));
            }
            "--no-wasm" => options.no_wasm = true,
            "--output" => match value().as_str() {
                "human" => options.json = false,
                "json" => options.json = true,
                _ => fail("registry.search.output_unsupported".into()),
            },
            "--help" | "-h" => {
                println!("使用法 reml {command} [検索語] (--offline-index PATH | --registry-dir PATH | --registry URL --network-capability --audit-log PATH [--config PATH]) [--capability ID] [--dsl-capability ID] [--effect TAG] [--runtime-version VERSION] [--no-wasm] [--output human|json]");
                std::process::exit(0);
            }
            value if value.starts_with('-') => {
                fail(format!("registry.search.option_unknown: {value}"))
            }
            value if options.query.is_none() => options.query = Some(value.into()),
            value => fail(format!("registry.search.argument_unexpected: {value}")),
        }
        index += 1;
    }
    options
}

fn read_index(options: &Options, query: &str) -> Result<Vec<u8>, String> {
    match (&options.index, &options.registry_dir, &options.registry) {
        (Some(path), None, None) => read_file(path),
        (None, Some(path), None) => read_file(&path.join("index.json")),
        (None, None, Some(registry)) => {
            if !options.network_capability {
                return Err("registry.network.capability_required".into());
            }
            let audit = options
                .audit_log
                .as_ref()
                .ok_or("registry.audit_log.missing")?;
            let destination = auth::destination(registry, options.config.as_deref())?;
            let mut endpoint = destination.clone();
            endpoint
                .path_segments_mut()
                .map_err(|()| "registry.url.invalid")?
                .pop_if_empty()
                .extend(["v1", "search"]);
            endpoint
                .query_pairs_mut()
                .append_pair("q", query)
                .extend_pairs(options.capability.iter().map(|value| ("capability", value)))
                .extend_pairs(options.effect.iter().map(|value| ("effect", value)));
            let token = auth::credential(&destination);
            let result = fetch_registry_index(endpoint.as_str(), token.as_deref());
            registry_audit::append(
                audit,
                "search",
                destination.as_str(),
                if result.is_ok() { "received" } else { "failed" },
            );
            result
        }
        _ => Err("registry.search.source_required: 検索元を一つ指定してください".into()),
    }
}

fn read_file(path: &std::path::Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|error| format!("registry.search.index_read_failed: {error}"))
}

fn emit_human(rows: &[discovery::ResultRow], suggest: bool) {
    if rows.is_empty() {
        println!(
            "{}",
            if suggest {
                "条件に適合する候補はありません。reml registry search で判定理由を確認できます。"
            } else {
                "検索条件に一致するリリースはありません。"
            }
        );
    }
    for row in rows {
        println!(
            "{} {} · {} · {}",
            row.package.escape_debug(),
            row.version.escape_debug(),
            row.compatibility_level
                .map_or("公開区分未確認", |level| level.as_str()),
            row.status.as_str(),
        );
        for reason in row.reasons.iter().chain(&row.matches) {
            println!("  {}", reason.escape_debug());
        }
        let downloads = row
            .downloads_last_30d
            .map_or_else(|| "未確認".into(), |count| count.to_string());
        println!("  過去30日のダウンロード数 {downloads}");
    }
}
