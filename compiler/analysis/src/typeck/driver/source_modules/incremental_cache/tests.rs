use super::*;
use crate::parser::ParserDriver;
use crate::typeck::{NativeTargetContext, SourceModuleInput};
use serde_json::Value;

/// モジュール名と本文の組。先頭を入口とする。
type Sources<'a> = &'a [(&'a str, &'a str)];

fn check(sources: Sources<'_>, config: &TypecheckConfig) -> TypecheckReport {
    let parsed = sources
        .iter()
        .map(|(_, text)| {
            let parsed = ParserDriver::parse(text);
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            parsed.value.expect("構文木")
        })
        .collect::<Vec<_>>();
    let inputs = sources
        .iter()
        .zip(&parsed)
        .map(|((module_path, text), module)| SourceModuleInput {
            module_path,
            module,
            source: Some(text),
        })
        .collect::<Vec<_>>();
    TypecheckDriver::infer_source_modules(&inputs, 0, config).expect("ソースの集合")
}

/// 保存先を使って検査し、保存なしの結果と同じことを確かめて、使えた数・なかった数・壊れていた数を返す。
fn check_with(sources: Sources<'_>, config: &TypecheckConfig) -> (usize, usize, usize) {
    let published = |report: &TypecheckReport| {
        (
            serde_json::to_value(&report.mir).unwrap(),
            format!("{:?}", report.violations),
            report.status,
        )
    };
    let direct = check(
        sources,
        &TypecheckConfig {
            incremental_cache_dir: None,
            ..config.clone()
        },
    );
    TOTALS.set((0, 0, 0));
    let cached = check(sources, config);
    assert!(
        published(&direct) == published(&cached),
        "保存を使うと結果が変わる"
    );
    TOTALS.get()
}

fn config(directory: &Path) -> TypecheckConfig {
    TypecheckConfig {
        incremental_cache_dir: Some(directory.to_owned()),
        ..TypecheckConfig::default()
    }
}

const MAIN: &str = "module main
use package.shape as shape
use package.text as text
fn main() -> i64 { shape.area(shape.square(3)) + text.width(\"ab\") }";

const SHAPE: &str = "module shape
pub type Square = new i64
pub trait Area { fn area_of(self) -> i64 }
impl Area for Square { fn area_of(self) -> i64 { 1 } }
pub fn square(side: i64) -> Square { Square(side) }
pub fn area(value: Square) -> i64 { value.area_of() }";

const TEXT: &str = "module text
pub fn width(text: Str) -> i64 { 2 }";

fn entries(directory: &Path) -> Vec<PathBuf> {
    fs::read_dir(directory.join("modules").join("v1"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir())
        .collect()
}

#[test]
fn a_second_check_reuses_every_result() {
    let directory = tempfile::tempdir().unwrap();
    let config = config(directory.path());
    let sources = [("main", MAIN), ("shape", SHAPE), ("text", TEXT)];

    let (hits, misses, corrupt) = check_with(&sources, &config);
    assert!(misses > 0 && corrupt == 0, "{hits} {misses} {corrupt}");
    let (reused, missing, corrupt) = check_with(&sources, &config);
    assert_eq!((reused, missing, corrupt), (hits + misses, 0, 0));
}

#[test]
fn a_change_reaches_only_the_modules_that_can_see_it() {
    let directory = tempfile::tempdir().unwrap();
    let config = config(directory.path());
    check_with(&[("main", MAIN), ("shape", SHAPE), ("text", TEXT)], &config);

    // 本体だけの変更。そのモジュールの3回（仮の検査2回と本検査）だけをやり直す。
    let body = TEXT.replace("{ 2 }", "{ 3 }");
    let changed = [("main", MAIN), ("shape", SHAPE), ("text", body.as_str())];
    assert_eq!(check_with(&changed, &config), (6, 3, 0));

    // 署名の変更は、取り込む側の誤りになる。
    let signature = TEXT.replace("text: Str", "text: bool");
    let changed = [
        ("main", MAIN),
        ("shape", SHAPE),
        ("text", signature.as_str()),
    ];
    check_with(&changed, &config);
    assert!(!check(&changed, &config).is_success());

    // 実装を除くと、同じモジュールの中でも、取り込む側でも使えなくなる。
    let implementation = SHAPE.replace(
        "impl Area for Square { fn area_of(self) -> i64 { 1 } }\n",
        "",
    );
    let changed = [
        ("main", MAIN),
        ("shape", implementation.as_str()),
        ("text", TEXT),
    ];
    check_with(&changed, &config);
    assert!(!check(&changed, &config).is_success());

    // 型の中身の変更。
    let layout = SHAPE
        .replace("new i64", "new i32")
        .replace("side: i64", "side: i32");
    check_with(
        &[("main", MAIN), ("shape", &layout), ("text", TEXT)],
        &config,
    );
}

/// 入口が直接は取り込まないモジュールの変更も、再公開を通して届く。
#[test]
fn a_change_behind_a_reexport_is_seen() {
    let directory = tempfile::tempdir().unwrap();
    let config = config(directory.path());
    let main = "module main\nuse package.facade as facade\nfn main() -> i64 { facade.value() }";
    let facade = "module facade\npub use package.inner.value";
    let inner = "module inner\npub fn value() -> i64 { 1 }";
    check_with(
        &[("main", main), ("facade", facade), ("inner", inner)],
        &config,
    );

    let effectful = "module inner\npub fn value() -> i64 !{io} { println(\"x\"); 1 }";
    let changed = [("main", main), ("facade", facade), ("inner", effectful)];
    check_with(&changed, &config);
    let boolean = "module inner\npub fn value() -> bool { true }";
    let changed = [("main", main), ("facade", facade), ("inner", boolean)];
    check_with(&changed, &config);
    assert!(!check(&changed, &config).is_success());
}

/// 結合した後に行う所有権の検査は、保存した結果からも同じ誤りを出す。
#[test]
fn ownership_errors_are_reported_again_from_stored_results() {
    let directory = tempfile::tempdir().unwrap();
    let config = config(directory.path());
    let sources = [
        (
            "main",
            "module main\nuse package.bridge as Bridge\n\
             fn copies(value: Permit) -> (Permit, Permit) { Bridge.forward(value) }",
        ),
        (
            "bridge",
            "module bridge\nuse package.helper as Helper\n\
             pub fn forward<T>(value: T) -> (T, T) { Helper.duplicate(value) }",
        ),
        (
            "helper",
            "module helper\npub fn duplicate<T>(value: T) -> (T, T) { (value, value) }",
        ),
    ];
    for _ in 0..2 {
        check_with(&sources, &config);
        let report = check(&sources, &config);
        assert!(
            report
                .violations
                .iter()
                .any(|violation| violation.code.starts_with("ownership.unique.")),
            "{:?}",
            report.violations
        );
    }
}

#[test]
fn settings_and_targets_do_not_share_results() {
    let directory = tempfile::tempdir().unwrap();
    let host = config(directory.path());
    let sources = [("main", MAIN), ("shape", SHAPE), ("text", TEXT)];
    check_with(&sources, &host);

    let target = TypecheckConfig {
        native_target: Some(NativeTargetContext {
            triple: Some("x86_64-unknown-linux-gnu".into()),
            os: "linux".into(),
            family: "unix".into(),
            arch: "x86_64".into(),
        }),
        ..host.clone()
    };
    assert_eq!(check_with(&sources, &target).0, 0);
    let production = TypecheckConfig {
        production_lints: true,
        ..host.clone()
    };
    assert_eq!(check_with(&sources, &production).0, 0);
    assert_eq!(check_with(&sources, &host).1, 0);
}

/// 置き換えた処理系は、大きさと更新時刻が同じでも見分ける。
#[test]
fn a_rebuilt_compiler_has_another_identity() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("compiler");
    fs::write(&path, "one").unwrap();
    let first = file_identity(&path).unwrap();
    assert_eq!(file_identity(&path).unwrap(), first);
    let modified = fs::metadata(&path).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    let replacement = directory.path().join("next");
    fs::write(&replacement, "two").unwrap();
    fs::File::options()
        .write(true)
        .open(&replacement)
        .unwrap()
        .set_modified(modified)
        .unwrap();
    fs::rename(&replacement, &path).unwrap();
    if cfg!(unix) {
        assert_ne!(file_identity(&path).unwrap(), first);
    }
}

#[test]
fn damaged_entries_are_replaced() {
    let directory = tempfile::tempdir().unwrap();
    let config = config(directory.path());
    let sources = [("main", MAIN), ("shape", SHAPE), ("text", TEXT)];
    check_with(&sources, &config);
    let stored = entries(directory.path());
    for (index, entry) in stored.iter().enumerate() {
        match index % 4 {
            0 => fs::write(entry.join(REPORT_FILE), "{}").unwrap(),
            1 => fs::write(entry.join(MANIFEST_FILE), "broken").unwrap(),
            2 => fs::remove_file(entry.join(REPORT_FILE)).unwrap(),
            _ => fs::remove_file(entry.join(MANIFEST_FILE)).unwrap(),
        }
    }
    let (hits, misses, corrupt) = check_with(&sources, &config);
    assert_eq!((hits, misses, corrupt), (0, 0, stored.len()));
    assert_eq!(check_with(&sources, &config), (stored.len(), 0, 0));
}

/// 使っていない保存と、合計を超えた分を、古いものから消す。
#[test]
fn pruning_keeps_the_most_recently_used_entries() {
    let directory = tempfile::tempdir().unwrap();
    let store = ReportStore::new(directory.path());
    let day = Duration::from_secs(24 * 60 * 60);
    let age_by = |path: &Path, days: u32| {
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(SystemTime::now() - day * days)
            .unwrap();
    };
    for (key, days) in [("today", 0), ("week", 7), ("month", 30)] {
        store.publish(key, &[b'1'; 100]).unwrap();
        age_by(&store.modules.join(key).join(MANIFEST_FILE), days);
    }
    let kept = || {
        let mut names = entries(directory.path())
            .iter()
            .map(|path| path.file_name().unwrap().to_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        names.sort();
        names
    };
    store.prune(MAX_UNUSED, 1000);
    assert_eq!(kept(), ["today", "week"]);

    // 使えば新しくなり、先に消えなくなる。
    age_by(&store.modules.join("today").join(MANIFEST_FILE), 8);
    store.publish("text", b"\"stored\"").unwrap();
    age_by(&store.modules.join("text").join(MANIFEST_FILE), 9);
    assert!(matches!(store.load::<String>("text"), Lookup::Hit(_)));
    store.prune(MAX_UNUSED, 110);
    assert_eq!(kept(), ["text", "week"]);

    // 整理した直後は、もう一度調べない。
    store.prune_if_due();
    age_by(&store.modules.join("week").join(MANIFEST_FILE), 30);
    store.prune_if_due();
    assert_eq!(kept(), ["text", "week"]);
    age_by(&store.modules.join(PRUNE_MARKER), 1);
    store.prune_if_due();
    assert_eq!(kept(), ["text"]);
}

#[test]
fn concurrent_checks_share_one_directory() {
    let directory = tempfile::tempdir().unwrap();
    let start = std::sync::Barrier::new(4);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                start.wait();
                for _ in 0..3 {
                    check_with(
                        &[("main", MAIN), ("shape", SHAPE), ("text", TEXT)],
                        &config(directory.path()),
                    );
                }
            });
        }
    });
    let sources = [("main", MAIN), ("shape", SHAPE), ("text", TEXT)];
    let (_, misses, corrupt) = check_with(&sources, &config(directory.path()));
    assert_eq!((misses, corrupt), (0, 0));
    // 書きかけのフォルダを残さない。
    assert!(entries(directory.path())
        .iter()
        .all(|entry| entry.join(MANIFEST_FILE).is_file()));
}

/// 内蔵モジュールの検査結果は、同じスレッドではメモリから、別のスレッドではディスクから使う。
#[test]
fn embedded_modules_are_checked_once() {
    let directory = tempfile::tempdir().unwrap();
    let first = [
        (
            "main",
            "module main\nuse std.math.linear as linear\nfn main() -> i64 { 1 }",
        ),
        ("other", "module other"),
    ];
    let second = [
        (
            "main",
            "module main\nuse std.math.linear as linear\nfn main() -> i64 { 2 }",
        ),
        ("other", "module other"),
    ];
    let on_disk = || entries(directory.path()).len();
    check_with(&first, &config(directory.path()));
    let stored = on_disk();
    check_with(&second, &config(directory.path()));
    // 増えるのは、変えた入口の分だけ。
    assert!(on_disk() - stored <= 3);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let (_, misses, corrupt) = check_with(&second, &config(directory.path()));
            assert_eq!((misses, corrupt), (0, 0));
        });
    });
}

/// 内蔵モジュール同士の総称関数の呼び出しにも、辞書の引数が付く。
#[test]
fn embedded_modules_pass_dictionaries_to_each_other() {
    let main = "module main\nuse std.encode.toml as Toml\nfn main() -> i64 { 1 }";
    let report = check(&[("main", main)], &TypecheckConfig::default());
    let function = |name: &str| {
        let found = report
            .mir
            .functions
            .iter()
            .find(|function| function.name == name);
        serde_json::to_value(found.unwrap()).unwrap()
    };
    let caller = function("root.std.encode.toml.from_toml_strict");
    let expressions = caller["exprs"].as_array().unwrap();
    let callee = expressions
        .iter()
        .find(|expression| expression["kind"]["ident"]["name"] == "root.std.encode.data.strict")
        .unwrap();
    let call = expressions
        .iter()
        .find(|expression| expression["kind"]["callee"] == callee["id"])
        .unwrap();
    let parameters = function("root.std.encode.data.strict")["params"].clone();
    assert_eq!(
        call["kind"]["args"].as_array().unwrap().len(),
        parameters.as_array().unwrap().len()
    );
}

/// 検査し直した結果が同じでなければ、取り込む側の鍵が変わり、使い回せない。
#[test]
fn checking_again_gives_the_same_inputs_to_importers() {
    let sources = [
        (
            "main",
            "module main\nuse std.encode.data as data\nfn main() -> i64 { 1 }",
        ),
        ("shape", SHAPE),
    ];
    let keys = || {
        // 別のスレッドで、メモリに残した結果を使わずに検査する。
        std::thread::scope(|scope| {
            let checked = scope.spawn(|| {
                let directory = tempfile::tempdir().unwrap();
                check(&sources, &config(directory.path()));
                let mut keys = entries(directory.path())
                    .iter()
                    .map(|entry| entry.file_name().unwrap().to_owned())
                    .collect::<Vec<_>>();
                keys.sort();
                keys
            });
            checked.join().unwrap()
        })
    };
    // 構文木を読む鍵は、この処理で最初に解析したときにだけ現れる。
    keys();
    assert_eq!(keys(), keys());
}

/// 保存と読み戻しで、内蔵モジュールの検査結果が変わらない。
#[test]
fn embedded_reports_survive_a_round_trip() {
    for path in ["math.linear", "encode.data", "encode.toml"] {
        let module = ParserDriver::parse(&format!("use std.{path}\n"))
            .value
            .expect("構文木");
        let sources = [SourceModuleInput {
            module_path: "main",
            module: &module,
            source: None,
        }];
        let config = TypecheckConfig::default();
        let expanded = super::super::embedded::ExpandedSources::new(
            &sources,
            &config,
            &Default::default(),
            std::iter::empty(),
        )
        .unwrap();
        let reports = super::super::embedded::reports(&expanded.inputs(), &config).unwrap();
        for report in reports.values() {
            let restored = from_json::<TypecheckReport>(&to_json(report).unwrap()).unwrap();
            let [before, after] = [report, &restored].map(|report| {
                let mut value = with_private_fields(|| serde_json::to_value(report)).unwrap();
                sort_positions(&mut value["local_references"]);
                value
            });
            assert!(before == after, "{path}");
        }
    }
}

/// 位置の集合を並べる。順序に意味はなく、実行するたびに変わる。
fn sort_positions(references: &mut Value) {
    for spans in references.as_object_mut().unwrap().values_mut() {
        spans.as_array_mut().unwrap().sort_by_key(Value::to_string);
    }
}

#[test]
fn embedded_syntax_survives_a_round_trip() {
    for source in super::super::embedded::sources() {
        let module = ParserDriver::parse(source).value.expect("構文木");
        let restored = from_json::<Module>(&to_json(&module).unwrap()).unwrap();
        assert_eq!(format!("{module:?}"), format!("{restored:?}"));
    }
}

#[test]
fn deeply_nested_results_are_not_stored() {
    assert_eq!(nesting(br#"{"a":["]}\"{[",[{}]]}"#), 4);
    let nested = (0..MAX_NESTING).fold(Value::Null, |inner, _| Value::Array(vec![inner]));
    assert!(to_json(&nested).is_some());
    assert!(to_json(&Value::Array(vec![nested])).is_none());
}
