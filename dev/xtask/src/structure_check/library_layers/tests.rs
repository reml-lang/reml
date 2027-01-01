use super::*;
use sources::SourceModule;

const LAYERS: &str = r#"
builtin_names = ["Int"]
[modules]
"base" = "base"
"std.list" = "base"
"std.list.deep" = "std.value"
"std.text" = "std.value"
"std.io" = "std.os"
"std.sys" = "std.os"
"vendor.skia" = "vendor"
[types]
Early = "base"
[effects]
value = ["mem"]
system = ["io"]
[c_libraries]
linux = ["c"]
macos = ["c"]
windows = ["c"]
[system_libraries]
macos = ["objc"]
[system_frameworks]
macos = ["Metal"]
[external_libraries]
skia = ["vendor.skia"]
"#;

fn layers(extra: &str) -> Layers {
    toml::from_str(&format!("{LAYERS}{extra}")).unwrap()
}

/// 型 `Text`、`Reader`、`Early` と、それを使う宣言を持つ契約。
fn catalog(uses: &[(&str, &str, &[&str])]) -> Catalog {
    Catalog {
        types: vec![[
            ("Text", "std.text"),
            ("Reader", "std.io"),
            ("Early", "std.io"),
        ]
        .map(|(name, module)| (name.to_owned(), module.to_owned()))
        .into()],
        values: [("std.list.map", "std.list"), ("std.io.open", "std.io")]
            .map(|(name, module)| (name.to_owned(), module.to_owned()))
            .into(),
        uses: uses
            .iter()
            .map(|(name, module, names)| Use {
                contract: 0,
                name: (*name).to_owned(),
                module: (*module).to_owned(),
                is_value: true,
                names: names.iter().map(|name| (*name).to_owned()).collect(),
                effects: BTreeSet::new(),
            })
            .collect(),
    }
}

fn pairs(violations: &BTreeSet<Violation>) -> Vec<(&str, &str)> {
    violations
        .iter()
        .map(|item| (item.from.as_str(), item.to.as_str()))
        .collect()
}

fn source(text: &str) -> (Vec<(String, String)>, Vec<String>) {
    let module = SourceModule::new("a.reml", text).unwrap();
    let (violations, problems) = module.check(&layers(""), &catalog(&[]));
    let found = violations.into_iter().map(|item| (item.from, item.to));
    (found.collect(), problems)
}

#[test]
fn 値だけの層の外部への効果と未登録の効果を拒否する() {
    let mut catalog = catalog(&[
        ("std.list.map", "std.list", &[]),
        ("std.text.load", "std.text", &[]),
        ("std.io.open", "std.io", &[]),
    ]);
    for item in &mut catalog.uses {
        item.effects = ["mem", "io.blocking"].map(str::to_owned).into();
    }
    let (violations, problems) = effects(&layers(""), &catalog);
    assert_eq!(
        pairs(&violations),
        [("std.list.map", "!{io}"), ("std.text.load", "!{io}")]
    );
    assert!(problems.is_empty(), "{problems:?}");

    catalog.uses[0].effects = ["io_blocking".to_owned()].into();
    let (violations, problems) = effects(&layers(""), &catalog);
    assert_eq!(pairs(&violations), [("std.text.load", "!{io}")]);
    assert_eq!(
        problems,
        ["std.list.map の効果 io_blocking は [effects] にありません"]
    );
}

#[test]
fn 宣言が上の層の型を使うと拒否する() {
    let catalog = catalog(&[
        ("std.list.map", "std.list", &["Text", "Early", "Int"]),
        ("std.io.open", "std.io", &["Text", "Reader"]),
    ]);
    let (violations, problems) = declarations(&layers(""), &catalog);
    assert_eq!(pairs(&violations), [("std.list.map", "Text")]);
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn 割り当てのないモジュールと知らない型を拒否する() {
    let mut catalog = catalog(&[("std.list.map", "std.list", &["Unknown"])]);
    catalog.values.insert("std.new.f".into(), "std.new".into());
    let (_, problems) = declarations(&layers(""), &catalog);
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems.iter().any(|problem| problem.contains("std.new")));
    assert!(problems.iter().any(|problem| problem.contains("Unknown")));
}

#[test]
fn 例外は1件ずつ照合し不要になったものと重複を拒否する() {
    let catalog = catalog(&[("std.list.map", "std.list", &["Text", "Reader"])]);
    let check = |extra: &str| {
        let layers = layers(extra);
        reconcile(&layers, &declarations(&layers, &catalog).0)
    };
    assert_eq!(check("").len(), 2);
    let both = "[exceptions.a]\n\"std.list.map\" = [\"Text\", \"Reader\"]\n";
    assert!(check(both).is_empty());
    let one = check("[exceptions.a]\n\"std.list.map\" = [\"Text\"]");
    assert!(one.len() == 1 && one[0].contains("Reader"), "{one:?}");
    let stale = check(&format!("{both}\"std.io.open\" = [\"Text\"]"));
    assert!(stale.len() == 1 && stale[0].contains("不要"), "{stale:?}");
    let twice = check(&format!(
        "{both}[exceptions.b]\n\"std.list.map\" = [\"Text\"]"
    ));
    assert!(twice.len() == 1 && twice[0].contains("重複"), "{twice:?}");
}

#[test]
fn 使わない割り当ての行を拒否する() {
    let catalog = catalog(&[("std.list.map", "std.list", &["Int"])]);
    let sources = [
        "base.core",
        "std.list.deep.a",
        "std.sys.macos",
        "vendor.skia",
    ]
    .map(str::to_owned);
    assert!(unused(&layers(""), &catalog, &sources).is_empty());
    let layers: Layers = toml::from_str(
        "builtin_names = [\"Int\", \"Old\", \"Text\"]\n[modules]\n\"std.list\" = \"base\"\n\
         \"std.old\" = \"base\"\n\"std.text\" = \"base\"\n\"std.io\" = \"base\"\n[types]\nGone = \"base\"",
    )
    .unwrap();
    let problems = unused(&layers, &catalog, &[]);
    assert_eq!(problems.len(), 4, "{problems:?}");
}

#[test]
fn ソースの参照は書き方によらず向きを調べる() {
    for (body, expected) in [
        ("use std.io as Io", "std.io"),
        ("use std.io.{open, close}", "std.io"),
        ("use package.std.io.open", "std.io"),
        ("use std.{list, io.{open}}", "std.io"),
        ("use std.list.deep as Deep", "std.list.deep"),
        ("use self.deep as Deep", "std.list.deep"),
        ("use super.io as Io", "std.io"),
        ("fn f() -> int = std.io.open(1)", "std.io"),
        ("fn f(a: Reader) -> int = 0", "Reader"),
        ("fn f(a: std.io.Reader) -> int = 0", "Reader"),
    ] {
        let (violations, problems) = source(&format!("module std.list\n{body}\n"));
        assert!(problems.is_empty(), "{body}: {problems:?}");
        assert!(!violations.is_empty(), "{body}");
        for (from, to) in violations {
            assert_eq!(from, "std.list", "{body}");
            assert!(to.starts_with(expected), "{body}: {to}");
        }
    }
}

#[test]
fn baseのソースはstdとvendorを使えない() {
    for target in ["std.text", "std.io", "vendor.skia"] {
        let (violations, problems) = source(&format!("module base.core\nuse {target} as T\n"));
        assert!(problems.is_empty(), "{target}: {problems:?}");
        assert_eq!(violations, [("base.core".into(), target.into())]);
    }
    let (violations, problems) =
        source("module base.core\nuse base.other as O\nuse std.list as L\n");
    assert!(
        violations.is_empty() && problems.is_empty(),
        "{violations:?} {problems:?}"
    );
}

#[test]
fn 下の層と自分の宣言とコメントは許す() {
    for text in [
        "module std.io\nuse std.text as Text\nuse std.list.{map as each, *}\n",
        "module std.list\n// std.io.open\nfn f() -> string = \"std.io.open\"\n",
        "module std.list\ntype Reader = { a: int }\nfn f(a: Reader) -> int = a.std\n",
        "module std.list\nfn f(a: Early) -> int = value.std.io\n",
    ] {
        let (violations, problems) = source(text);
        assert!(
            violations.is_empty() && problems.is_empty(),
            "{text}: {violations:?} {problems:?}"
        );
    }
    let (_, problems) = source("module std.new\n");
    assert!(problems.len() == 1, "{problems:?}");
    let (_, problems) = source("module std.list\nuse std.unknown as U\n");
    assert!(
        problems.len() == 1 && problems[0].contains("a.reml:2"),
        "{problems:?}"
    );
}

#[test]
fn リンクの指定は層とosで許可を決める() {
    let extern_block = "extern \"C\" { fn f() -> i32; }";
    for (module, attributes, accepted) in [
        ("std.list", "@link(library: \"c\")", true),
        (
            "std.list",
            "@cfg(target_os: \"macos\")\n@link(library: \"objc\")",
            false,
        ),
        (
            "std.sys.macos",
            "@cfg(target_os: \"macos\")\n@link(library: \"objc\")",
            true,
        ),
        (
            "std.sys.macos",
            "@link(framework: \"Metal\")\n@cfg(target_os: \"macos\")",
            true,
        ),
        (
            "std.sys.macos",
            "@cfg(target_os: \"linux\")\n@link(library: \"objc\")",
            false,
        ),
        ("std.sys.macos", "@link(library: \"objc\")", false),
        (
            "std.sys.macos",
            "@cfg(target_os: \"macos\")\n@link(framework: \"Other\")",
            false,
        ),
        ("std.sys.macos", "@link(library: \"skia\")", false),
        (
            "std.io",
            "@cfg(target_os: \"macos\")\n@link(library: \"objc\")",
            false,
        ),
        (
            "std.io",
            "@cfg(target_os: \"macos\")\n@link(framework: \"Foundation\")",
            false,
        ),
        ("std.io", "@link(library: \"c\")", true),
        ("vendor.skia", "@link(library: \"skia\")", true),
        ("vendor.skia", "@link(library: \"other\")", false),
    ] {
        let (_, problems) = source(&format!("module {module}\n{attributes}\n{extern_block}\n"));
        assert_eq!(
            problems.is_empty(),
            accepted,
            "{module} {attributes}: {problems:?}"
        );
    }
}

#[test]
fn 署名と宣言から型引数と制約の名前も集める() {
    let value = serde_json::json!({
        "typeParameters": [{"name": "T", "constraints": ["TryFrom<U>"]}],
        "result": {"kind": "function", "parameters": [
            {"kind": "named", "path": "List", "arguments": [{"kind": "named", "path": "Item"}]}
        ]}
    });
    let expected = ["Item", "List", "TryFrom"].map(str::to_owned);
    assert_eq!(referenced(&value), expected.into());
}
