//! モジュールの検査結果を、次の検査で使い回す。
//!
//! 型検査の1回の呼び出しに渡す入力のすべてからハッシュを作り、それを鍵として結果の全体を保存する。
//! 入力には、ほかのモジュールの検査で決まった型・効果・実装も入る。このため、間接に取り込んだ
//! モジュールの変更も鍵に現れ、本体だけの変更なら、取り込む側の結果はそのまま使える。
//!
//! 保存は速さのためだけにある。読めない保存は消して、検査し直す。

use std::cell::Cell;
use std::collections::HashMap;
use std::convert::Infallible;
use std::fmt::{self, Debug};
use std::fs;
use std::hash::{DefaultHasher, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{
    super::{
        ConstrainedFunctionLowering, ImportedFunction, SourceCallableContracts,
        SourceCollectorLinkage, SourceTypeImports,
    },
    Module, TypecheckConfig, TypecheckDriver, TypecheckReport,
};
use crate::private_fields::with_private_fields;

const FORMAT_VERSION: u32 = 2;
const MANIFEST_FILE: &str = "complete.json";
const REPORT_FILE: &str = "report.json";
/// これより深く入れ子になった結果は保存しない。読み戻しは、入れ子の深さだけスタックを使う。
const MAX_NESTING: usize = 512;

/// 保存を整理する間隔。整理するのは、新しい結果を保存したときだけ。
const PRUNE_INTERVAL: Duration = Duration::from_secs(60 * 60);
/// これより長く使っていない保存を消す。
const MAX_UNUSED: Duration = Duration::from_secs(14 * 24 * 60 * 60);
/// 残した保存の合計がこれを超えたら、最後に使ったのが古いものから消す。
const MAX_TOTAL_BYTES: u64 = 512 * 1024 * 1024;
/// 使った時刻を書き直す間隔。
const TOUCH_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
const PRUNE_MARKER: &str = "last-prune";
const TEMPORARY_PREFIX: &str = ".tmp-";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format_version: u32,
    key: String,
    /// 書きかけや破損を見つけるための値。鍵が処理系を含むので、処理系ごとに決まればよい。
    checksum: u64,
    created_unix_seconds: u64,
}

enum Lookup<T> {
    Hit(T),
    Miss,
    Corrupt,
}

/// 鍵ごとに1つのフォルダへ、検査結果を保存する。
struct ReportStore {
    modules: PathBuf,
}

impl ReportStore {
    fn new(root: &Path) -> Self {
        Self {
            modules: root.join("modules").join("v1"),
        }
    }

    fn load<T: serde::de::DeserializeOwned>(&self, key: &str) -> Lookup<T> {
        let entry = self.modules.join(key);
        let manifest = match fs::read(entry.join(MANIFEST_FILE)) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound && !entry.exists() => {
                return Lookup::Miss;
            }
            Err(_) => return Lookup::Corrupt,
        };
        let restore = || {
            let manifest = serde_json::from_slice::<Manifest>(&manifest).ok()?;
            let report = fs::read(entry.join(REPORT_FILE)).ok()?;
            let intact = manifest.format_version == FORMAT_VERSION
                && manifest.key == key
                && manifest.checksum == checksum(&report);
            intact.then(|| from_json(&report)).flatten()
        };
        let Some(report) = restore() else {
            return Lookup::Corrupt;
        };
        self.touch(&entry.join(MANIFEST_FILE));
        Lookup::Hit(report)
    }

    /// 使った時刻を、マニフェストの更新時刻に残す。できなくても、早く消えるだけで済む。
    fn touch(&self, manifest: &Path) {
        if age(manifest).is_some_and(|age| age > TOUCH_INTERVAL) {
            let _ = fs::File::options()
                .write(true)
                .open(manifest)
                .and_then(|file| file.set_modified(SystemTime::now()));
        }
    }

    /// 前の整理から時間がたっていれば、古い保存を消す。
    fn prune_if_due(&self) {
        let marker = self.modules.join(PRUNE_MARKER);
        if age(&marker).is_some_and(|age| age < PRUNE_INTERVAL) {
            return;
        }
        // 先に印を付け、同時に動くほかの処理が同じ整理を始めないようにする。
        if fs::write(&marker, "").is_ok() {
            self.prune(MAX_UNUSED, MAX_TOTAL_BYTES);
        }
    }

    fn prune(&self, max_unused: Duration, max_total_bytes: u64) {
        let Ok(folders) = fs::read_dir(&self.modules) else {
            return;
        };
        let mut entries = Vec::new();
        for folder in folders.flatten() {
            let path = folder.path();
            if !path.is_dir() {
                continue;
            }
            if folder.file_name().to_string_lossy().starts_with(TEMPORARY_PREFIX) {
                // 途中で止まった処理が残したもの。書いている最中のものは新しい。
                if age(&path).is_some_and(|age| age > PRUNE_INTERVAL) {
                    let _ = fs::remove_dir_all(path);
                }
                continue;
            }
            let unused = age(&path.join(MANIFEST_FILE)).unwrap_or(Duration::MAX);
            let size = fs::metadata(path.join(REPORT_FILE)).map_or(0, |file| file.len());
            entries.push((unused, size, path));
        }
        entries.sort();
        let mut total = 0;
        for (unused, size, path) in entries {
            total += size;
            if unused > max_unused || total > max_total_bytes {
                let _ = fs::remove_dir_all(path);
            }
        }
    }

    /// 完成したフォルダを1回の名前の変更で置く。書きかけや、同時に書いた別の結果とは混ざらない。
    fn publish(&self, key: &str, report: &[u8]) -> io::Result<()> {
        fs::create_dir_all(&self.modules)?;
        let temporary = tempfile::Builder::new()
            .prefix(TEMPORARY_PREFIX)
            .tempdir_in(&self.modules)?;
        fs::write(temporary.path().join(REPORT_FILE), report)?;
        let manifest = Manifest {
            format_version: FORMAT_VERSION,
            key: key.to_owned(),
            checksum: checksum(report),
            created_unix_seconds: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        };
        fs::write(
            temporary.path().join(MANIFEST_FILE),
            serde_json::to_vec(&manifest)?,
        )?;
        match fs::rename(temporary.path(), self.modules.join(key)) {
            Err(_) if self.modules.join(key).is_dir() => Ok(()),
            result => result,
        }
    }

    /// 読めない保存を消す。ほかの処理が同時に読んでいても、その処理は検査し直すだけで済む。
    fn discard(&self, key: &str) {
        let _ = fs::remove_dir_all(self.modules.join(key));
    }
}

/// 最後の更新からの時間。時計が戻っていれば0とみなす。
fn age(path: &Path) -> Option<Duration> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    Some(modified.elapsed().unwrap_or_default())
}

#[cfg(test)]
thread_local! {
    /// このスレッドで閉じた `ReportCache` の、使えた数、なかった数、壊れていた数の合計。
    static TOTALS: Cell<(usize, usize, usize)> = const { Cell::new((0, 0, 0)) };
}

#[cfg(test)]
impl Drop for ReportCache {
    fn drop(&mut self) {
        let (hits, misses, corrupt) = TOTALS.get();
        TOTALS.set((
            hits + self.hits.get(),
            misses + self.misses.get(),
            corrupt + self.corrupt.get(),
        ));
    }
}

/// 1つのソースの集合を検査する間の、保存の使い方。
pub(super) struct ReportCache {
    store: ReportStore,
    /// どのモジュールの入力にも共通する部分のハッシュ。
    context: String,
    trace: bool,
    hits: Cell<usize>,
    misses: Cell<usize>,
    corrupt: Cell<usize>,
}

impl ReportCache {
    /// 設定に保存先がなければ `None`。
    pub(super) fn open(
        config: &TypecheckConfig,
        shared: impl FnOnce(&mut Fingerprint),
    ) -> Option<Self> {
        let store = ReportStore::new(config.incremental_cache_dir.as_deref()?);
        let mut context = Fingerprint::new(config)?;
        shared(&mut context);
        Some(Self {
            store,
            context: context.finish(),
            trace: config.trace_enabled
                || std::env::var_os("REML_INCREMENTAL_CACHE_STATS").is_some(),
            hits: Cell::new(0),
            misses: Cell::new(0),
            corrupt: Cell::new(0),
        })
    }

    /// 保存があればそれを返し、なければ `infer` の結果を保存して返す。
    fn reuse<T, E>(
        &self,
        key: &str,
        storable: impl FnOnce(&T) -> bool,
        infer: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, E>
    where
        T: Serialize + serde::de::DeserializeOwned,
    {
        match self.store.load(key) {
            Lookup::Hit(report) => {
                count(&self.hits);
                return Ok(report);
            }
            Lookup::Miss => count(&self.misses),
            Lookup::Corrupt => {
                count(&self.corrupt);
                self.store.discard(key);
            }
        }
        let report = infer()?;
        if storable(&report) {
            if let Some(bytes) = to_json(&report) {
                // 保存できなくても、検査の結果は変わらない。
                if self.store.publish(key, &bytes).is_ok() {
                    self.store.prune_if_due();
                }
            }
        }
        Ok(report)
    }

    /// 内蔵モジュールの構文木を使い回す。入力は、共通の部分だけで決まる。
    pub(super) fn reuse_syntax(&self, parse: impl FnOnce() -> Module) -> Module {
        let parsed = self.reuse(
            &self.context,
            // この2つは構文木の JSON に書かれない。
            |module: &Module| {
                module.cfg_exclusions.is_empty() && module.inserted_delimiters.is_empty()
            },
            || Ok(parse()),
        );
        infallible(parsed)
    }

    /// 内蔵モジュールの検査結果をまとめて使い回す。入力は、共通の部分だけで決まる。
    pub(super) fn reuse_all<E>(
        &self,
        infer: impl FnOnce() -> Result<Vec<TypecheckReport>, E>,
    ) -> Result<Vec<TypecheckReport>, E> {
        self.reuse(
            &self.context,
            |reports| reports.iter().all(TypecheckReport::is_unlinked),
            infer,
        )
    }

    pub(super) fn report_statistics(&self, label: &str) {
        if self.trace {
            eprintln!(
                "[INCCACHE] {label} hit={} miss={} corrupt={}",
                self.hits.get(),
                self.misses.get(),
                self.corrupt.get()
            );
        }
    }
}

fn infallible<T>(result: Result<T, Infallible>) -> T {
    match result {
        Ok(value) => value,
        Err(never) => match never {},
    }
}

fn count(counter: &Cell<usize>) {
    counter.set(counter.get() + 1);
}

/// 1つのモジュールを検査する。`cache` に同じ入力の結果があれば、検査せずに返す。
pub(super) fn infer_module(
    cache: Option<&ReportCache>,
    module: &Module,
    config: &TypecheckConfig,
    allocation: &[ImportedFunction],
    imports: SourceTypeImports<'_>,
) -> TypecheckReport {
    let infer = || {
        TypecheckDriver::infer_module_with_source_imports(Some(module), config, allocation, imports)
    };
    // エディターの問い合わせは、検査の途中で参照を集めるので、検査を省けない。
    let editor =
        imports.editor_type_references.is_some() || imports.editor_local_references.is_some();
    match cache.filter(|_| !editor) {
        Some(cache) => infallible(cache.reuse(
            &module_key(&cache.context, module, allocation, imports),
            TypecheckReport::is_unlinked,
            || Ok(infer()),
        )),
        None => infer(),
    }
}

/// 検査に渡す入力のすべてから作る鍵。
///
/// 欄を分解して受け取り、入力を増やしたときに、ここへの追加を忘れるとコンパイルできないようにする。
fn module_key(
    context: &str,
    module: &Module,
    allocation: &[ImportedFunction],
    imports: SourceTypeImports<'_>,
) -> String {
    let SourceTypeImports {
        module_path,
        embedded,
        function_signatures,
        extern_signatures,
        function_defaults,
        values,
        comptime_values,
        pattern_constants,
        builtin_reexports,
        type_reexports,
        // 集合に共通の入力なので、`context` に入っている。
        source_types: _,
        source_array_lengths,
        trait_names,
        trait_implementations,
        collectors,
        callable_contracts,
        // 依存パッケージの内容と、それを選ぶ `use` は `context` に入っている。
        package_items,
        package_environment,
        editor_type_references: _,
        editor_local_references: _,
        cfg_exclusions,
    } = imports;
    let mut key = Fingerprint(Sha256::new());
    key.debug("context", &context);
    key.debug("path", &module_path);
    key.debug("embedded", &embedded);
    key.debug("module", module);
    key.debug(
        "allocation",
        &allocation
            .iter()
            .map(|import| {
                (
                    &import.public_name,
                    &import.scheme,
                    import.allocation_summary,
                    &import.definition,
                )
            })
            .collect::<Vec<_>>(),
    );
    key.map("functions", function_signatures);
    key.map("externs", extern_signatures);
    key.map("defaults", function_defaults);
    key.map("values", values);
    key.map("comptime", comptime_values);
    key.map("patterns", pattern_constants);
    key.map("builtin reexports", builtin_reexports);
    key.map("type reexports", type_reexports);
    key.map("array lengths", source_array_lengths);
    if let Some(names) = trait_names {
        key.debug("trait declarations", &names.declarations);
        key.map("trait identities", Some(&names.identities));
        key.map("trait arities", Some(&names.bound_arities));
    }
    if let Some(implementations) = trait_implementations {
        key.json("implementations", implementations);
    }
    if let Some(SourceCollectorLinkage {
        module_path,
        candidates,
        functions,
    }) = collectors
    {
        key.debug("collector path", &module_path);
        key.debug("collector candidates", &candidates);
        let functions = functions
            .iter()
            .map(|(name, function)| (name.clone(), LoweringInputs(function)))
            .collect();
        key.map("collector functions", Some(&functions));
    }
    if let Some(SourceCallableContracts {
        definitions,
        returned,
        generalizable_results,
        must_use,
    }) = callable_contracts
    {
        key.map("definitions", Some(definitions));
        key.map("returned", Some(returned));
        key.debug("generalizable", &generalizable_results);
        key.map("must use", Some(must_use));
    }
    key.debug(
        "package",
        &(
            package_items.is_some(),
            package_environment.map(|package| {
                let current = package.current;
                (
                    current.package_id,
                    current.module_path,
                    current.diagnose_dependency_overlaps,
                )
            }),
        ),
    );
    key.debug("cfg", &cfg_exclusions);
    key.finish()
}

/// 辞書を受け取る関数について、呼び出し側の検査に渡す情報。
struct LoweringInputs<'a>(&'a ConstrainedFunctionLowering);

impl Debug for LoweringInputs<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ConstrainedFunctionLowering {
            dict_params,
            source_params,
            return_type,
            forwarded_dict_params,
            proof_impls,
            // 呼び出す側の関数ごとに作る表。取り込む時点では空。
            slots: _,
            alias_of,
            shadowed,
            implements,
            method,
            conditional,
        } = self.0;
        (dict_params, source_params, return_type).fmt(formatter)?;
        (forwarded_dict_params, proof_impls, alias_of, shadowed).fmt(formatter)?;
        (implements, method, conditional).fmt(formatter)
    }
}

/// 検査の入力から作るハッシュ。
pub(super) struct Fingerprint(Sha256);

impl Fingerprint {
    /// 処理系と設定から始める。処理系を見分けられなければ `None`。
    fn new(config: &TypecheckConfig) -> Option<Self> {
        let mut result = Self(Sha256::new());
        result.debug("format", &FORMAT_VERSION);
        result.debug("compiler", &compiler_identity()?);
        result.json("config", config);
        result.debug(
            "comptime",
            &(
                config
                    .comptime_evaluator
                    .as_ref()
                    .map(|evaluator| evaluator.version),
                config.comptime_cache.as_ref().map(|cache| &cache.target),
            ),
        );
        Some(result)
    }

    /// 欄の名前と長さを挟み、隣り合う値の境目を区別する。
    fn field(&mut self, name: &str, write: impl FnOnce(&mut HashWriter<'_>)) {
        self.0.update(name.as_bytes());
        self.0.update([0]);
        let mut writer = HashWriter {
            hash: &mut self.0,
            length: 0,
        };
        write(&mut writer);
        let length = writer.length;
        self.0.update(length.to_le_bytes());
    }

    pub(super) fn debug<T: Debug + ?Sized>(&mut self, name: &str, value: &T) {
        self.field(name, |writer| {
            fmt::Write::write_fmt(writer, format_args!("{value:?}"))
                .expect("ハッシュへの書き込みは失敗しない");
        });
    }

    /// 表は名前の順に並べる。`HashMap` の順序は、実行するたびに変わる。
    pub(super) fn map<V: Debug>(&mut self, name: &str, map: Option<&HashMap<String, V>>) {
        let Some(map) = map else {
            return;
        };
        let mut entries = map.iter().collect::<Vec<_>>();
        entries.sort_unstable_by_key(|(name, _)| *name);
        self.debug(name, &entries);
    }

    /// 入れ子の中にも表を持つ値。`serde_json::Value` が、表を名前の順に並べる。
    pub(super) fn json<T: Serialize>(&mut self, name: &str, value: &T) {
        let value = with_private_fields(|| serde_json::to_value(value))
            .expect("検査の入力は JSON で表せる");
        self.field(name, |writer| {
            serde_json::to_writer(writer, &value).expect("ハッシュへの書き込みは失敗しない");
        });
    }

    fn finish(self) -> String {
        format!("{:x}", self.0.finalize())
    }
}

struct HashWriter<'a> {
    hash: &'a mut Sha256,
    length: u64,
}

impl fmt::Write for HashWriter<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.hash.update(text.as_bytes());
        self.length += text.len() as u64;
        Ok(())
    }
}

impl io::Write for HashWriter<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.hash.update(bytes);
        self.length += bytes.len() as u64;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// 実行中の処理系を見分ける値。
fn compiler_identity() -> Option<&'static str> {
    static IDENTITY: OnceLock<Option<String>> = OnceLock::new();
    IDENTITY
        .get_or_init(|| file_identity(&std::env::current_exe().ok()?))
        .as_deref()
}

/// 作り直した処理系は、版番号が同じでも別のものとして扱う。
///
/// 実行ファイル全体のハッシュは、短い検査より長くかかるので、置き場所と更新の情報を使う。
fn file_identity(path: &Path) -> Option<String> {
    let path = fs::canonicalize(path).ok()?;
    let metadata = fs::metadata(&path).ok()?;
    let modified = metadata.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    // 更新時刻は書き換えられるが、こちらは内容を置き換えると必ず変わる。
    #[cfg(unix)]
    let change = {
        use std::os::unix::fs::MetadataExt;
        (metadata.ino(), metadata.ctime(), metadata.ctime_nsec())
    };
    #[cfg(not(unix))]
    let change = ();
    Some(format!(
        "{path:?} {} {modified:?} {change:?}",
        metadata.len()
    ))
}

fn checksum(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    hasher.write(bytes);
    hasher.finish()
}

pub(super) fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn to_json<T: Serialize>(value: &T) -> Option<Vec<u8>> {
    let bytes = with_private_fields(|| serde_json::to_vec(value)).ok()?;
    (nesting(&bytes) <= MAX_NESTING).then_some(bytes)
}

fn from_json<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Option<T> {
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    deserializer.disable_recursion_limit();
    T::deserialize(&mut deserializer).ok()
}

/// JSON の入れ子の深さ。
fn nesting(json: &[u8]) -> usize {
    let (mut depth, mut deepest) = (0usize, 0usize);
    let (mut text, mut escaped) = (false, false);
    for byte in json {
        match byte {
            _ if escaped => escaped = false,
            b'\\' if text => escaped = true,
            b'"' => text = !text,
            b'{' | b'[' if !text => {
                depth += 1;
                deepest = deepest.max(depth);
            }
            b'}' | b']' if !text => depth -= 1,
            _ => {}
        }
    }
    deepest
}

#[cfg(test)]
mod tests;
