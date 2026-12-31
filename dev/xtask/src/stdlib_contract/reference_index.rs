//! 契約データから、標準 API の索引を作る。
//!
//! 索引は契約と同じ `stdlib-contract generate` で書き出す。項目は契約の公開面と
//! パッケージの公開面をそのまま写し、独自の一覧を持たない。

use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fmt::Write as _,
    path::Path,
};

use reml_contracts::stdlib::{
    v3::{provider_contracts, StdlibContractV3, SurfaceCatalogEntry},
    Availability, Engine, Stability, StdlibCategory,
};
use serde::Serialize;

use super::{output, GeneratedOutput};

const DIRECTORY: &str = "docs/reference/stdlib-api";
const UI_SCRIPT: &str = include_str!("reference_ui.js");

/// 名前だけでは見つけにくい操作に付ける検索語。
const SEARCH_TERMS: &[(&str, &[&str])] = &[
    (
        "std.text.find",
        &["文字列検索", "部分文字列", "リテラル検索"],
    ),
    (
        "std.text.unicode.normalize",
        &["正規化", "Unicode 正規化", "NFC", "NFD", "NFKC", "NFKD"],
    ),
    (
        "std.text.unicode.find_canonical",
        &["正準等価検索", "Unicode 検索"],
    ),
    (
        "std.net.http.request",
        &["標準 HTTP", "HTTP 送信", "HTTP 前段"],
    ),
    (
        "official.net.http.send",
        &["公式 HTTP", "HTTP 送信", "HTTP 取消し"],
    ),
    ("official.net.http.get", &["公式 HTTP", "HTTP GET"]),
    ("std.testing.test", &["テスト", "基本のテスト"]),
    (
        "official.testing.snapshot.assert_snapshot",
        &["テスト スナップショット", "スナップショット", "snapshot"],
    ),
];

const RELATED: &[(&str, &[&str])] = &[
    (
        "std.text.find",
        &[
            "std.text.unicode.normalize",
            "std.text.unicode.find_canonical",
        ],
    ),
    (
        "std.net.http.request",
        &["official.net.http.send", "official.net.http.get"],
    ),
    (
        "std.testing.test",
        &["official.testing.snapshot.assert_snapshot"],
    ),
];

/// 定義元の文書のうち、章まで案内する操作。
const SECTIONS: &[(&str, &str)] = &[
    ("std.text.find", "6-検索置換ビルダー"),
    ("std.text.unicode.normalize", "8-stdtextunicode"),
    ("std.net.http.request", "6-stdnethttp"),
    ("official.net.http.send", "41-標準httpからの移行"),
];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Reference {
    schema_version: &'static str,
    generated_by: &'static str,
    counts: Counts,
    entries: Vec<Entry>,
}

#[derive(Serialize)]
struct Counts {
    /// 標準ライブラリの契約にある公開面の数。
    library: usize,
    /// 公式パッケージと実行プロファイルの公開面の数。
    packages: usize,
    total: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    canonical_name: String,
    source_path: String,
    kind: StdlibCategory,
    namespace: String,
    stability: Stability,
    availability: BTreeMap<&'static str, Availability>,
    discovery: Discovery,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Discovery {
    #[serde(skip_serializing_if = "Option::is_none")]
    definition: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    module: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    alias: Option<String>,
    #[serde(rename = "use", skip_serializing_if = "Option::is_none")]
    import: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    package: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    dependency_alias: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    keywords: Vec<&'static str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    legacy_names: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    related: Vec<&'static str>,
}

/// パッケージの名前と、公開面が属する名前空間。
type Provider = (&'static str, &'static str);

pub(super) fn reference_outputs(
    repository_root: &Path,
    library: &StdlibContractV3,
) -> Result<Vec<GeneratedOutput>, Box<dyn Error>> {
    let mut entries = contract_entries(repository_root, library, None)?;
    let library_count = entries.len();
    if library_count != library.surfaces.len() {
        return Err("索引の件数が標準ライブラリの契約と一致しません".into());
    }
    let mut known: BTreeSet<(StdlibCategory, String)> = entries
        .iter()
        .map(|entry| (entry.kind, entry.canonical_name.clone()))
        .collect();
    for (package, namespace, contract) in provider_contracts() {
        // パッケージの契約は、使う標準の型も宣言に含む。
        for entry in contract_entries(repository_root, contract, Some((package, namespace)))? {
            if known.insert((entry.kind, entry.canonical_name.clone())) {
                entries.push(entry);
            }
        }
    }
    entries.sort_by(|a, b| (&a.canonical_name, a.kind).cmp(&(&b.canonical_name, b.kind)));
    let names: BTreeSet<&str> = entries.iter().map(|e| e.canonical_name.as_str()).collect();
    for name in SEARCH_TERMS
        .iter()
        .map(|(name, _)| *name)
        .chain(
            RELATED
                .iter()
                .flat_map(|(_, related)| related.iter().copied()),
        )
        .chain(SECTIONS.iter().map(|(name, _)| *name))
    {
        if !names.contains(name) {
            return Err(format!("索引の検索語が、契約にない操作を指しています: {name}").into());
        }
    }
    let reference = Reference {
        schema_version: "reml.stdlib-api-reference/2",
        generated_by: "cargo xtask stdlib-contract generate",
        counts: Counts {
            library: library_count,
            packages: entries.len() - library_count,
            total: entries.len(),
        },
        entries,
    };
    let page =
        |name: &str, content| output(repository_root, &Path::new(DIRECTORY).join(name), content);
    Ok(vec![
        page(
            "api-reference.json",
            format!("{}\n", serde_json::to_string_pretty(&reference)?),
        ),
        page("README.md", readme(&reference)),
        page("index.html", html(&reference)?),
        page("app.js", UI_SCRIPT.to_owned()),
    ])
}

fn contract_entries(
    repository_root: &Path,
    contract: &StdlibContractV3,
    provider: Option<Provider>,
) -> Result<Vec<Entry>, Box<dyn Error>> {
    let routes: BTreeMap<_, _> = contract
        .execution
        .iter()
        .map(|entry| (&entry.surface_key, entry))
        .collect();
    contract
        .surfaces
        .iter()
        .filter(|surface| {
            provider.is_none_or(|(_, namespace)| {
                [&surface.namespace, &surface.canonical_path]
                    .iter()
                    .any(|path| within(path, namespace))
            })
        })
        .map(|surface| {
            let availability = routes
                .get(&surface.key)
                .map(|entry| availability(&entry.availability))
                .unwrap_or_default();
            Ok(Entry {
                canonical_name: surface.canonical_path.clone(),
                source_path: surface.source_path().into_owned(),
                kind: surface.category,
                namespace: surface.namespace.clone(),
                stability: surface.stability,
                availability,
                discovery: discovery(repository_root, surface, provider)?,
            })
        })
        .collect()
}

fn within(path: &str, namespace: &str) -> bool {
    path.strip_prefix(namespace)
        .is_some_and(|suffix| suffix.is_empty() || suffix.starts_with('.'))
}

fn availability(
    contract: &reml_contracts::stdlib::AvailabilityContract,
) -> BTreeMap<&'static str, Availability> {
    let mut result = BTreeMap::new();
    for row in &contract.engines {
        let key = match row.engine {
            Engine::Frontend => "frontend",
            Engine::PublicMir => "mir",
            Engine::DirectRuntime => "direct_runtime",
            Engine::FixedPipeline => "fixed_pipeline",
            Engine::LlvmAot => "llvm_aot",
            Engine::Jit => "jit",
            Engine::Interpreter => "interpreter",
            Engine::Wasm => "wasm_wasi",
        };
        result.insert(key, row.availability.status);
    }
    for row in &contract.targets {
        let key = match row.target.as_str() {
            target if target.contains("apple") || target.contains("macos") => "macos",
            target if target.contains("linux") => "linux",
            target if target.contains("windows") => "windows",
            _ => continue,
        };
        result.entry(key).or_insert(row.availability.status);
    }
    result
}

fn discovery(
    repository_root: &Path,
    surface: &SurfaceCatalogEntry,
    provider: Option<Provider>,
) -> Result<Discovery, Box<dyn Error>> {
    let name = surface.canonical_path.as_str();
    let mut result = Discovery::default();
    let document = surface
        .specification_owner
        .split(['#', ';'])
        .next()
        .unwrap_or_default();
    if document.ends_with(".md") {
        if !repository_root.join(document).is_file() {
            return Err(format!("{name} の定義元がありません: {document}").into());
        }
        let section = lookup(SECTIONS, name).map_or(String::new(), |id| format!("#{id}"));
        result.definition = Some(match document.strip_prefix("docs/reference/") {
            Some(page) => format!("../{page}{section}"),
            None => format!("../../../{document}{section}"),
        });
    }
    result.keywords = lookup(SEARCH_TERMS, name).unwrap_or_default().to_vec();
    result.related = lookup(RELATED, name).unwrap_or_default().to_vec();
    result.legacy_names = surface
        .aliases
        .iter()
        .map(|alias| alias.path.clone())
        .collect();
    let source = surface.source_path();
    let public = matches!(
        surface.stability,
        Stability::Stable | Stability::Experimental
    );
    if let (true, StdlibCategory::Value, Some((module, _))) =
        (public, surface.category, source.rsplit_once('.'))
    {
        let mut alias = import_alias(module);
        let mut path = module.to_owned();
        if let Some((package, namespace)) = provider {
            let dependency = import_alias(namespace);
            if alias == dependency {
                alias.push_str("Api");
            }
            path = format!("package({dependency}).{module}");
            result.package = Some(package);
            result.dependency_alias = Some(dependency);
        }
        result.import = Some(format!("use {path} as {alias}"));
        result.module = Some(module.to_owned());
        result.alias = Some(alias);
    }
    Ok(result)
}

fn lookup<T: Copy>(rows: &[(&str, T)], name: &str) -> Option<T> {
    rows.iter()
        .find_map(|(key, value)| (*key == name).then_some(*value))
}

fn import_alias(module: &str) -> String {
    let leaf = module.rsplit('.').next().unwrap_or(module);
    leaf.split('_')
        .flat_map(|part| {
            let mut chars = part.chars();
            chars
                .next()
                .map(|first| first.to_ascii_uppercase())
                .into_iter()
                .chain(chars)
        })
        .collect()
}

fn kind_label(kind: StdlibCategory) -> &'static str {
    match kind {
        StdlibCategory::Value => "関数・値",
        StdlibCategory::Type => "型",
        StdlibCategory::Constructor => "値の種類",
    }
}

fn readme(reference: &Reference) -> String {
    let counts = &reference.counts;
    let mut text = format!(
        "# Reml standard library API reference\n\n\
         型名・関数名から定義元を探すための索引です。契約データから `{}` が生成します。使用条件と実行環境ごとの対応範囲は、定義元の文書を参照してください。 [参照資料の目次](../README.md)\n\n\
         標準ライブラリ {} 件、公式パッケージと実行プロファイル {} 件を掲載しています。\n\n\
         機械可読版は [JSON](api-reference.json)、検索画面は [HTML](index.html) です。検索画面はファイルを直接開いて使えます。\n\n\
         「名前」はソースに書く表記です。型と値の種類は、`use` で「場所」のモジュールを導入して使います。 [標準ライブラリの概要](../../../libraries/std/stdlib-overview.md)\n\n\
         | 名前 | 種類 | 場所 |\n| --- | --- | --- |\n",
        reference.generated_by, counts.library, counts.packages,
    );
    for entry in &reference.entries {
        let _ = writeln!(
            text,
            "| `{}` | {} | `{}` |",
            entry.source_path,
            kind_label(entry.kind),
            entry.namespace
        );
    }
    text
}

fn html(reference: &Reference) -> Result<String, Box<dyn Error>> {
    let entries: Vec<_> = reference
        .entries
        .iter()
        .map(|entry| {
            serde_json::json!({
                "canonicalName": entry.canonical_name,
                "sourcePath": entry.source_path,
                "namespace": entry.namespace,
                "kind": entry.kind,
                "availability": entry.availability,
                "discovery": entry.discovery,
            })
        })
        .collect();
    // script 要素を閉じる文字列を、埋め込むデータに残さない。
    let data = serde_json::to_string(&entries)?
        .replace('&', "\\u0026")
        .replace('<', "\\u003c")
        .replace('>', "\\u003e");
    Ok(format!(
        r##"<!doctype html>
<html lang="ja"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Reml standard library API reference</title>
<style>
body{{font:15px system-ui;margin:2rem;max-width:1180px;color:#18283a}}label{{display:block;margin:0 0 .55rem}}
input{{box-sizing:border-box;width:100%;padding:.65rem}}select{{margin-left:.4rem}}
table{{border-collapse:collapse;width:100%;margin-top:1rem}}th,td{{text-align:left;vertical-align:top;border-bottom:1px solid #ddd;padding:.55rem}}
td>*{{display:block;margin:0 0 .35rem}}code{{overflow-wrap:anywhere}}a{{color:#185396}}
</style></head>
<body><h1>Reml standard library API reference</h1>
<label>検索 <input id="query" type="search" autocomplete="off"></label>
<label>対象環境 <select id="target">
<option value="llvm_aot">LLVM AOT</option><option value="wasm_wasi">WASI</option>
<option value="macos">macOS</option><option value="linux">Linux</option><option value="windows">Windows</option>
<option value="mir">MIR</option><option value="jit">JIT</option>
</select></label><p id="count" aria-live="polite"></p>
<table><thead><tr><th>推奨API</th><th>導入と依存</th><th>対応状況</th></tr></thead><tbody id="apis"></tbody></table>
<script id="api-reference-data" type="application/json">{data}</script><script src="app.js"></script>
<noscript>検索UIを使うにはJavaScriptを有効にしてください。</noscript></body></html>
"##
    ))
}
