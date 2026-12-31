//! 変更箇所から試験を選び、既知の失敗を除いて新しい失敗だけを報告する。
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    env,
    error::Error,
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const KNOWN_FAILURES: &str = "dev/xtask/data/known_failures.tsv";
pub(super) const USAGE: &str =
    "test changed [--base <ref>] [--direct] [--list] | test all [--list]";

/// 専用の準備や引数が必要で、`cargo test` だけでは実行しないクレート。
const EXCLUDED: &[&str] = &[
    "runtime/third_party/proc_macro_crate",
    "runtime/wasm/observe",
    "tests/benchmarks",
    "tests/reml_e2e",
    "tools/ide/desktop/rust",
    "tools/ide/native/shim",
];

/// 試験がプロセス全体の状態を共有するため、文書内の例を除いて直列で実行するクレート。
const SERIAL: &[&str] = &["runtime"];

/// 1スレッドで長く動くクレート。xtask は1件の試験が時間の大半を占める。
const SINGLE_THREADED: &[&str] = &["dev/xtask", "runtime"];

/// Cargo の依存関係に現れない、ビルド済みの実行ファイルやライブラリへの依存。
const ARTIFACT_DEPENDENCIES: &[(&str, &[&str])] = &[(
    "tools/reml",
    &["compiler/frontend", "compiler/backend/llvm", "runtime"],
)];
const NEEDS_NATIVE: &[&str] = &[
    "compiler/execution",
    "compiler/frontend",
    "runtime/ffi",
    "tools/reml",
];
const NEEDS_BINARIES: &[&str] = &["compiler/execution", "tools/reml"];

/// 出力先の空きがこれを下回ると、試験を始めず、実行中なら止める。
const MINIMUM_FREE_GIB: u64 = 8;
const MINIMUM_FREE_VARIABLE: &str = "REML_TEST_MIN_FREE_GIB";

const BUILD_FAILURE: &str = "(build)";
const ABNORMAL_EXIT: &str = "(abnormal)";

#[derive(Default)]
struct Crate {
    /// 通常の依存とビルド用の依存。変更の影響が利用側へさらに伝わる。
    dependencies: BTreeSet<String>,
    /// 開発用の依存。利用側の試験にだけ影響する。
    dev_dependencies: BTreeSet<String>,
    integration_tests: BTreeSet<String>,
    /// `tests/` からの相対パス（拡張子なし）と、そのファイルを読み込む統合試験。
    grouped_tests: BTreeMap<String, String>,
    has_library: bool,
    own_lock: bool,
}

impl Crate {
    /// `tests/` からの相対パスを、それを実行する統合試験に対応付ける。
    fn test_target(&self, path: &str) -> Option<&str> {
        let path = path.strip_suffix(".rs").unwrap_or(path);
        let top = path.split('/').next().unwrap_or(path);
        self.grouped_tests
            .get(path)
            .or_else(|| self.grouped_tests.get(top))
            .or_else(|| self.integration_tests.get(top))
            .map(String::as_str)
    }
}

type Crates = BTreeMap<String, Crate>;

/// `None` はクレートの全試験、`Some` は指定した統合試験だけを表す。
type Jobs = BTreeMap<String, Option<BTreeSet<String>>>;

#[derive(Default)]
struct Selection {
    jobs: Jobs,
    notes: BTreeSet<String>,
}

/// クレート、対象、試験名の組。
type Failure = (String, String, String);

pub(super) fn run(root: &Path, mode: &str, args: &[String]) -> Result<()> {
    let mut base = None;
    let (mut direct, mut list) = (false, false);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match (mode, arg.as_str()) {
            ("changed", "--base") => {
                base = Some(
                    args.next()
                        .ok_or("--base に比較元を指定してください")?
                        .as_str(),
                );
            }
            ("changed", "--direct") => direct = true,
            (_, "--list") => list = true,
            _ => return Err(format!("未対応の引数: {arg}\n使い方: cargo xtask {USAGE}").into()),
        }
    }
    let crates = load_crates(root)?;
    let known = parse_known(&fs::read_to_string(root.join(KNOWN_FAILURES))?)?;
    let selection = if mode == "all" {
        Selection {
            jobs: crates.keys().map(|name| (name.clone(), None)).collect(),
            ..Selection::default()
        }
    } else {
        let changed = changed_files(root, base)?;
        println!("変更されたファイル: {} 件", changed.len());
        let references = References::load(root, &crates)?;
        select(&crates, &references, &changed, direct)
    };
    for note in &selection.notes {
        println!("注意: {note}");
    }
    if selection.jobs.is_empty() {
        println!("実行する Rust の試験はありません。");
        return Ok(());
    }
    let order = execution_order(&crates, &selection.jobs);
    println!("対象:");
    for name in &order {
        match &selection.jobs[name] {
            None => println!("  {name}"),
            Some(tests) => println!(
                "  {name}（{}）",
                tests.iter().cloned().collect::<Vec<_>>().join("、")
            ),
        }
    }
    if list {
        return Ok(());
    }
    execute(root, &crates, &selection.jobs, &order, &known)
}

// ---- クレートと依存関係 ----

fn load_crates(root: &Path) -> Result<Crates> {
    let mut crates = Crates::new();
    let listed = [
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
        "*Cargo.toml",
    ];
    for manifest in git_paths(root, &listed)? {
        let Some(name) = manifest.strip_suffix("/Cargo.toml") else {
            continue;
        };
        // 移動や削除をコミットする前は、消えたファイルも一覧に残る。
        if !root.join(&manifest).is_file() {
            continue;
        }
        if EXCLUDED.contains(&name) {
            continue;
        }
        let directory = root.join(name);
        let document: toml::Value = toml::from_str(&fs::read_to_string(root.join(&manifest))?)
            .map_err(|err| format!("{manifest} を解釈できません。{err}"))?;
        let mut item = Crate {
            has_library: document.get("lib").is_some() || directory.join("src/lib.rs").is_file(),
            own_lock: directory.join("Cargo.lock").is_file(),
            ..Crate::default()
        };
        let mut tables = vec![&document];
        if let Some(targets) = document.get("target").and_then(toml::Value::as_table) {
            tables.extend(targets.values());
        }
        for table in tables {
            for (key, dev) in [
                ("dependencies", false),
                ("build-dependencies", false),
                ("dev-dependencies", true),
            ] {
                let Some(entries) = table.get(key).and_then(toml::Value::as_table) else {
                    continue;
                };
                for path in entries
                    .values()
                    .filter_map(|entry| entry.get("path")?.as_str())
                {
                    let Some(dependency) = normalize(name, path) else {
                        continue;
                    };
                    if dev {
                        item.dev_dependencies.insert(dependency);
                    } else {
                        item.dependencies.insert(dependency);
                    }
                }
            }
        }
        if let Some((_, extra)) = ARTIFACT_DEPENDENCIES
            .iter()
            .find(|(owner, _)| *owner == name)
        {
            item.dependencies
                .extend(extra.iter().map(|path| path.to_string()));
        }
        item.integration_tests = integration_tests(&directory, &document)?;
        item.grouped_tests = grouped_tests(&directory, &document)?;
        crates.insert(name.to_owned(), item);
    }
    Ok(crates)
}

fn integration_tests(directory: &Path, document: &toml::Value) -> Result<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    names.extend(
        targets_of(document).filter_map(|target| Some(target.get("name")?.as_str()?.to_owned())),
    );
    let autotests = document
        .get("package")
        .and_then(|package| package.get("autotests")?.as_bool())
        .unwrap_or(true);
    let tests = directory.join("tests");
    if autotests && tests.is_dir() {
        for entry in fs::read_dir(tests)? {
            let path = entry?.path();
            let is_target = if path.is_dir() {
                path.join("main.rs").is_file()
            } else {
                path.extension().is_some_and(|extension| extension == "rs")
            };
            if let (true, Some(name)) = (is_target, path.file_stem().and_then(|name| name.to_str()))
            {
                names.insert(name.to_owned());
            }
        }
    }
    // `--test` で名指しすると、機能が足りない対象が1つあるだけで cargo 全体が止まる。
    let enabled = default_features(document);
    for target in targets_of(document) {
        let missing = target
            .get("required-features")
            .and_then(toml::Value::as_array)
            .is_some_and(|features| {
                features
                    .iter()
                    .filter_map(toml::Value::as_str)
                    .any(|feature| !enabled.contains(feature))
            });
        if let (true, Some(name)) = (missing, target.get("name").and_then(toml::Value::as_str)) {
            names.remove(name);
        }
    }
    Ok(names)
}

fn targets_of(document: &toml::Value) -> impl Iterator<Item = &toml::Value> {
    let targets = document.get("test").and_then(toml::Value::as_array);
    targets.into_iter().flatten()
}

/// `default` から順にたどって有効になる機能。
fn default_features(document: &toml::Value) -> BTreeSet<&str> {
    let features = document.get("features").and_then(toml::Value::as_table);
    let mut enabled = BTreeSet::new();
    let mut pending = vec!["default"];
    while let Some(feature) = pending.pop() {
        if enabled.insert(feature) {
            let implied = features.and_then(|table| table.get(feature)?.as_array());
            pending.extend(
                implied
                    .into_iter()
                    .flatten()
                    .filter_map(toml::Value::as_str),
            );
        }
    }
    enabled
}

/// 複数の試験ファイルを `#[path = "..."]` で読み込む統合試験から、対応表を作る。
fn grouped_tests(directory: &Path, document: &toml::Value) -> Result<BTreeMap<String, String>> {
    let mut files = BTreeMap::new();
    for target in targets_of(document) {
        let field = |key| target.get(key).and_then(toml::Value::as_str);
        let (Some(name), Some(path)) = (field("name"), field("path")) else {
            continue;
        };
        let parent = path.rsplit_once('/').map_or("", |(parent, _)| parent);
        let source = fs::read_to_string(directory.join(path))?;
        let modules = source
            .lines()
            .filter_map(|line| line.strip_prefix("#[path = \"")?.strip_suffix("\"]"))
            .filter_map(|module| normalize(parent, module));
        for file in modules.chain([path.to_owned()]) {
            if let Some(file) = file.strip_prefix("tests/") {
                let file = file.strip_suffix(".rs").unwrap_or(file);
                files.insert(file.to_owned(), name.to_owned());
            }
        }
    }
    Ok(files)
}

/// 変更の影響を受けるクレートを返す。開発用の依存は、そこから先へは伝えない。
fn dependents(crates: &Crates, changed: &str) -> BTreeSet<String> {
    let mut reached = BTreeSet::from([changed.to_owned()]);
    let mut pending = vec![changed.to_owned()];
    while let Some(current) = pending.pop() {
        for (name, item) in crates {
            if item.dependencies.contains(&current) && reached.insert(name.clone()) {
                pending.push(name.clone());
            }
        }
    }
    let tests_only: Vec<_> = crates
        .iter()
        .filter(|(_, item)| !item.dev_dependencies.is_disjoint(&reached))
        .map(|(name, _)| name.clone())
        .collect();
    reached.extend(tests_only);
    reached
}

/// 依存されている側を先にする。原因に近い失敗が先に出る。
fn execution_order(crates: &Crates, jobs: &Jobs) -> Vec<String> {
    fn visit(crates: &Crates, name: &str, visited: &mut BTreeSet<String>, order: &mut Vec<String>) {
        if !visited.insert(name.to_owned()) {
            return;
        }
        if let Some(item) = crates.get(name) {
            for dependency in &item.dependencies {
                visit(crates, dependency, visited, order);
            }
        }
        order.push(name.to_owned());
    }
    let (mut visited, mut order) = (BTreeSet::new(), Vec::new());
    for name in crates.keys() {
        visit(crates, name, &mut visited, &mut order);
    }
    order.retain(|name| jobs.contains_key(name));
    order
}

// ---- 変更箇所からの選択 ----

fn git_paths(root: &Path, args: &[&str]) -> Result<Vec<String>> {
    let output = Command::new("git").current_dir(root).args(args).output()?;
    if !output.status.success() {
        return Err(format!(
            "git {} が失敗しました。{}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    Ok(String::from_utf8(output.stdout)?
        .split(['\0', '\n'])
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect())
}

/// 比較元からの変更、未コミットの変更、未追跡のファイルを合わせる。
fn changed_files(root: &Path, base: Option<&str>) -> Result<BTreeSet<String>> {
    let from = match base {
        Some(base) => git_paths(root, &["merge-base", base, "HEAD"])?
            .pop()
            .ok_or("比較元との共通の祖先がありません")?,
        None => "HEAD".to_owned(),
    };
    let mut files: BTreeSet<_> = git_paths(
        root,
        &["diff", "--name-only", "--no-renames", "-z", &from, "--"],
    )?
    .into_iter()
    .collect();
    files.extend(git_paths(
        root,
        &["ls-files", "--others", "--exclude-standard", "-z"],
    )?);
    Ok(files)
}

fn owner<'a>(crates: &'a Crates, path: &str) -> Option<&'a str> {
    crates
        .keys()
        .filter(|name| is_within(path, name))
        .max_by_key(|name| name.len())
        .map(String::as_str)
}

fn is_within(path: &str, directory: &str) -> bool {
    path.strip_prefix(directory)
        .is_some_and(|rest| rest.starts_with('/'))
}

fn select(
    crates: &Crates,
    references: &References,
    changed: &BTreeSet<String>,
    direct: bool,
) -> Selection {
    let mut selection = Selection::default();
    let mut whole = BTreeSet::new();
    let mut spread = BTreeSet::new();
    let mut single: Vec<(String, String)> = Vec::new();
    for path in changed {
        if let Some(area) = path
            .strip_prefix("spec/")
            .and_then(|rest| rest.split_once('/'))
        {
            selection.notes.insert(format!(
                "仕様の適合例は `cargo xtask test spec/{}` で確認してください。",
                area.0
            ));
        }
        if path.ends_with(".md") {
            selection
                .notes
                .insert("文書は `cargo xtask docs check` で確認してください。".into());
        }
        if path == ".cargo/config.toml" {
            whole.extend(crates.keys().cloned());
            continue;
        }
        if path == "Cargo.toml" || path == "Cargo.lock" {
            whole.extend(
                crates
                    .iter()
                    .filter(|(_, item)| !item.own_lock)
                    .map(|(name, _)| name.clone()),
            );
            continue;
        }
        let mut found = false;
        if let Some(name) = owner(crates, path) {
            let inner = &path[name.len() + 1..];
            if let Some(rest) = inner.strip_prefix("tests/") {
                if let Some(target) = crates[name].test_target(rest) {
                    single.push((name.to_owned(), target.to_owned()));
                    found = true;
                } else if !inner.ends_with(".rs") || rest.contains('/') {
                    whole.insert(name.to_owned());
                    found = true;
                }
            } else if inner == "Cargo.lock"
                || inner.starts_with("benches/")
                || inner.starts_with("examples/")
            {
                whole.insert(name.to_owned());
                found = true;
            } else if !inner.ends_with(".md") {
                spread.insert(name.to_owned());
                found = true;
            }
        }
        for reference in references.find(path, owner(crates, path)) {
            found = true;
            match reference {
                Reference::Target(name, target) => single.push((name.clone(), target.clone())),
                Reference::Tests(name) => {
                    whole.insert(name.clone());
                }
                Reference::Source(name) => {
                    spread.insert(name.clone());
                }
            }
        }
        if !found && !path.ends_with(".md") {
            selection
                .notes
                .insert(format!("{path} に対応する Rust の試験を特定できません。"));
        }
    }
    for name in &spread {
        if direct {
            whole.insert(name.clone());
        } else {
            whole.extend(dependents(crates, name));
        }
    }
    for (name, target) in single {
        let tests = selection
            .jobs
            .entry(name)
            .or_insert_with(|| Some(BTreeSet::new()));
        if let Some(tests) = tests {
            tests.insert(target);
        }
    }
    for name in whole {
        selection.jobs.insert(name, None);
    }
    selection
}

/// ファイルを読む側。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Reference {
    Target(String, String),
    Tests(String),
    Source(String),
}

/// Rust のソースに文字列で書かれたパス。クレートの外にある試験の入力を結び付ける。
#[derive(Default)]
struct References(HashMap<String, BTreeSet<Reference>>);

impl References {
    fn load(root: &Path, crates: &Crates) -> Result<Self> {
        let mut references = Self::default();
        for file in git_paths(root, &["ls-files", "-z", "*.rs"])? {
            // xtask は多くのパスを検査の対象として列挙するだけなので、結び付けない。
            let Some(name) = owner(crates, &file).filter(|name| *name != "dev/xtask") else {
                continue;
            };
            // 削除済みで未コミットのファイルは読み飛ばす。
            if let Ok(source) = fs::read_to_string(root.join(&file)) {
                references.add(name, &crates[name], &file, &source);
            }
        }
        Ok(references)
    }

    fn add(&mut self, name: &str, item: &Crate, file: &str, source: &str) {
        let inner = &file[name.len() + 1..];
        let (source, unit_tests) = split_unit_tests(source);
        let reference = match inner.strip_prefix("tests/") {
            Some(rest) => match item.test_target(rest) {
                Some(target) => Reference::Target(name.into(), target.into()),
                None => Reference::Tests(name.into()),
            },
            None if inner.contains("test") => Reference::Tests(name.into()),
            None => Reference::Source(name.into()),
        };
        self.add_literals(name, file, source, &reference);
        self.add_literals(name, file, unit_tests, &Reference::Tests(name.into()));
    }

    fn add_literals(&mut self, name: &str, file: &str, source: &str, reference: &Reference) {
        let directory = file.rsplit_once('/').map_or("", |(directory, _)| directory);
        for literal in path_literals(source) {
            let plain = literal.trim_start_matches("../").trim_matches('/');
            let candidates = [
                normalize(directory, literal),
                normalize(name, literal.trim_start_matches('/')),
                normalize("", plain),
            ];
            for path in candidates.into_iter().flatten() {
                if path.contains('/') {
                    self.0.entry(path).or_default().insert(reference.clone());
                }
            }
        }
    }

    /// ファイル自体か、それを含むディレクトリを読む側を返す。
    /// クレートの中では、クレート全体を指す記述は対象にしない。
    fn find(&self, path: &str, owner: Option<&str>) -> BTreeSet<Reference> {
        let mut found = BTreeSet::new();
        let mut current = Some(path);
        while let Some(candidate) = current {
            if owner.is_some_and(|owner| !is_within(candidate, owner)) {
                break;
            }
            if let Some(references) = self.0.get(candidate) {
                found.extend(
                    references
                        .iter()
                        .filter(|reference| owner != Some(reference.owner()))
                        .cloned(),
                );
            }
            current = candidate.rsplit_once('/').map(|(parent, _)| parent);
        }
        found
    }
}

impl Reference {
    fn owner(&self) -> &str {
        match self {
            Self::Target(name, _) | Self::Tests(name) | Self::Source(name) => name,
        }
    }
}

/// ファイル末尾の `#[cfg(test)] mod 名前 { ... }` を分ける。
fn split_unit_tests(source: &str) -> (&str, &str) {
    const MARKER: &str = "\n#[cfg(test)]\nmod ";
    source
        .rfind(MARKER)
        .filter(|start| {
            let header = source[start + MARKER.len()..].lines().next();
            header.is_some_and(|line| line.trim_end().ends_with('{'))
        })
        .map_or((source, ""), |start| source.split_at(start))
}

/// 一行の中で閉じる文字列から、`/` を含むパスらしい部分を取り出す。
fn path_literals(source: &str) -> impl Iterator<Item = &str> {
    source
        .lines()
        .filter(|line| line.contains('/') && line.contains('"'))
        .flat_map(|line| line.split('"').skip(1).step_by(2))
        .flat_map(|literal| literal.split(['{', '}']))
        .filter(|piece| {
            piece.trim_matches('/').contains('/')
                && !piece.contains("//")
                && !piece.contains(char::is_whitespace)
        })
}

/// `base` からの相対パスを解決する。リポジトリの外に出る場合は `None`。
fn normalize(base: &str, path: &str) -> Option<String> {
    let mut parts: Vec<&str> = base.split('/').filter(|part| !part.is_empty()).collect();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

// ---- 実行と集計 ----

#[derive(Default)]
struct Report {
    passed: usize,
    failures: BTreeSet<(String, String)>,
}

fn execute(
    root: &Path,
    crates: &Crates,
    jobs: &Jobs,
    order: &[String],
    known: &BTreeSet<Failure>,
) -> Result<()> {
    let environment = toolchain_environment(root);
    let logs = env::current_exe()?
        .parent()
        .ok_or("xtask の出力先を確認できません")?
        .join("test-logs");
    fs::create_dir_all(&logs)?;
    let space = Space::new(root, order)?;
    space.check()?;
    prepare(root, jobs, &environment)?;

    let run = Run {
        root,
        crates,
        jobs,
        known,
        environment: &environment,
        logs: &logs,
        space: &space,
    };
    // 1スレッドで長く動くクレートを、CPU を使い切るほかのクレートと同時に進める。
    let (slow, rest): (Vec<_>, Vec<_>) = order
        .iter()
        .partition(|name| SINGLE_THREADED.contains(&name.as_str()));
    let started = Instant::now();
    let results = std::thread::scope(|scope| {
        [slow, rest]
            .map(|lane| {
                let run = &run;
                scope.spawn(move || {
                    lane.into_iter()
                        .map(|name| run.test(name).map_err(|err| format!("{name}: {err}")))
                        .collect::<std::result::Result<Vec<_>, String>>()
                })
            })
            .map(|lane| lane.join().expect("試験の実行処理が異常終了しました"))
    });
    let (mut fresh, mut fixed) = (Vec::new(), Vec::new());
    for lane in results {
        for (new, passing) in lane? {
            fresh.extend(new);
            fixed.extend(passing);
        }
    }
    println!("合計 {} 秒", started.elapsed().as_secs());
    if !fixed.is_empty() {
        println!("成功するようになった試験です。{KNOWN_FAILURES} から外してください。");
        print_failures(&fixed);
    }
    if fresh.is_empty() {
        println!("新しい失敗はありません。");
        return Ok(());
    }
    println!("新しい失敗:");
    print_failures(&fresh);
    Err(format!("新しい失敗が {} 件あります", fresh.len()).into())
}

struct Run<'a> {
    root: &'a Path,
    crates: &'a Crates,
    jobs: &'a Jobs,
    known: &'a BTreeSet<Failure>,
    environment: &'a [(String, String)],
    logs: &'a Path,
    space: &'a Space,
}

impl Run<'_> {
    /// 新しい失敗と、成功するようになった既知の失敗を返す。
    fn test(&self, name: &str) -> Result<(Vec<Failure>, Vec<Failure>)> {
        let clock = Instant::now();
        let selected = self.jobs[name].as_ref();
        let known = || self.known.iter().filter(|(owner, _, _)| owner == name);
        let broken: BTreeSet<_> = known()
            .filter(|(_, _, test)| test == BUILD_FAILURE)
            .filter_map(|(_, target, _)| target.strip_prefix("--test "))
            .collect();
        let serial = SERIAL.contains(&name);
        let invocations = invocations(&self.crates[name], selected, &broken, serial);
        if invocations.is_empty() {
            println!("{name}: 既知のコンパイル失敗だけなので省略しました。");
            return Ok(Default::default());
        }
        let log = self.logs.join(format!("{}.log", name.replace('/', "_")));
        let mut writer = fs::File::create(&log)?;
        let mut report = Report::default();
        for arguments in &invocations {
            self.space.check()?;
            let result = cargo_test(self, name, arguments, &mut writer)?;
            report.passed += result.passed;
            report.failures.extend(result.failures);
        }
        let expected: BTreeSet<_> = known()
            .filter(|(_, _, test)| test != BUILD_FAILURE)
            .filter(|(_, target, _)| {
                selected.is_none_or(|tests| {
                    target
                        .strip_prefix("--test ")
                        .is_some_and(|target| tests.contains(target))
                })
            })
            .map(|(_, target, test)| (target.clone(), test.clone()))
            .collect();
        let named = |(target, test): &(String, String)| (name.into(), target.clone(), test.clone());
        let new: Vec<Failure> = report.failures.difference(&expected).map(named).collect();
        let mut line = format!(
            "{name}: 成功 {}、既知の失敗 {}、新しい失敗 {}（{} 秒）",
            report.passed,
            report.failures.intersection(&expected).count(),
            new.len(),
            clock.elapsed().as_secs()
        );
        if !new.is_empty() {
            line += &format!("\n  ログ: {}", log.display());
        }
        println!("{line}");
        // コンパイルできないと試験が動かないため、直ったとは判断しない。
        let compiled = !report
            .failures
            .iter()
            .any(|(_, test)| test == BUILD_FAILURE);
        let passing = expected
            .difference(&report.failures)
            .filter(|_| compiled)
            .map(named)
            .collect();
        Ok((new, passing))
    }
}

fn print_failures(failures: &[Failure]) {
    for (name, target, test) in failures {
        println!("{name}\t{target}\t{test}");
    }
}

/// 既知のコンパイル失敗を除いて `cargo test` の引数を組み立てる。
/// 文書内の例は互いに状態を共有しないので、直列のクレートでも分けて並列に実行する。
fn invocations(
    item: &Crate,
    selected: Option<&BTreeSet<String>>,
    broken: &BTreeSet<&str>,
    serial: bool,
) -> Vec<Vec<String>> {
    if selected.is_none() && broken.is_empty() && !serial {
        return vec![Vec::new()];
    }
    let mut arguments: Vec<String> = selected
        .unwrap_or(&item.integration_tests)
        .iter()
        .filter(|test| !broken.contains(test.as_str()))
        .flat_map(|test| ["--test".to_owned(), test.clone()])
        .collect();
    let mut result = Vec::new();
    if selected.is_none() {
        arguments.extend(["--bins".into(), "--examples".into()]);
        if item.has_library {
            arguments.push("--lib".into());
            // 文書内の例は、対象を指定すると省かれるので別に実行する。
            result.push(vec!["--doc".into()]);
        }
    }
    if !arguments.is_empty() {
        result.insert(0, arguments);
    }
    result
}

fn cargo_test(
    run: &Run,
    name: &str,
    arguments: &[String],
    log: &mut fs::File,
) -> Result<Report> {
    let (reader, writer) = std::io::pipe()?;
    let mut command = Command::new("cargo");
    command
        .current_dir(run.root)
        .args(["test", "--locked", "--no-fail-fast", "--manifest-path"])
        .arg(format!("{name}/Cargo.toml"))
        .args(arguments)
        .envs(run.environment.iter().map(|(key, value)| (key, value)))
        .env("CARGO_TERM_COLOR", "never")
        .stdin(Stdio::null())
        // 対象の見出しは標準エラー、結果は標準出力に出るため、順序を保って一つにまとめる。
        .stderr(writer.try_clone()?)
        .stdout(writer);
    #[cfg(unix)]
    if env::var_os("RUSTDOC").is_none() {
        command.env("RUSTDOC", run.root.join("dev/xtask/rustdoc-merged.sh"));
    }
    let documentation = arguments.iter().any(|argument| argument == "--doc");
    if SERIAL.contains(&name) && !documentation && env::var_os("RUST_TEST_THREADS").is_none() {
        command.env("RUST_TEST_THREADS", "1");
    }
    let mut child = command.spawn()?;
    drop(command);
    // 空きが尽きた後の失敗は変更の誤りと区別できないため、その前に止める。
    let (finished, watch) = std::sync::mpsc::channel::<()>();
    std::thread::scope(|scope| {
        let output = scope.spawn(move || -> std::io::Result<Parser> {
            let _finished = finished;
            let mut parser = Parser::default();
            for line in BufReader::new(reader).split(b'\n') {
                let line = line?;
                log.write_all(&line)?;
                log.write_all(b"\n")?;
                parser.line(&String::from_utf8_lossy(&line));
            }
            Ok(parser)
        });
        let shortage = loop {
            if let Err(std::sync::mpsc::RecvTimeoutError::Disconnected) =
                watch.recv_timeout(Duration::from_secs(3))
            {
                break None;
            }
            if let Err(err) = run.space.check() {
                child.kill()?;
                break Some(err);
            }
        };
        let parser = output
            .join()
            .expect("試験の出力の読み取りが異常終了しました")?;
        let status = child.wait()?;
        match shortage {
            Some(err) => Err(err),
            None => Ok(parser.finish(status.success())),
        }
    })
}

/// 試験の出力先と、必要な空き。
struct Space {
    directories: BTreeSet<PathBuf>,
    minimum_gib: u64,
}

impl Space {
    fn new(root: &Path, order: &[String]) -> Result<Self> {
        let minimum_gib = match env::var(MINIMUM_FREE_VARIABLE) {
            Ok(value) => value.parse().map_err(|_| {
                format!("{MINIMUM_FREE_VARIABLE} は整数で指定してください: {value}")
            })?,
            Err(_) => MINIMUM_FREE_GIB,
        };
        // 出力先が別のディスクへのリンクでも、実際のディスクを調べる。
        let directories = order
            .iter()
            .filter_map(|name| fs::canonicalize(root.join(name).join("target")).ok())
            .chain([root.to_owned()])
            .collect();
        Ok(Self {
            directories,
            minimum_gib,
        })
    }

    fn check(&self) -> Result<()> {
        if !cfg!(unix) {
            return Ok(());
        }
        let output = Command::new("df")
            .arg("-Pk")
            .args(&self.directories)
            .output()?;
        match shortage(&String::from_utf8_lossy(&output.stdout), self.minimum_gib) {
            None => Ok(()),
            Some((disk, free)) => Err(format!(
                "{disk} の空きが {free} GiB で、下限の {} GiB に足りないため、試験を止めました。\
                 変更の誤りによる失敗ではありません。空きを増やすか、{MINIMUM_FREE_VARIABLE} で下限を変えてください",
                self.minimum_gib
            )
            .into()),
        }
    }
}

/// `df -Pk` の出力から、空きが足りないディスクの場所と空き（GiB）を返す。
fn shortage(output: &str, minimum_gib: u64) -> Option<(String, u64)> {
    output.lines().skip(1).find_map(|line| {
        let mut fields = line.split_whitespace().skip(3);
        let free = fields.next()?.parse::<u64>().ok()? / (1024 * 1024);
        let disk = fields.skip(1).collect::<Vec<_>>().join(" ");
        (free < minimum_gib).then_some((disk, free))
    })
}

/// `cargo test` の出力から、対象ごとの失敗を集める。
#[derive(Default)]
struct Parser {
    report: Report,
    /// 最後に出た `failures:` の一覧。前半の詳細と、後半の名前だけの一覧がある。
    names: Vec<String>,
    listing: bool,
}

impl Parser {
    fn line(&mut self, line: &str) {
        let line = line.trim_end();
        if line == "failures:" {
            self.names.clear();
            self.listing = true;
            return;
        }
        if self.listing {
            if let Some(name) = line.strip_prefix("    ") {
                self.names.push(name.to_owned());
                return;
            }
            self.listing = false;
        }
        if let Some(rest) = line.strip_prefix("test result: ") {
            self.report.passed += rest
                .split_once(". ")
                .and_then(|(_, counts)| counts.split(' ').next()?.parse::<usize>().ok())
                .unwrap_or(0);
        } else if line.starts_with("     Running ") || line.starts_with("   Doc-tests ") {
            self.names.clear();
        } else if let Some(target) = line
            .split_once("failed, to rerun pass `")
            .filter(|(head, _)| head.starts_with("error: "))
            .and_then(|(_, rest)| rest.strip_suffix('`'))
        {
            let target = match target.strip_prefix("-p ") {
                Some(rest) => rest.split_once(' ').map_or(rest, |(_, target)| target),
                None => target,
            };
            let names = std::mem::take(&mut self.names);
            if names.is_empty() {
                self.fail(target, ABNORMAL_EXIT);
            }
            for name in names {
                self.fail(target, &name);
            }
        } else if let Some(rest) = line.strip_prefix("error: could not compile `") {
            let target = rest
                .split_once("` (")
                .and_then(|(_, rest)| rest.split_once(')'))
                .map_or("", |(target, _)| target);
            let mut words = target.split([' ', '"']).filter(|word| !word.is_empty());
            let target = match (words.next(), words.next()) {
                (Some(kind @ ("test" | "bin" | "example")), Some(name)) => {
                    format!("--{kind} {name}")
                }
                (Some("lib"), _) => "--lib".to_owned(),
                _ => rest.split('`').next().unwrap_or(rest).to_owned(),
            };
            self.fail(&target, BUILD_FAILURE);
        }
    }

    fn fail(&mut self, target: &str, test: &str) {
        self.report.failures.insert((target.into(), test.into()));
    }

    fn finish(mut self, success: bool) -> Report {
        // 依存関係の解決など、試験の前に止まった失敗を成功扱いしない。
        if !success && self.report.failures.is_empty() {
            self.fail("cargo", BUILD_FAILURE);
        }
        self.report
    }
}

fn parse_known(text: &str) -> Result<BTreeSet<Failure>> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.is_empty() && !line.starts_with('#'))
        .map(|(index, line)| {
            let fields: Vec<_> = line.split('\t').collect();
            match fields[..] {
                [name, target, test] => Ok((name.into(), target.into(), test.into())),
                _ => Err(format!(
                    "{KNOWN_FAILURES}:{} はタブ区切りの3列ではありません",
                    index + 1
                )
                .into()),
            }
        })
        .collect()
}

/// macOS では導入スクリプトの設定を使う。設定済みの環境や、ほかの OS では何もしない。
fn toolchain_environment(root: &Path) -> Vec<(String, String)> {
    if !cfg!(all(target_os = "macos", target_arch = "aarch64"))
        || env::var_os("LLVM_CONFIG").is_some()
    {
        return Vec::new();
    }
    // 引用された値をシェルに解釈させ、変数ごとに受け取る。
    let script = r#"values=$(bash dev/toolchains/setup-macos-toolchain.sh --env) || exit 1
eval "$values"
for name in PATH LLVM_CONFIG CC CXX PCRE2_PREFIX SDKROOT; do printf '%s=%s\n' "$name" "${!name}"; done"#;
    match Command::new("bash")
        .current_dir(root)
        .args(["-c", script])
        .output()
    {
        Ok(output) if output.status.success() => String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect(),
        Ok(output) => {
            println!(
                "注意: ツールチェーンを設定できません。AOT の試験は失敗することがあります。{}",
                String::from_utf8_lossy(&output.stderr).trim()
            );
            Vec::new()
        }
        Err(err) => {
            println!("注意: ツールチェーンを設定できません。{err}");
            Vec::new()
        }
    }
}

/// 試験がビルド済みと仮定する実行ファイルとライブラリを用意する。
fn prepare(root: &Path, jobs: &Jobs, environment: &[(String, String)]) -> Result<()> {
    let needs = |names: &[&str]| names.iter().any(|name| jobs.contains_key(*name));
    if cfg!(windows) {
        if needs(NEEDS_NATIVE) {
            println!("注意: Windows ではランタイムと実行ファイルを先に用意してください。");
        }
        return Ok(());
    }
    let mut commands: Vec<(&str, Vec<&str>)> = Vec::new();
    if needs(NEEDS_NATIVE) {
        let fixture = if cfg!(target_os = "macos") {
            "build/libreml_ffi_test_fixture.dylib"
        } else {
            "build/libreml_ffi_test_fixture.so"
        };
        commands.push(("make", vec!["-C", "runtime/native", "runtime", fixture]));
    }
    if needs(NEEDS_BINARIES) {
        for (name, targets) in [
            ("runtime/Cargo.toml", &[][..]),
            ("compiler/frontend/Cargo.toml", &["--bins"][..]),
            (
                "compiler/backend/llvm/Cargo.toml",
                &["--bin", "reml_backend"][..],
            ),
            ("tools/reml/Cargo.toml", &["--bins"][..]),
        ] {
            let mut arguments = vec!["build", "--quiet", "--locked", "--manifest-path", name];
            arguments.extend(targets);
            commands.push(("cargo", arguments));
        }
    }
    for (program, arguments) in commands {
        println!("準備: {program} {}", arguments.join(" "));
        let output = Command::new(program)
            .current_dir(root)
            .args(&arguments)
            .envs(environment.iter().map(|(key, value)| (key, value)))
            .stdin(Stdio::null())
            .output()?;
        if !output.status.success() {
            std::io::stderr().write_all(&output.stderr)?;
            return Err(format!("{program} {} が失敗しました", arguments.join(" ")).into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crates() -> Crates {
        let item = |dependencies: &[&str], dev: &[&str], tests: &[&str]| Crate {
            dependencies: dependencies.iter().map(|name| name.to_string()).collect(),
            dev_dependencies: dev.iter().map(|name| name.to_string()).collect(),
            integration_tests: tests.iter().map(|name| name.to_string()).collect(),
            grouped_tests: BTreeMap::new(),
            has_library: true,
            own_lock: false,
        };
        BTreeMap::from([
            ("lib/a".to_owned(), item(&[], &[], &["basic"])),
            ("lib/b".to_owned(), item(&["lib/a"], &[], &["samples"])),
            ("app".to_owned(), item(&["lib/b"], &[], &[])),
            ("checker".to_owned(), item(&[], &["lib/a"], &[])),
            ("on_checker".to_owned(), item(&["checker"], &[], &[])),
        ])
    }

    fn references() -> References {
        let crates = crates();
        let mut references = References::default();
        references.add(
            "lib/b",
            &crates["lib/b"],
            "lib/b/tests/samples.rs",
            r#"let path = format!("{root}/tests/data/{name}");"#,
        );
        references.add(
            "lib/a",
            &crates["lib/a"],
            "lib/a/src/table.rs",
            r#"
include_str!("../../../spec/table.json")
#[cfg(test)]
mod tests {
    include_str!("../../../docs/table.md")
}
"#,
        );
        references
    }

    fn jobs(path: &str, direct: bool) -> Vec<String> {
        select(&crates(), &references(), &[path.to_owned()].into(), direct)
            .jobs
            .into_iter()
            .map(|(name, tests)| match tests {
                None => name,
                Some(tests) => {
                    format!("{name}:{}", tests.into_iter().collect::<Vec<_>>().join(","))
                }
            })
            .collect()
    }

    #[test]
    fn ソースの変更は利用側へ伝わる() {
        // checker は開発用の依存だけなので、その利用側は対象にしない。
        assert_eq!(
            jobs("lib/a/src/lib.rs", false),
            ["app", "checker", "lib/a", "lib/b"]
        );
        assert_eq!(jobs("lib/a/src/lib.rs", true), ["lib/a"]);
    }

    #[test]
    fn 試験の変更はその試験だけを選ぶ() {
        assert_eq!(jobs("lib/a/tests/basic.rs", false), ["lib/a:basic"]);
        assert_eq!(jobs("lib/a/tests/common/mod.rs", false), ["lib/a"]);
        assert_eq!(jobs("lib/a/tests/deleted.rs", false), [""; 0]);
    }

    #[test]
    fn まとめた試験は読み込む側を選ぶ() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("tests/groups")).unwrap();
        fs::write(
            root.path().join("tests/groups/all.rs"),
            "#[path = \"../one.rs\"]\nmod one;\n",
        )
        .unwrap();
        let document =
            toml::from_str("[[test]]\nname = \"all\"\npath = \"tests/groups/all.rs\"").unwrap();
        let item = Crate {
            grouped_tests: grouped_tests(root.path(), &document).unwrap(),
            ..Crate::default()
        };
        assert_eq!(item.test_target("one.rs"), Some("all"));
        assert_eq!(item.test_target("groups/all.rs"), Some("all"));
        assert_eq!(item.test_target("two.rs"), None);
    }

    #[test]
    fn 外部の入力は読む側を選ぶ() {
        assert_eq!(jobs("tests/data/case/input.txt", false), ["lib/b:samples"]);
        assert_eq!(jobs("spec/table.json", true), ["lib/a"]);
        assert_eq!(
            jobs("spec/table.json", false),
            ["app", "checker", "lib/a", "lib/b"]
        );
        // ソース末尾の単体試験だけが読む入力は、利用側へ伝えない。
        assert_eq!(jobs("docs/table.md", false), ["lib/a"]);
        let selection = select(
            &crates(),
            &references(),
            &["unknown.bin".to_owned()].into(),
            false,
        );
        assert!(selection.jobs.is_empty() && selection.notes.len() == 1);
    }

    #[test]
    fn 依存先を先に実行する() {
        let crates = crates();
        let jobs = crates.keys().map(|name| (name.clone(), None)).collect();
        let order = execution_order(&crates, &jobs);
        let position = |name: &str| order.iter().position(|item| item == name).unwrap();
        assert!(position("lib/a") < position("lib/b") && position("lib/b") < position("app"));
    }

    fn parse(output: &str, success: bool) -> Report {
        let mut parser = Parser::default();
        output.lines().for_each(|line| parser.line(line));
        parser.finish(success)
    }

    #[test]
    fn 空きの足りないディスクを見つける() {
        let output = "Filesystem 1024-blocks Used Available Capacity Mounted on\n\
             /dev/disk1 500000000 1 104857600 1% /\n\
             /dev/disk2 500000000 1 7340032 99% /mnt/Work Disk\n";
        assert_eq!(shortage(output, 7), None);
        assert_eq!(shortage(output, 8), Some(("/mnt/Work Disk".into(), 7)));
    }

    #[test]
    fn 失敗の種類を区別して集める() {
        let report = parse(
            r#"     Running unittests src/lib.rs (target/debug/deps/a-1)
test one ... ok
test two ... FAILED

failures:

---- two stdout ----
    indented output

failures:
    two

test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out
error: test failed, to rerun pass `-p a --lib`
     Running tests/crash.rs (target/debug/deps/crash-1)
error: test failed, to rerun pass `--test crash`
   Doc-tests a
failures:
    src/lib.rs - example (line 3)

test result: FAILED. 2 passed; 1 failed; 0 ignored
error: doctest failed, to rerun pass `--doc`
error: 3 targets failed:"#,
            false,
        );
        let expected = [
            ("--lib", "two"),
            ("--test crash", ABNORMAL_EXIT),
            ("--doc", "src/lib.rs - example (line 3)"),
        ];
        assert_eq!(report.passed, 3);
        assert_eq!(
            report.failures,
            expected.map(|(a, b)| (a.into(), b.into())).into()
        );
    }

    #[test]
    fn 試験の前に止まった失敗を見逃さない() {
        let report = parse(
            "error: could not compile `a` (test \"broken\") due to 1 previous error",
            false,
        );
        assert!(report
            .failures
            .contains(&("--test broken".into(), BUILD_FAILURE.into())));
        let report = parse(
            "error: could not compile `a` (bin \"tool\" test) due to 1 previous error\n\
             error: could not compile `a` (lib test) due to 1 previous error\n\
             error: could not compile `b` (build script) due to 1 previous error",
            false,
        );
        let targets: Vec<_> = report.failures.iter().map(|(target, _)| target).collect();
        assert_eq!(targets, ["--bin tool", "--lib", "b"]);
        assert_eq!(
            parse("error: failed to select a version", false)
                .failures
                .len(),
            1
        );
        assert!(parse("", true).failures.is_empty());
    }

    #[test]
    fn 既知のコンパイル失敗を引数から外す() {
        let crates = crates();
        let item = &crates["lib/a"];
        assert_eq!(
            invocations(item, None, &BTreeSet::new(), false),
            [Vec::<String>::new()]
        );
        assert_eq!(
            invocations(item, None, &["basic"].into(), false),
            [vec!["--bins", "--examples", "--lib"], vec!["--doc"]]
        );
        let selected = BTreeSet::from(["basic".to_owned()]);
        assert_eq!(
            invocations(item, Some(&selected), &BTreeSet::new(), false),
            [vec!["--test", "basic"]]
        );
        assert!(invocations(item, Some(&selected), &["basic"].into(), false).is_empty());
        // 直列のクレートでは、文書内の例を分ける。
        assert_eq!(
            invocations(item, None, &BTreeSet::new(), true),
            [
                vec!["--test", "basic", "--bins", "--examples", "--lib"],
                vec!["--doc"]
            ]
        );
    }

    #[test]
    fn 既定の機能で動かない統合試験を外す() {
        let document = toml::from_str(
            r#"
            [features]
            default = ["io"]
            io = ["path"]
            path = []
            wasm = []
            [[test]]
            name = "plain"
            [[test]]
            name = "implied"
            required-features = ["path"]
            [[test]]
            name = "optional"
            required-features = ["io", "wasm"]
            "#,
        )
        .unwrap();
        let directory = Path::new("存在しないディレクトリ");
        assert_eq!(
            integration_tests(directory, &document).unwrap(),
            BTreeSet::from(["plain".to_owned(), "implied".to_owned()])
        );
    }

    #[test]
    fn 登録された既知の失敗は対象を指している() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let crates = load_crates(&root).unwrap();
        let text = fs::read_to_string(root.join(KNOWN_FAILURES)).unwrap();
        for (name, target, _) in parse_known(&text).unwrap() {
            let item = crates
                .get(&name)
                .unwrap_or_else(|| panic!("未登録のクレート {name}"));
            if let Some(test) = target.strip_prefix("--test ") {
                assert!(item.integration_tests.contains(test), "{name} {test}");
            }
        }
        assert!(parse_known("a\tb").is_err());
    }
}
