//! 標準ライブラリの層を、`libraries/layers.toml` の割り当てと照合する。
//!
//! 下の層が上の層を使う宣言と参照、許可していないライブラリとクレートを拒否する。登録した例外が
//! 不要になったときも拒否するので、例外は減らす方向にだけ変わる。
use reml_contracts::stdlib::v3::StdlibContractV3;
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fmt, fs,
    path::Path,
};

mod executables;
mod native;
mod sources;
mod vendor;

pub(crate) use executables::run as check_executables;

const REGISTRY: &str = "libraries/layers.toml";

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
enum Layer {
    #[serde(rename = "base")]
    Base,
    #[serde(rename = "std.value")]
    Value,
    #[serde(rename = "std.os")]
    Os,
    #[serde(rename = "std.app")]
    App,
    #[serde(rename = "vendor")]
    Vendor,
    #[serde(rename = "package")]
    Package,
    #[serde(rename = "tool")]
    Tool,
    #[serde(rename = "removed")]
    Removed,
}

impl fmt::Display for Layer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Base => "base",
            Self::Value => "std.value",
            Self::Os => "std.os",
            Self::App => "std.app",
            Self::Vendor => "vendor",
            Self::Package => "package",
            Self::Tool => "tool",
            Self::Removed => "removed",
        })
    }
}

type Names = BTreeMap<String, Vec<String>>;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct Layers {
    builtin_names: BTreeSet<String>,
    modules: BTreeMap<String, Layer>,
    types: BTreeMap<String, Layer>,
    effects: Effects,
    /// `base` も使える C ライブラリ。キーは OS の名前。
    c_libraries: Names,
    system_libraries: Names,
    system_frameworks: Names,
    /// OS が標準で備えないライブラリと、置き場所になる `vendor` のモジュール。
    external_libraries: BTreeMap<String, String>,
    /// 外部ライブラリのヘッダーと、置き場所になる `vendor` のモジュール。
    external_headers: BTreeMap<String, String>,
    /// 自作の C ライブラリと、それを使う標準モジュール。
    native_libraries: BTreeMap<String, String>,
    /// ランタイムが使う外部のクレートと、使ってよいソースの場所。
    crates: Names,
    /// 直すきっかけごとにまとめた、使う側と使われる型またはモジュール。
    exceptions: BTreeMap<String, Names>,
}

/// 契約が使える効果の名前。`io.blocking` のような下位の名前は、最初の部分で調べる。
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct Effects {
    /// どの層でも使える。
    value: BTreeSet<String>,
    /// `std.os` より前の層では使えない。
    system: BTreeSet<String>,
}

impl Layers {
    fn read(repository: &Path) -> Result<Self, Box<dyn Error>> {
        toml::from_str(&fs::read_to_string(repository.join(REGISTRY))?)
            .map_err(|error| format!("{REGISTRY}: {error}").into())
    }

    /// 最も長く一致する割り当ての行と層を返す。
    fn assignment(&self, module: &str) -> Option<(&str, Layer)> {
        let mut prefix = module;
        loop {
            if let Some((key, layer)) = self.modules.get_key_value(prefix) {
                return Some((key, *layer));
            }
            prefix = prefix.rsplit_once('.')?.0;
        }
    }

    /// モジュールの層より型の割り当てを優先する。
    fn type_layer(&self, name: &str, module: &str) -> Option<Layer> {
        self.types
            .get(simple(name))
            .copied()
            .or_else(|| Some(self.assignment(module)?.1))
    }
}

/// 型か構成子の完全な名前から、型の名前だけを取り出す。
fn simple(name: &str) -> &str {
    let owner = name.split("::").next().unwrap_or(name);
    owner.rsplit('.').next().unwrap_or(owner)
}

/// 1つの逆向きの参照。`from` と `to` の組で例外と照合する。
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Violation {
    from: String,
    to: String,
    detail: String,
}

/// 契約の宣言か署名が使う名前。
struct Use {
    /// 宣言を持つ契約の番号。
    contract: usize,
    name: String,
    module: String,
    is_value: bool,
    names: BTreeSet<String>,
    effects: BTreeSet<String>,
}

/// 契約に現れる公開 API。
#[derive(Default)]
struct Catalog {
    /// 契約ごとの、型の完全な名前と宣言したモジュール。先頭は標準ライブラリ。
    types: Vec<BTreeMap<String, String>>,
    /// 型を除く公開 API の名前と、宣言したモジュール。
    values: BTreeMap<String, String>,
    uses: Vec<Use>,
}

impl Catalog {
    fn new(contracts: &[StdlibContractV3]) -> Result<Self, Box<dyn Error>> {
        let mut catalog = Self::default();
        for (number, contract) in contracts.iter().enumerate() {
            let (mut types, mut owners) = (BTreeMap::new(), BTreeMap::new());
            for surface in &contract.surfaces {
                let value = serde_json::to_value(surface)?;
                let is_value = value["category"] == "value";
                let (name, module) = (&surface.canonical_path, &surface.namespace);
                if value["category"] == "type" {
                    types.insert(name.clone(), module.clone());
                } else {
                    catalog.values.insert(name.clone(), module.clone());
                }
                owners.insert(&surface.key, (name, module, is_value));
                catalog.uses.push(Use {
                    contract: number,
                    name: name.clone(),
                    module: module.clone(),
                    is_value,
                    names: referenced(&value["declaration"]),
                    effects: BTreeSet::new(),
                });
            }
            for item in &contract.frontend {
                let (name, module, is_value) = owners.get(&item.surface_key).ok_or_else(|| {
                    format!("契約にない API の署名があります: {:?}", item.surface_key)
                })?;
                catalog.uses.push(Use {
                    contract: number,
                    name: (*name).clone(),
                    module: (*module).clone(),
                    is_value: *is_value,
                    names: referenced(&serde_json::to_value(&item.signature)?),
                    effects: item
                        .signature
                        .iter()
                        .flat_map(|signature| signature.effects.effects.iter().cloned())
                        .collect(),
                });
            }
            catalog.types.push(types);
        }
        Ok(catalog)
    }

    /// 同じ契約、標準ライブラリ、ほかの契約の順に型を探す。完全な名前を末尾の名前より優先する。
    fn type_module(&self, contract: usize, name: &str) -> Option<&str> {
        let own = self.types.get(contract).into_iter();
        own.chain(&self.types)
            .find_map(|types| types.get(name).or_else(|| types.get(simple(name))))
            .map(String::as_str)
    }

    fn modules(&self) -> impl Iterator<Item = &str> {
        self.types
            .iter()
            .flat_map(BTreeMap::values)
            .chain(self.values.values())
            .map(String::as_str)
    }
}

/// 型の式と型引数の制約から、名前を集める。
fn referenced(value: &Value) -> BTreeSet<String> {
    fn collect(value: &Value, names: &mut BTreeSet<String>) {
        match value {
            Value::Object(fields) => {
                if fields.get("kind").is_some_and(|kind| kind == "named") {
                    names.extend(fields["path"].as_str().map(str::to_owned));
                }
                if let Some(Value::Array(constraints)) = fields.get("constraints") {
                    names.extend(
                        constraints
                            .iter()
                            .filter_map(Value::as_str)
                            .map(|name| name.split('<').next().unwrap_or(name).to_owned()),
                    );
                }
                fields.values().for_each(|value| collect(value, names));
            }
            Value::Array(items) => items.iter().for_each(|value| collect(value, names)),
            _ => {}
        }
    }
    let mut names = BTreeSet::new();
    collect(value, &mut names);
    names
}

/// 契約の宣言を調べ、逆向きの参照と、割り当てや登録のない名前を返す。
fn declarations(layers: &Layers, catalog: &Catalog) -> (BTreeSet<Violation>, Vec<String>) {
    let (mut violations, mut problems) = (BTreeSet::new(), BTreeSet::new());
    for module in catalog.modules() {
        if layers.assignment(module).is_none() {
            problems.insert(format!("層の割り当てがないモジュールです: {module}"));
        }
    }
    for Use {
        contract,
        name,
        module,
        is_value,
        names,
        ..
    } in &catalog.uses
    {
        let own = if *is_value {
            layers.assignment(module).map(|(_, layer)| layer)
        } else {
            layers.type_layer(name, module)
        };
        let Some(own) = own else { continue };
        for used in names {
            let Some(module) = catalog.type_module(*contract, used) else {
                if !layers.builtin_names.contains(used) {
                    problems.insert(format!(
                        "{name} が使う {used} は、契約にも builtin_names にもありません"
                    ));
                }
                continue;
            };
            let Some(layer) = layers.type_layer(used, module) else {
                continue;
            };
            if own < layer {
                violations.insert(Violation {
                    from: name.clone(),
                    to: used.clone(),
                    detail: format!("宣言が {own} から {layer} を使っています"),
                });
            }
        }
    }
    (violations, problems.into_iter().collect())
}

/// 値だけを扱う層の API が持つ外部への効果と、登録のない効果の名前を集める。
fn effects(layers: &Layers, catalog: &Catalog) -> (BTreeSet<Violation>, Vec<String>) {
    let (mut violations, mut problems) = (BTreeSet::new(), BTreeSet::new());
    let mut used = BTreeSet::new();
    for item in &catalog.uses {
        for effect in &item.effects {
            let root = effect.split('.').next().unwrap_or(effect);
            used.insert(root);
            if !layers.effects.system.contains(root) {
                if !layers.effects.value.contains(root) {
                    problems.insert(format!(
                        "{} の効果 {effect} は [effects] にありません",
                        item.name
                    ));
                }
                continue;
            }
            let Some((_, layer)) = layers.assignment(&item.module) else {
                continue;
            };
            if layer < Layer::Os {
                violations.insert(Violation {
                    from: item.name.clone(),
                    to: format!("!{{{root}}}"),
                    detail: format!("宣言が {layer} で効果 {effect} を持っています"),
                });
            }
        }
    }
    let registered = layers.effects.value.iter().chain(&layers.effects.system);
    problems.extend(
        registered
            .filter(|name| !used.contains(name.as_str()))
            .map(|name| format!("[effects] の {name} を使う API がありません")),
    );
    (violations, problems.into_iter().collect())
}

/// 使われていない割り当ての行を返す。
fn unused(layers: &Layers, catalog: &Catalog, sources: &[String]) -> Vec<String> {
    let used: BTreeSet<_> = catalog
        .modules()
        .chain(sources.iter().map(String::as_str))
        .filter_map(|module| Some(layers.assignment(module)?.0))
        .collect();
    let mut problems: Vec<_> = layers
        .modules
        .keys()
        .filter(|module| !used.contains(module.as_str()))
        .map(|module| format!("[modules] の {module} に当たるモジュールがありません"))
        .collect();
    let types: BTreeSet<_> = catalog
        .types
        .iter()
        .flat_map(BTreeMap::keys)
        .map(|name| simple(name))
        .collect();
    problems.extend(
        layers
            .types
            .keys()
            .filter(|name| !types.contains(name.as_str()))
            .map(|name| format!("[types] の {name} に当たる型がありません")),
    );
    let referenced: BTreeSet<_> = catalog.uses.iter().flat_map(|item| &item.names).collect();
    problems.extend(
        layers
            .builtin_names
            .iter()
            .filter(|name| !referenced.contains(name) || catalog.type_module(0, name).is_some())
            .map(|name| format!("builtin_names の {name} は不要です")),
    );
    problems
}

/// 逆向きの参照を例外と照合し、登録のないものと、不要になった例外を返す。
fn reconcile(layers: &Layers, violations: &BTreeSet<Violation>) -> Vec<String> {
    let mut problems = Vec::new();
    let mut allowed = BTreeSet::new();
    for (group, entries) in &layers.exceptions {
        for (from, targets) in entries {
            for to in targets {
                if !allowed.insert((from.as_str(), to.as_str())) {
                    problems.push(format!("例外が重複しています: {from} -> {to}（{group}）"));
                }
            }
        }
    }
    let found: BTreeSet<_> = violations
        .iter()
        .map(|violation| (violation.from.as_str(), violation.to.as_str()))
        .collect();
    problems.extend(
        violations
            .iter()
            .filter(|item| !allowed.contains(&(item.from.as_str(), item.to.as_str())))
            .map(|item| format!("{} -> {}: {}", item.from, item.to, item.detail)),
    );
    problems.extend(
        allowed
            .difference(&found)
            .map(|(from, to)| format!("不要になった例外です。消してください: {from} -> {to}")),
    );
    problems
}

/// 標準ライブラリ、公式パッケージ、プロファイルのすべての契約。
fn contracts() -> Vec<StdlibContractV3> {
    use reml_contracts::stdlib::v3::*;
    [
        authored_contract,
        official_archive_catalog_contract,
        official_db_catalog_contract,
        official_encode_catalog_contract,
        official_locale_catalog_contract,
        official_math_catalog_contract,
        official_net_catalog_contract,
        official_observe_catalog_contract,
        official_parse_catalog_contract,
        official_testing_catalog_contract,
        official_text_catalog_contract,
        official_time_catalog_contract,
        profile_audio_catalog_contract,
        profile_host_catalog_contract,
        profile_package_catalog_contract,
        profile_platform_catalog_contract,
        profile_service_catalog_contract,
        profile_web_catalog_contract,
    ]
    .map(|build| build())
    .into()
}

pub(super) fn check(repository: &Path) -> Result<(), Box<dyn Error>> {
    let layers = Layers::read(repository)?;
    let catalog = Catalog::new(&contracts())?;
    let (mut violations, mut problems) = declarations(&layers, &catalog);
    let (found, invalid) = effects(&layers, &catalog);
    violations.extend(found);
    problems.extend(invalid);
    let modules = sources::read(repository)?;
    for module in &modules {
        let (found, invalid) = module.check(&layers, &catalog);
        violations.extend(found);
        problems.extend(invalid);
    }
    let bindings = vendor::modules(repository)?;
    let (found, invalid) = vendor::check(repository, &layers, &bindings)?;
    violations.extend(found);
    problems.extend(invalid);
    let names: Vec<_> = modules
        .into_iter()
        .map(|module| module.name)
        .chain(bindings)
        .collect();
    problems.extend(unused(&layers, &catalog, &names));
    problems.extend(reconcile(&layers, &violations));
    problems.extend(native::check(repository, &layers)?);
    if problems.is_empty() {
        return Ok(());
    }
    Err(format!(
        "標準ライブラリの層に合わない箇所が {} 件あります。割り当てと例外は {REGISTRY} にあります。\n  {}",
        problems.len(),
        problems.join("\n  ")
    )
    .into())
}

#[cfg(test)]
mod tests;
