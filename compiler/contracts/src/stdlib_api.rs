//! Canonical manifest contract for Reml standard APIs.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::OnceLock;

/// Modules that moved to another library layer, with their new names.
///
/// The old names are not aliases. They exist only so that a diagnostic can name the replacement.
const MOVED_MODULES: &[(&str, &str)] = &[
    ("official.net", "std.net"),
    // `array` comes first: the other operations move next to it.
    ("official.math.array", "std.math.array"),
    ("official.math", "std.math.array"),
    ("official.text", "std.text"),
    ("profile.audio", "std.audio"),
    ("profile.gpu", "std.gpu"),
    ("profile.gui", "std.gui.native"),
    ("profile.media", "std.image"),
    ("profile.net", "std.net"),
    ("profile.service.form", "std.net.http.server"),
    ("profile.service.http", "std.net.http.server"),
    ("profile.service", "std.net.http.server"),
    ("profile.system", "std.os"),
    ("std.errors.option", "base.builtin.option"),
    ("std.errors.result", "base.builtin.result"),
    ("std.identity.uuid.v4", "std.random.uuid.v4"),
    ("std.identity.uuid.v7", "std.random.uuid.v7"),
    ("std.interop.c.pointer", "base.intrinsics"),
    ("std.interop.c", "std.c"),
    ("std.interop.ffi", "std.c.ffi"),
    ("std.interop.resource", "std.c.resource"),
    ("std.interop", "std.c"),
    ("std.collections.array", "base.builtin.array"),
    ("std.collections.buffer", "base.builtin.buffer"),
    ("std.collections.iter", "base.builtin.iter"),
    ("std.collections.list", "base.builtin.list"),
    ("std.collections.map", "base.builtin.map"),
    ("std.collections.read_view", "base.builtin.read_view"),
    ("std.collections.slot", "base.builtin.slot"),
    ("std.concurrency.atomic", "base.intrinsics.atomic"),
    ("std.encode.binary.read", "std.io.binary.read"),
    ("std.encode.binary.write", "std.io.binary.write"),
    ("std.encode.csv", "std.io.csv"),
    ("std.encode.json.read", "std.io.json.read"),
    ("std.encode.json.write", "std.io.json.write"),
    ("std.math.bits", "base.intrinsics.bits"),
    // The longer name comes first: `clamp` stayed in `std.math`.
    ("std.math.checked.clamp", "std.math.checked_clamp"),
    ("std.math.checked", "base.intrinsics.checked"),
    ("std.math.convert", "base.intrinsics.convert"),
    ("std.math.saturating", "base.intrinsics.saturating"),
    ("std.math.wrapping", "base.intrinsics.wrapping"),
    (
        "std.net.socket.tcp.listener.close",
        "std.net.tcp.close_listener",
    ),
    ("std.net.socket.tcp.listener", "std.net.tcp"),
    ("std.net.socket", "std.net"),
    ("std.observability.log", "std.log"),
    ("std.observability", "std.log"),
    ("std.path.exists", "std.io.fs.exists"),
    ("std.path.is_safe_symlink", "std.io.fs.is_safe_symlink"),
    // The declarations in `std.sys.macos` replace the only operation of this module.
    ("std.platform.mac.cocoa.foundation", "std.sys.macos"),
    ("std.platform.posix.process", "std.os.process"),
    ("std.platform.system.daemon", "std.os.daemon"),
    ("std.platform.system.env", "std.os.env"),
    ("std.platform.system.memory", "std.os.memory"),
    ("std.platform.system.process", "std.os.process"),
    ("std.platform.system.signal", "std.os.signal"),
    ("std.system.cli", "std.cli"),
    ("std.system.env", "std.os.env"),
    ("std.system.process", "std.os.process"),
    ("std.system.terminal", "std.os.terminal"),
    ("std.testing", "std.test"),
    (
        "std.text.template.filter_registry",
        "std.text.template.filters",
    ),
    (
        "std.text.template.render_to_string",
        "std.text.template.render",
    ),
];

/// Names that stayed while most of their module moved.
const REMAINING_PATHS: &[&str] = &[
    "std.collections.buffer",
    "std.collections.buffer.max_by_key",
    "std.collections.iter",
    "std.collections.iter.chunks",
    "std.collections.iter.collect_set",
    "std.collections.iter.collect_table",
    "std.collections.iter.max_with_key",
    "std.collections.iter.windows",
    "std.collections.list",
    "std.collections.list.sort_by",
];

/// Returns the new spelling of `path` if its module moved to another library layer.
pub fn moved_library_path(path: &str) -> Option<String> {
    if REMAINING_PATHS.contains(&path) {
        return None;
    }
    MOVED_MODULES.iter().find_map(|(old, new)| {
        let rest = path.strip_prefix(old)?;
        (rest.is_empty() || rest.starts_with('.')).then(|| format!("{new}{rest}"))
    })
}

/// Returns whether `path` names an operation on C object pointers.
///
/// These operations are declared in `base.intrinsics` itself. Its submodules hold operations that
/// run on more targets.
pub fn is_pointer_intrinsic(path: &str) -> bool {
    path.strip_prefix("base.intrinsics.")
        .is_some_and(|operation| !operation.contains('.'))
}

// Names removed from the contract. They must not regain an executable identity.
const RETIRED_CLOCK_OPERATIONS: [&str; 2] = ["std.time.monotonic_now", "std.time.timestamp_now"];

const RETIRED_COLLECTION_OPERATIONS: &[(&str, &str)] = &[
    (
        "base.builtin.iter.collect_vec",
        "Iter.collect_vec は廃止されました。Iter.collect_buffer に移行してください。",
    ),
    (
        "std.collections.cell.new_cell",
        "Cell.new_cell は廃止されました。Slot(value) に移行してください。",
    ),
    (
        "std.collections.cell.get",
        "Cell.get は廃止されました。slot.value に移行してください。",
    ),
    (
        "std.collections.cell.set",
        "Cell.set は廃止されました。slot.value = value に移行してください。",
    ),
    (
        "std.collections.ref.new_ref",
        "Ref.new_ref は廃止されました。Slot(value) に移行してください。",
    ),
    (
        "std.collections.ref.clone_ref",
        "Ref.clone_ref は廃止されました。所有ハンドルで Slot.share に移行してください。",
    ),
    (
        "std.collections.ref.get",
        "Ref.get は廃止されました。要素型に応じて slot.value、Slot.freeze、Slot.borrow を使ってください。",
    ),
    (
        "std.collections.ref.set",
        "Ref.set は廃止されました。slot.value = value に移行してください。",
    ),
    (
        "std.collections.ref.borrow",
        "Ref.borrow は廃止されました。Slot.borrow に移行してください。",
    ),
    (
        "std.collections.ref.borrow_mut",
        "Ref.borrow_mut は廃止されました。書き込みには &write Slot<T> を使ってください。",
    ),
    (
        "std.collections.vec.new",
        "Vec.new は廃止されました。Buffer([]) に移行してください。",
    ),
    (
        "std.collections.vec.push",
        "Vec.push は廃止されました。Buffer.push に移行し、更新後も元の所有ハンドルを使ってください。",
    ),
    (
        "std.collections.vec.pop",
        "Vec.pop は廃止されました。Buffer.pop に移行してください。",
    ),
    (
        "std.collections.vec.with_capacity",
        "Vec.with_capacity は廃止されました。Buffer.with_capacity に移行してください。",
    ),
    (
        "std.collections.vec.collect_from",
        "Vec.collect_from は廃止されました。Buffer.from_iter の Result を処理してください。",
    ),
    (
        "std.collections.table.to_map",
        "Table.to_map は廃止されました。不変なキーと値のコピーには Table.freeze を使ってください。",
    ),
    (
        "std.collections.table.load_csv",
        "Table.load_csv は廃止されました。std.io.read_text で読んだ文字列を Table.from_csv に渡してください。",
    ),
    (
        "std.collections.table.load_csv_with_header",
        "Table.load_csv_with_header は廃止されました。std.io.read_text で読んだ文字列を Table.from_csv_with_header に渡してください。",
    ),
];

/// 移行前の標準コレクションの呼び出しに対応する診断を返す。
pub fn retired_collection_message(id: StdApiId) -> Option<&'static str> {
    RETIRED_COLLECTION_OPERATIONS
        .iter()
        .find_map(|&(path, message)| (id == StdApiId::from_canonical_path(path)).then_some(message))
}

const RETIRED_TEXT_OPERATIONS: &[(&str, &str)] = &[
    (
        "std.text.as_bytes",
        "Text.as_bytes は std.text.utf8.encode へ移行してください。",
    ),
    (
        "std.text.bytes.from_slice",
        "Bytes.from_slice は std.text.utf8.encode へ移行してください。",
    ),
    (
        "std.text.bytes.decode_utf8",
        "Bytes.decode_utf8 は std.text.utf8.decode へ移行してください。",
    ),
    (
        "std.text.regex.run",
        "Regex.run は廃止されました。位置は Regex.find、グループは Regex.captures で調べてください。",
    ),
    (
        "std.text.regex.run_mode.default",
        "Regex.run_mode.default は廃止されました。Regex.find と Regex.captures には実行モードを渡しません。",
    ),
];

/// 旧名で生成された MIR の診断に使う正準の変換先を返す。
pub fn retired_text_operation_message(id: StdApiId) -> Option<&'static str> {
    RETIRED_TEXT_OPERATIONS
        .iter()
        .find_map(|&(path, message)| (id == StdApiId::from_canonical_path(path)).then_some(message))
}

const RETIRED_ERROR_OPERATIONS: &[(&str, &str)] = &[
    (
        "std.errors.diagnostic.emit",
        "Diag.emit は廃止されました。Diag.render で文字列にし、std.io.eprintln などで出力してください。",
    ),
    (
        "std.errors.diagnostic.new_uuid",
        "Diag.new_uuid は廃止されました。std.random.uuid.v4 で作り、std.identity.uuid.format で文字列にしてください。",
    ),
];

/// 廃止した診断の操作に対応する案内を返す。
pub fn retired_error_operation_message(id: StdApiId) -> Option<&'static str> {
    RETIRED_ERROR_OPERATIONS
        .iter()
        .find_map(|&(path, message)| (id == StdApiId::from_canonical_path(path)).then_some(message))
}

const RETIRED_PARSE_OPERATIONS: &[(&str, &str)] = &[
    (
        "std.parse.keyword_with",
        "Parse.keyword_with は廃止されました。Parse.keyword(space, text) に移行してください。",
    ),
    (
        "std.parse.label_with",
        "Parse.label_with は廃止されました。Parse.label(name, parser) に移行してください。",
    ),
    (
        "std.parse.lexeme_with",
        "Parse.lexeme_with は廃止されました。Parse.lexeme(space, parser) に移行してください。",
    ),
    (
        "std.parse.map_with",
        "Parse.map_with は廃止されました。Parse.map に移行してください。",
    ),
    (
        "std.parse.or_with",
        "Parse.or_with は廃止されました。Parse.or に移行してください。",
    ),
    (
        "std.parse.rule_with",
        "Parse.rule_with は廃止されました。Parse.rule(name, parser) に移行してください。",
    ),
    (
        "std.parse.skip_l_with",
        "Parse.skip_l_with は廃止されました。Parse.skip_l に移行してください。",
    ),
    (
        "std.parse.skip_r_with",
        "Parse.skip_r_with は廃止されました。Parse.skip_r に移行してください。",
    ),
    (
        "std.parse.symbol_with",
        "Parse.symbol_with は廃止されました。Parse.symbol(space, text) に移行してください。",
    ),
    (
        "std.parse.then_with",
        "Parse.then_with は廃止されました。Parse.then に移行してください。",
    ),
    (
        "std.parse.trim_with",
        "Parse.trim_with は廃止されました。Parse.trim(space, parser) に移行してください。",
    ),
    (
        "std.parse.delimited",
        "Parse.delimited は廃止されました。Parse.between に移行してください。",
    ),
    (
        "std.parse.char_where",
        "Parse.char_where は廃止されました。Parse.satisfy に移行してください。",
    ),
    (
        "std.parse.space",
        "Parse.space は廃止されました。Parse.whitespace に移行してください。",
    ),
    (
        "std.parse.preceded",
        "Parse.preceded は廃止されました。Parse.skip_l に移行してください。",
    ),
    (
        "std.parse.terminated",
        "Parse.terminated は廃止されました。Parse.skip_r に移行してください。",
    ),
    (
        "std.parse.padded",
        "Parse.padded は廃止されました。Parse.trim(space, parser) に移行してください。",
    ),
    (
        "std.parse.recover_until",
        "Parse.recover_until は廃止されました。Parse.recover に移行してください。",
    ),
    (
        "std.parse.recovery.panic_until",
        "Parse.recovery.panic_until は廃止されました。Parse.recover_with_context に \"panic\" を渡してください。",
    ),
    (
        "std.parse.recovery.recover_missing",
        "Parse.recovery.recover_missing は廃止されました。Parse.recover_with_insert に移行してください。",
    ),
    (
        "std.parse.fail_error",
        "Parse.fail_error は廃止されました。Parse.fail_with_expectations に移行してください。",
    ),
    (
        "std.parse.numeric_overflow_error",
        "Parse.numeric_overflow_error は廃止されました。Parse.fail_with_expectations に移行してください。",
    ),
    (
        "std.parse.numeric_parse_error",
        "Parse.numeric_parse_error は廃止されました。Parse.fail_with_expectations に移行してください。",
    ),
    (
        "std.parse.parser.cut",
        "Parse.parser.cut は廃止されました。Parse.cut に移行してください。",
    ),
    (
        "std.parse.parser.map",
        "Parse.parser.map は廃止されました。Parse.map に移行してください。",
    ),
    (
        "std.parse.parser.or",
        "Parse.parser.or は廃止されました。Parse.or に移行してください。",
    ),
    (
        "std.parse.parser.pure",
        "Parse.parser.pure は廃止されました。Parse.ok に移行してください。",
    ),
    (
        "std.parse.parser.recover",
        "Parse.parser.recover は廃止されました。Parse.recover に移行してください。",
    ),
    (
        "std.parse.parser.repeat",
        "Parse.parser.repeat は廃止されました。Parse.repeat に移行してください。",
    ),
    (
        "std.parse.parser.then",
        "Parse.parser.then は廃止されました。Parse.then に移行してください。",
    ),
    (
        "std.parse.stream.feed",
        "Parse.stream.feed は廃止されました。Parse.stream.resume に移行してください。",
    ),
    (
        "std.parse.stream.start",
        "Parse.stream.start は廃止されました。Parse.stream.run_stream に移行してください。",
    ),
    (
        "std.parse.stream.status",
        "Parse.stream.status は廃止されました。Parse.stream.state の StreamState を match で調べてください。",
    ),
    (
        "std.parse.stream.status_v2",
        "Parse.stream.status_v2 は廃止されました。Parse.stream.state_v2 の StreamState を match で調べてください。",
    ),
    (
        "std.parse.stream.to_result",
        "Parse.stream.to_result は廃止されました。Parse.stream.state の StreamState を match で調べてください。",
    ),
    (
        "std.parse.stream.to_result_v2",
        "Parse.stream.to_result_v2 は廃止されました。Parse.stream.state_v2 の StreamState を match で調べてください。",
    ),
    (
        "std.parse.stream.rest_v2",
        "Parse.stream.rest_v2 は廃止されました。Parse.stream.state_v2 の StreamState を match で調べてください。",
    ),
    (
        "std.parse.stream.DemandHint",
        "Parse.stream.DemandHint は廃止されました。入力の要求は StreamState.NeedMore で受け取ります。",
    ),
    (
        "std.parse.stream.StreamOutcome",
        "Parse.stream.StreamOutcome は廃止されました。結果は Parse.stream.run_stream で作ります。",
    ),
];

/// 廃止した解析の操作に対応する案内を返す。
pub fn retired_parse_operation_message(id: StdApiId) -> Option<&'static str> {
    RETIRED_PARSE_OPERATIONS
        .iter()
        .find_map(|&(path, message)| (id == StdApiId::from_canonical_path(path)).then_some(message))
}

const RETIRED_CLI_OPERATIONS: &[(&str, &str)] = &[(
    "std.cli.dispatch",
    "Cli.dispatch は廃止されました。Cli.parse(command, argv()) の結果を match で分けてください。",
)];

/// 廃止した引数解析の操作に対応する案内を返す。
pub fn retired_cli_operation_message(id: StdApiId) -> Option<&'static str> {
    RETIRED_CLI_OPERATIONS
        .iter()
        .find_map(|&(path, message)| (id == StdApiId::from_canonical_path(path)).then_some(message))
}

// `std.platform.system.env` had these names. A moved module keeps its operation names, so they are
// looked up in the new module.
const RETIRED_ENV_OPERATIONS: &[(&str, &str)] = &[
    (
        "std.os.env.get_env",
        "Env.get_env は廃止されました。Env.get に移行してください。",
    ),
    (
        "std.os.env.get_temp_dir",
        "Env.get_temp_dir は廃止されました。Env.temp_dir に移行してください。",
    ),
    (
        "std.os.env.remove_env",
        "Env.remove_env は廃止されました。Env.remove に移行してください。",
    ),
    (
        "std.os.env.set_env",
        "Env.set_env は廃止されました。Env.set に移行してください。",
    ),
];

/// 名前を変えた環境変数の操作に対応する案内を返す。
pub fn retired_env_operation_message(id: StdApiId) -> Option<&'static str> {
    RETIRED_ENV_OPERATIONS
        .iter()
        .find_map(|&(path, message)| (id == StdApiId::from_canonical_path(path)).then_some(message))
}

// `std.platform.system.process` and `std.platform.posix.process` had these names.
const RETIRED_PROCESS_OPERATIONS: &[(&str, &str)] = &[
    (
        "std.os.process.collected_output",
        "Process.collected_output は廃止されました。Process.wait_output の結果を使ってください。",
    ),
    (
        "std.os.process.from_child",
        "Process.from_child は廃止されました。子プロセスの型は Child だけになったので、変換は不要です。",
    ),
    (
        "std.os.process.into_child",
        "Process.into_child は廃止されました。子プロセスの型は Child だけになったので、変換は不要です。",
    ),
    (
        "std.os.process.spawn_handle",
        "Process.spawn_handle は廃止されました。Process.command と Process.args で作った Command を Process.spawn に渡してください。",
    ),
    (
        "std.os.process.wait_with_options",
        "Process.wait_with_options は廃止されました。出力を回収するときは Process.wait_output、終了だけを待つときは Process.wait に移行してください。",
    ),
];

/// 廃止したプロセスの操作に対応する案内を返す。
pub fn retired_process_operation_message(id: StdApiId) -> Option<&'static str> {
    RETIRED_PROCESS_OPERATIONS
        .iter()
        .find_map(|&(path, message)| (id == StdApiId::from_canonical_path(path)).then_some(message))
}

const RETIRED_SIGNAL_OPERATIONS: &[(&str, &str)] = &[
    (
        "std.os.signal.from_runtime_info",
        "Signal.from_runtime_info は廃止されました。Signal.receive が届いたシグナルの番号を返します。",
    ),
    (
        "std.os.signal.wait",
        "Signal.wait は廃止されました。Signal.subscribe で購読し、Signal.receive で受け取ってください。",
    ),
];

/// 廃止したシグナルの操作に対応する案内を返す。
pub fn retired_signal_operation_message(id: StdApiId) -> Option<&'static str> {
    RETIRED_SIGNAL_OPERATIONS
        .iter()
        .find_map(|&(path, message)| (id == StdApiId::from_canonical_path(path)).then_some(message))
}

// Both returned the same `File` as the operations of `std.io`.
const RETIRED_IO_OPERATIONS: &[(&str, &str)] = &[
    (
        "std.io.stream.open_reader",
        "std.io.stream.open_reader は廃止されました。std.io.open(path) に移行してください。",
    ),
    (
        "std.io.stream.open_writer",
        "std.io.stream.open_writer は廃止されました。std.io.create(path, options) に移行してください。",
    ),
];

/// 廃止した入出力の操作に対応する案内を返す。
pub fn retired_io_operation_message(id: StdApiId) -> Option<&'static str> {
    RETIRED_IO_OPERATIONS
        .iter()
        .find_map(|&(path, message)| (id == StdApiId::from_canonical_path(path)).then_some(message))
}

const RETIRED_TIME_OPERATIONS: &[(&str, &str)] = &[
    (
        "std.time.duration",
        "std.time.duration は廃止されました。std.time.duration.from_seconds、from_millis、from_micros、from_nanos のどれかに移行してください。結果は Result ではなく Duration です。",
    ),
    (
        "std.time.duration.seconds",
        "std.time.duration.seconds は廃止されました。std.time.duration.from_seconds に移行してください。",
    ),
    (
        "std.time.timer",
        "std.time.timer は廃止されました。時間が来るまで待つときは std.time.deadline.after と std.time.sleep_until を使ってください。",
    ),
];

/// 廃止した時刻の操作に対応する案内を返す。
pub fn retired_time_operation_message(id: StdApiId) -> Option<&'static str> {
    RETIRED_TIME_OPERATIONS
        .iter()
        .find_map(|&(path, message)| (id == StdApiId::from_canonical_path(path)).then_some(message))
}

const RETIRED_NET_OPERATIONS: &[(&str, &str)] = &[
    (
        "std.net.http.try_client",
        "std.net.http.try_client は廃止されました。std.net.http.client に移行してください。設定を調べ、同じ Result を返します。",
    ),
    // `std.net.socket` and `profile.net.local` had these names.
    (
        "std.net.local.bind",
        "Local.bind は廃止されました。接続を受け取る操作がなかったため、代わりの操作はありません。",
    ),
    (
        "std.net.local.connect",
        "Local.connect は廃止されました。読み書きの操作がなかったため、代わりの操作はありません。",
    ),
    (
        "std.net.tcp.listen",
        "Tcp.listen は廃止されました。Tcp.bind(address, options) に移行してください。",
    ),
    (
        "std.net.udp.recv_from",
        "Udp.recv_from は廃止されました。Udp.receive_from(socket, limit, deadline, cancellation) に移行してください。",
    ),
];

/// 廃止したネットワークの操作に対応する案内を返す。
pub fn retired_net_operation_message(id: StdApiId) -> Option<&'static str> {
    RETIRED_NET_OPERATIONS
        .iter()
        .find_map(|&(path, message)| (id == StdApiId::from_canonical_path(path)).then_some(message))
}

/// 廃止した標準の操作の名前に対する案内を返す。移した操作には [`moved_library_path`] を使う。
pub fn retired_operation_message(path: &str) -> Option<&'static str> {
    let id = StdApiId::from_canonical_path(path);
    retired_collection_message(id)
        .or_else(|| retired_text_operation_message(id))
        .or_else(|| retired_error_operation_message(id))
        .or_else(|| retired_parse_operation_message(id))
        .or_else(|| retired_cli_operation_message(id))
        .or_else(|| retired_env_operation_message(id))
        .or_else(|| retired_signal_operation_message(id))
        .or_else(|| retired_process_operation_message(id))
        .or_else(|| retired_io_operation_message(id))
        .or_else(|| retired_time_operation_message(id))
        .or_else(|| retired_net_operation_message(id))
}

/// Owner of the standard I/O effect, distinct from any source-defined `Io` declaration.
pub const STANDARD_IO_EFFECT_OWNER: &str = "stdlib::std.io::Io";

/// Recognizes the source effect operation that delegates to `std.time.sleep`.
pub fn is_time_sleep_effect(operation: &str) -> bool {
    matches!(
        operation,
        "Time::sleep" | "Time.sleep" | "std::time::sleep" | "std.time.sleep"
    )
}

use serde::{Deserialize, Serialize};

use reml_api_ids::StdApiId;
pub use reml_api_ids::{is_library_layer, is_library_path, split_library_path};

/// canonical manifest schema version.
pub const STDLIB_API_MANIFEST_SCHEMA_VERSION: &str = "reml.std-api-manifest/1";

/// Category of a standard API entry.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StdApiCategory {
    Value,
    Type,
    Constructor,
}

/// Standard API availability classes for the initial Wasm target.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StdApiTargetAvailability {
    /// Implemented in the portable guest runtime without a host import.
    Pure,
    /// Requires a WASI 0.2 capability or import.
    WasiP2,
    /// Available only on native targets. Wasm rejects it at compile time.
    NativeOnly,
    /// Rejected at compile time as unsupported in the initial M2 release.
    UnsupportedInitial,
}

impl StdApiTargetAvailability {
    /// Classifies a canonical value path under the initial Wasm target policy.
    pub fn for_source_path(path: &str) -> Option<Self> {
        if !is_library_path(path)
            || RETIRED_CLOCK_OPERATIONS.contains(&path)
            || matches!(
                path,
                "std.parse.stream.continuation" | "std.parse.stream.continuation_v2"
            )
            || RETIRED_COLLECTION_OPERATIONS
                .iter()
                .chain(RETIRED_TEXT_OPERATIONS)
                .chain(RETIRED_ERROR_OPERATIONS)
                .chain(RETIRED_PARSE_OPERATIONS)
                .any(|(retired, _)| *retired == path)
        {
            return None;
        }
        if matches!(path, "std.log.event" | "std.log.field" | "std.log.error") {
            return Some(Self::Pure);
        }
        if crate::stdlib::v3::is_text_float_conversion_operation(path)
            || crate::stdlib::v3::is_text_position_operation(path)
            || crate::stdlib::v3::is_text_utf8_conversion_operation(path)
            || crate::stdlib::v3::parse_stream_terminal_owns_continuation(path)
            || [
                "base.builtin.iter.empty",
                "base.builtin.iter.enumerate",
                "base.builtin.iter.once",
                "base.builtin.iter.try_unfold",
                "std.collections.iter.collect_table",
                "std.collections.table.from_csv",
                "std.collections.table.from_csv_with_header",
                "std.io.buffered",
                "std.io.create",
                "std.io.csv.write_record",
                "std.io.decode_options_default",
                "std.io.decode_stream",
                "std.io.encode_options_default",
                "std.io.encode_stream",
                "std.io.json.read",
                "std.io.json.write",
                "std.io.open",
                "std.io.read_line",
                "std.io.reader_open",
                "std.io.sync_all",
                "std.io.sync_data",
                "std.io.with_lines",
                "std.io.with_stdin_lines",
                "std.io.with_reader",
                "std.io.with_writer",
                "std.io.writer_create",
                "std.io.fs.atomic_replace",
                "std.io.fs.copy_file",
                "std.io.fs.create_dir",
                "std.io.fs.metadata",
                "std.io.fs.move_path",
                "std.io.fs.read_dir",
                "std.io.fs.remove",
                "std.io.fs.temp_dir",
                "std.io.fs.walk",
                "std.io.read_bytes",
                "std.io.read_text",
                "std.io.stream.flush",
                "std.io.stream.close",
                "std.io.stream.read",
                "std.io.stream.read_exact",
                "std.io.stream.write",
                "std.io.stream.write_all",
                "std.io.write_bytes",
                "std.io.write_text",
                "std.io.write_text_with_options",
                "std.io.append_text",
                "std.math.mean",
                "std.math.variance",
                "base.intrinsics.bits.count_ones",
                "base.intrinsics.bits.is_set",
                "base.intrinsics.bits.logical_shift_right",
                "base.intrinsics.bits.lowest_one_mask",
                "base.intrinsics.bits.trailing_zeros",
                "std.math.modular.mul",
                "std.math.modular.pow",
                "std.math.div_ceil",
                "base.builtin.iter.range",
                "base.intrinsics.checked.pow",
                "base.intrinsics.checked.shl",
                "base.intrinsics.checked.shr",
                "std.path.components",
                "std.path.extension",
                "std.path.filename",
                "std.path.is_absolute",
                "std.path.join",
                "std.path.normalize_lexically",
                "std.path.parent",
                "std.path.parse",
                "std.path.resolve_under",
                "std.text.generate",
                "std.text.unicode.find_canonical",
                "std.text.utf8.decoder_lossy",
                "std.time.elapsed",
                "std.time.instant_now",
                "std.time.now",
            ]
            .contains(&path)
            || crate::float_math::complex::Operation::from_path(path).is_some()
            || crate::float_math::scalar::Operation::from_path(path).is_some()
        {
            return Some(Self::UnsupportedInitial);
        }
        if path.starts_with("std.c.")
            || is_pointer_intrinsic(path)
            || path.starts_with("std.os.")
            || path.starts_with("std.audio.")
            || path.starts_with("std.gpu.")
            || path.starts_with("std.gui.native.")
            || path.starts_with("std.image.")
            || path.starts_with("std.net.http.server.")
            || path.starts_with("std.net.tcp.")
            || path.starts_with("std.math.array.")
            || path.starts_with("std.text.template.")
            || path.starts_with("std.net.udp.")
            || matches!(
                path,
                "std.io.watch"
                    | "std.io.watch_with_limits"
                    | "std.io.dispatch_watcher"
                    | "std.io.request_watch_stop"
                    | "std.io.close_watcher"
                    | "std.io.csv.reader"
                    | "std.io.csv.reader_with_mode"
                    | "std.io.csv.read_record"
            )
        {
            return Some(Self::NativeOnly);
        }
        if ["std.io.", "std.path.", "std.time.", "std.db."]
            .iter()
            .any(|prefix| path.starts_with(prefix))
        {
            return Some(Self::WasiP2);
        }
        if [
            "base.intrinsics.atomic.",
            "base.builtin.array.",
            "base.builtin.buffer.",
            "std.collections.buffer.",
            "std.collections.queue.",
            "base.builtin.read_view.",
            "base.builtin.slot.",
            "std.collections.table.",
            "std.concurrency.",
            "std.net.",
            "std.log.",
            "std.test.",
        ]
        .iter()
        .any(|prefix| path.starts_with(prefix))
        {
            return Some(Self::UnsupportedInitial);
        }
        Some(Self::Pure)
    }
}

/// Entry in the canonical manifest.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StdApiEntry {
    pub category: StdApiCategory,
    pub source_path: String,
    /// Stable contract path when it differs from the public source path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity_path: Option<String>,
    pub owner_namespace: String,
    pub runtime_owner: String,
}

impl StdApiEntry {
    /// Returns the path used in contract keys and value IDs.
    pub fn identity_path(&self) -> &str {
        self.identity_path.as_deref().unwrap_or(&self.source_path)
    }

    /// Returns the stable ID of a value entry.
    pub fn id(&self) -> Option<StdApiId> {
        (self.category == StdApiCategory::Value)
            .then(|| StdApiId::from_canonical_path(self.identity_path()))
    }
}

/// Manifest counts by category.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct StdApiManifestCounts {
    pub values: usize,
    pub types: usize,
    pub constructors: usize,
    pub total: usize,
}

/// Complete canonical manifest.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StdApiManifest {
    pub schema_version: String,
    pub source: String,
    pub counts: StdApiManifestCounts,
    pub entries: Vec<StdApiEntry>,
}

/// Loads the checked-in canonical manifest.
pub fn manifest() -> StdApiManifest {
    serde_json::from_str(include_str!("../data/stdlib_api_manifest.json"))
        .expect("checked-in stdlib API manifestはschemaに適合する")
}

/// Returns the stable operation path for a `StdApiId`.
///
/// The library manifest is searched first, then the operations of the locked packages.
pub fn canonical_value_path(id: StdApiId) -> Option<String> {
    if retired_collection_message(id).is_some() || retired_text_operation_message(id).is_some() {
        return None;
    }
    canonical_value_paths()
        .get(&id)
        .map(String::as_str)
        .or_else(|| provider_value_paths().get(&id).map(String::as_str))
        .map(str::to_owned)
}

/// Value paths of the canonical manifest. Interpreters resolve an operation on every call,
/// so the checked-in JSON is parsed only once per process.
fn canonical_value_paths() -> &'static HashMap<StdApiId, String> {
    static PATHS: OnceLock<HashMap<StdApiId, String>> = OnceLock::new();
    PATHS.get_or_init(|| {
        let mut paths = HashMap::new();
        for entry in manifest().entries {
            if entry.category != StdApiCategory::Value {
                continue;
            }
            if let Some(id) = entry.id() {
                paths
                    .entry(id)
                    .or_insert_with(|| entry.identity_path.unwrap_or(entry.source_path));
            }
        }
        paths
    })
}

/// Operations published by the official packages.
fn provider_value_paths() -> &'static HashMap<StdApiId, String> {
    static PATHS: OnceLock<HashMap<StdApiId, String>> = OnceLock::new();
    PATHS.get_or_init(|| {
        crate::stdlib::v3::provider_contracts()
            .flat_map(|(_, _, contract)| &contract.surfaces)
            .filter(|surface| surface.category == crate::stdlib::StdlibCategory::Value)
            .map(|surface| {
                let path = &surface.canonical_path;
                (StdApiId::from_canonical_path(path), path.clone())
            })
            .collect()
    })
}

/// Checks whether the path and ID identify the same value entry in the canonical manifest.
pub fn is_canonical_value_operation(path: &str, id: StdApiId) -> bool {
    canonical_value_path(id).is_some_and(|canonical| canonical == path)
}

/// Validates manifest structure and key and ID uniqueness.
pub fn validate_manifest(manifest: &StdApiManifest) -> Result<(), String> {
    if manifest.schema_version != STDLIB_API_MANIFEST_SCHEMA_VERSION {
        return Err(format!("未対応schema version: {}", manifest.schema_version));
    }
    if manifest.counts.total != manifest.entries.len() {
        return Err("manifest total countがentriesと一致しません".to_string());
    }

    let mut keys = BTreeSet::new();
    let mut ids = BTreeMap::new();
    let mut counts = StdApiManifestCounts {
        values: 0,
        types: 0,
        constructors: 0,
        total: manifest.entries.len(),
    };
    for entry in &manifest.entries {
        let key = format!("{:?}:{}", entry.category, entry.source_path);
        if !keys.insert(key.clone()) {
            return Err(format!("manifest key重複: {key}"));
        }
        match entry.category {
            StdApiCategory::Value => {
                counts.values += 1;
                let id = entry.id().expect("value entryにはIDがある");
                if let Some(previous) = ids.insert(id, entry.source_path.as_str()) {
                    return Err(format!(
                        "StdApiId collision: {previous} / {}",
                        entry.source_path
                    ));
                }
                if !is_library_path(&entry.source_path) {
                    return Err(format!(
                        "value canonical pathが標準ライブラリの層にありません: {}",
                        entry.source_path
                    ));
                }
            }
            StdApiCategory::Type => counts.types += 1,
            StdApiCategory::Constructor => counts.constructors += 1,
        }
    }
    if counts != manifest.counts {
        return Err("manifestの分類別countが一致しません".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retired_clock_names_have_no_executable_identity() {
        for path in RETIRED_CLOCK_OPERATIONS {
            assert_eq!(
                canonical_value_path(StdApiId::from_canonical_path(path)),
                None
            );
            assert_eq!(StdApiTargetAvailability::for_source_path(path), None);
        }
    }

    #[test]
    fn retired_collections_are_absent_from_the_current_contract() {
        for &(path, hint) in RETIRED_COLLECTION_OPERATIONS {
            let id = StdApiId::from_canonical_path(path);
            assert_eq!(retired_collection_message(id), Some(hint));
            assert_eq!(canonical_value_path(id), None);
            assert_eq!(StdApiTargetAvailability::for_source_path(path), None);
        }
    }

    #[test]
    fn retired_text_names_do_not_resolve_to_executable_operations() {
        for &(path, hint) in RETIRED_TEXT_OPERATIONS {
            let id = StdApiId::from_canonical_path(path);
            assert_eq!(retired_text_operation_message(id), Some(hint));
            assert_eq!(canonical_value_path(id), None);
            assert_eq!(StdApiTargetAvailability::for_source_path(path), None);
        }
    }

    #[test]
    fn retired_parse_names_do_not_resolve_to_executable_operations() {
        for &(path, hint) in RETIRED_PARSE_OPERATIONS {
            assert_eq!(retired_operation_message(path), Some(hint));
            assert_eq!(
                canonical_value_path(StdApiId::from_canonical_path(path)),
                None
            );
            assert_eq!(StdApiTargetAvailability::for_source_path(path), None);
        }
    }

    #[test]
    fn checked_in_manifest_is_unique_and_complete() {
        let manifest = manifest();
        assert_eq!(manifest.counts.values, 1_076);
        assert_eq!(manifest.counts.types, 497);
        assert_eq!(manifest.counts.constructors, 563);
        assert_eq!(manifest.counts.total, 2_136);
        validate_manifest(&manifest).expect("canonical manifestは有効であること");
    }

    #[test]
    fn std_math_observed_inventory_matches_the_shared_contract() {
        let manifest = manifest();
        let observed = manifest
            .entries
            .iter()
            .filter(|entry| {
                entry.category == StdApiCategory::Value
                    && entry.source_path.starts_with("std.math.")
            })
            .map(|entry| entry.source_path.clone())
            .collect::<BTreeSet<_>>();
        let authored = crate::stdlib::v3::math_values_catalog_contract()
            .surfaces
            .into_iter()
            .chain(crate::stdlib::v3::math_array_catalog_contract().surfaces)
            .filter(|entry| entry.category == crate::stdlib::StdlibCategory::Value)
            .map(|entry| entry.canonical_path)
            .collect::<BTreeSet<_>>();
        assert_eq!(observed, authored);
        assert_eq!(authored.len(), 60);
    }

    #[test]
    fn storage_operations_do_not_claim_initial_wasm_support() {
        let surfaces = [
            crate::stdlib::v3::builtin_storage_catalog_contract,
            crate::stdlib::v3::collections_buffer_catalog_contract,
            crate::stdlib::v3::collections_queue_catalog_contract,
        ]
        .into_iter()
        .flat_map(|build| build().surfaces);
        for surface in
            surfaces.filter(|surface| surface.category == crate::stdlib::StdlibCategory::Value)
        {
            let path = &surface.canonical_path;
            assert_eq!(
                StdApiTargetAvailability::for_source_path(path),
                Some(StdApiTargetAvailability::UnsupportedInitial),
                "{path}"
            );
        }
    }

    #[test]
    fn all_canonical_values_have_initial_wasm_availability() {
        let manifest = manifest();
        let counts = manifest
            .entries
            .iter()
            .filter(|entry| entry.category == StdApiCategory::Value)
            .fold(BTreeMap::new(), |mut counts, entry| {
                let availability = StdApiTargetAvailability::for_source_path(&entry.source_path)
                    .unwrap_or_else(|| panic!("unclassified std API: {}", entry.source_path));
                *counts.entry(availability).or_insert(0usize) += 1;
                counts
            });
        assert_eq!(counts.values().sum::<usize>(), manifest.counts.values);
        assert_eq!(
            counts,
            BTreeMap::from([
                (StdApiTargetAvailability::Pure, 472),
                (StdApiTargetAvailability::WasiP2, 52),
                (StdApiTargetAvailability::NativeOnly, 267),
                (StdApiTargetAvailability::UnsupportedInitial, 285),
            ])
        );
    }

    #[test]
    fn canonical_value_paths_and_ids_resolve_to_matching_manifest_entries() {
        let path = "base.builtin.map.empty_map";
        let id = StdApiId::from_canonical_path(path);
        assert_eq!(canonical_value_path(id).as_deref(), Some(path));
        assert!(is_canonical_value_operation(path, id));
        assert!(!is_canonical_value_operation(
            "std.collections.set.empty_set",
            id
        ));
    }

    #[test]
    fn official_parse_values_resolve_from_the_current_package_catalog() {
        let path = "official.parse.tooling.encode_publish_diagnostics";
        let id = StdApiId::from_canonical_path(path);
        assert_eq!(canonical_value_path(id).as_deref(), Some(path));
    }

    #[test]
    fn physical_from_error_resolves_its_canonical_id() {
        let path = "std.errors.diagnostic.from_error";
        let id = StdApiId::from_canonical_path(path);
        assert!(manifest()
            .entries
            .iter()
            .any(|entry| entry.source_path == path));
        assert_eq!(canonical_value_path(id).as_deref(), Some(path));
        assert!(is_canonical_value_operation(path, id));
    }

    #[test]
    fn official_package_functions_resolve_canonical_ids_from_package_contracts() {
        let path = "official.archive.open";
        let id = StdApiId::from_canonical_path(path);
        assert_eq!(canonical_value_path(id).as_deref(), Some(path));
        assert!(is_canonical_value_operation(path, id));
    }
}
