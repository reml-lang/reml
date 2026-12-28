//! `@link` で指定した OS のライブラリと、そのうち実際に使うものの収集。

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `extern` の宣言が必要とするライブラリ。
#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MirExternLink {
    /// macOS のフレームワーク。
    Framework(String),
    /// リンカの標準の検索先にあるライブラリ。
    Library(String),
}

impl MirExternLink {
    pub fn name(&self) -> &str {
        match self {
            Self::Framework(name) | Self::Library(name) => name,
        }
    }

    /// 対象の OS（`macos`、`linux`、`windows`）のリンカに渡す引数。使えない組み合わせは `None`。
    pub fn linker_arguments(&self, os: &str) -> Option<Vec<String>> {
        match self {
            Self::Framework(name) => {
                (os == "macos").then(|| vec!["-framework".into(), name.clone()])
            }
            Self::Library(name) => Some(vec![library_argument(name, os == "windows")]),
        }
    }
}

/// ライブラリ名を、リンカの引数にする。
pub fn library_argument(name: &str, windows: bool) -> String {
    match (windows, name.ends_with(".lib")) {
        (true, true) => name.to_owned(),
        (true, false) => format!("{name}.lib"),
        (false, _) => format!("-l{name}"),
    }
}

/// リンカの引数に埋め込める名前か。オプションや複数の引数に読める名前を拒否する。
pub fn is_link_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|ch| ch.is_ascii_alphanumeric() || b"_+.-".contains(&ch))
}

/// 呼び出すか番地を取る C 関数の指定を、最初に現れた順で重複なく集める。
///
/// 使う関数と同じ `extern` のまとまりにある指定は、すべて含める。
pub fn used_extern_links(mir: &[u8]) -> Result<Vec<MirExternLink>, String> {
    // 大半の入力には指定がない。大きな MIR を読み直さずに済ませる。
    const FIELD: &[u8] = b"\"links\"";
    if !mir.windows(FIELD.len()).any(|bytes| bytes == FIELD) {
        return Ok(Vec::new());
    }
    let module: Value = serde_json::from_slice(mir).map_err(|error| error.to_string())?;
    let mut declared = BTreeMap::new();
    let externs = module["externs"].as_array().map_or(&[][..], Vec::as_slice);
    for item in externs {
        let (Some(name), Some(links)) = (item["name"].as_str(), item.get("links")) else {
            continue;
        };
        let links = Vec::<MirExternLink>::deserialize(links).map_err(|error| error.to_string())?;
        if let Some(link) = links.iter().find(|link| !is_link_name(link.name())) {
            return Err(format!("リンクする名前が不正です ({})", link.name()));
        }
        declared.insert(name, links);
    }
    if declared.is_empty() {
        return Ok(Vec::new());
    }
    let mut used = BTreeSet::new();
    for (field, value) in module.as_object().into_iter().flatten() {
        if field != "externs" {
            collect_bindings(value, &mut used);
        }
    }
    let mut links = Vec::new();
    for item in externs {
        let Some(name) = item["name"].as_str().filter(|name| used.contains(name)) else {
            continue;
        };
        for link in declared.get(name).into_iter().flatten() {
            if !links.contains(link) {
                links.push(link.clone());
            }
        }
    }
    Ok(links)
}

fn collect_bindings<'a>(value: &'a Value, used: &mut BTreeSet<&'a str>) {
    match value {
        Value::Array(items) => items.iter().for_each(|item| collect_bindings(item, used)),
        Value::Object(fields) => {
            let address = value["kind"] == "extern_address";
            used.extend(
                fields
                    .get(if address { "binding" } else { "extern_binding" })
                    .and_then(Value::as_str),
            );
            fields
                .values()
                .for_each(|field| collect_bindings(field, used));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn links(module: Value) -> Result<Vec<MirExternLink>, String> {
        used_extern_links(module.to_string().as_bytes())
    }

    #[test]
    fn only_used_functions_contribute_their_links() {
        let module = json!({
            "externs": [
                {"name": "unused", "links": [{"framework": "Metal"}]},
                {"name": "called", "links": [{"framework": "Foundation"}, {"library": "objc"}]},
                {"name": "address", "links": [{"library": "objc"}, {"library": "z"}]},
                {"name": "plain"}
            ],
            "functions": [{"exprs": [
                {"kind": {"kind": "call", "extern_binding": "called"}},
                {"kind": {"kind": "extern_address", "binding": "address"}},
                {"kind": {"kind": "call", "extern_binding": "plain"}},
                {"kind": {"kind": "literal", "value": "unused"}}
            ]}]
        });
        assert_eq!(
            links(module).unwrap(),
            [
                MirExternLink::Framework("Foundation".into()),
                MirExternLink::Library("objc".into()),
                MirExternLink::Library("z".into()),
            ]
        );
        assert_eq!(links(json!({"externs": [{"name": "plain"}]})).unwrap(), []);
    }

    #[test]
    fn each_system_has_its_own_arguments() {
        let library = MirExternLink::Library("objc".into());
        let framework = MirExternLink::Framework("Foundation".into());
        assert_eq!(library.linker_arguments("macos").unwrap(), ["-lobjc"]);
        assert_eq!(library.linker_arguments("linux").unwrap(), ["-lobjc"]);
        assert_eq!(library.linker_arguments("windows").unwrap(), ["objc.lib"]);
        assert_eq!(library_argument("user32.lib", true), "user32.lib");
        assert_eq!(
            framework.linker_arguments("macos").unwrap(),
            ["-framework", "Foundation"]
        );
        assert_eq!(framework.linker_arguments("linux"), None);
        assert_eq!(framework.linker_arguments("windows"), None);
    }

    #[test]
    fn names_cannot_become_linker_options() {
        for name in ["", "-lz", "a b", "a,b", "a/b", "@file", "é"] {
            assert!(!is_link_name(name), "{name}");
            let module = json!({"externs": [{"name": "f", "links": [{"library": name}]}]});
            assert!(links(module).is_err(), "{name}");
        }
        for name in ["objc", "stdc++", "pcre2-8", "X11.6"] {
            assert!(is_link_name(name), "{name}");
        }
    }
}
