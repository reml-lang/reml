# P50 IO portable-std test-only 001 architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

日付: 2026-09-12

## 決定

`std.io.buffered`、`decode_options_default`、`decode_stream`、`encode_options_default`、`encode_stream`、`log_io`の6 direct-native値と、現在unsupportedの`open` / `create`を同じsliceで実装する。ただし既存provider再検証laneとfilesystem昇格laneを証拠上は分離し、8 APIをDarwin arm64 native AOTでのみ初期supportedとする。MIR interpreter、JIT、Linux、Windows、Wasm、WASIへは外挿しない。

## 正準署名とeffect

公開正本は次で固定する。Rust固有の`usize`表記はRemlの`Int`へ正規化し、filesystem・stream・audit操作には実際のeffectを付ける。

```reml
fn buffered<R: Reader>(reader: R, capacity: Int)
  -> Result<BufferedReader<R>, IoError>
fn decode_options_default() -> TextDecodeOptions
fn decode_stream(reader: &mut Reader, options: TextDecodeOptions)
  -> Result<Str, Diagnostic> !{io, io.blocking, mut}
fn encode_options_default() -> TextEncodeOptions
fn encode_stream(writer: &mut Writer, text: Str, options: TextEncodeOptions)
  -> Result<Int, Diagnostic> !{io, io.blocking, mut}
fn log_io(event: Str, path: Option<Path>, duration: Duration, audit: AuditSink)
  -> Result<Unit, Diagnostic> !{audit}
fn open(path: Path) -> Result<File, IoError> !{io, io.blocking}
fn create(path: Path, options: FileOptions)
  -> Result<File, IoError> !{io, io.blocking}
```

`buffered`の`reader`はsource上でmoveされる。成功時は`BufferedReader`がretainした同じreader ownerを保持し、失敗時は呼出しに渡したownerをdropする。capacity 0〜4095は4096へ補正し、1048576超過と負値はside effect前に拒否する。

`decode_stream` / `encode_stream`のresourceは`BorrowedMut`、optionsとtextはcall中だけのborrow/copyである。codecはresourceをcloseせず、成功payloadと失敗Diagnosticは入力から独立したowned値とする。

`open` / `create`のPathとFileOptionsはborrowed immutable inputであり、成功時だけunique `File` ownerを発行する。失敗時にresource ownerを残さない。`File`は暗黙copy/clone不可、lexical last-dropでdescriptorをexactly once closeする。

## canonical native ABI

8 valueを次のC ABIへ接続する。

- `buffered(reader: pointer, capacity: i64) -> owned Result pointer`
- options default 2値は引数なしでowned record pointerを返す。
- `decode_stream(reader: pointer, options: pointer)`と`encode_stream(writer: pointer, text: reml_string_t, options: pointer)`はresource/optionsをborrowする。
- `log_io(event: reml_string_t, path: pointer, duration: pointer, sink: pointer)`は`Option<Path>`のnullable carrier、`Duration { seconds, nanos }` record、closureをborrowし、owned `Result<Unit, Diagnostic>`を返す。
- `open(path: pointer)`と`create(path: pointer, options: pointer)`はowned `Result<File, IoError>`を返す。

既存`log_io(event, path, duration: i64, sink) -> Unit`は正準仕様を表現できないためcompatibility truthとして昇格しない。canonical providerはDiagnostic recordを構築して`sink`を`reml_call`で1回呼び、sinkの`Ok(Unit)`を`Ok(Unit)`へ、`Err(AuditError)`・非Result・null・不正closureをowned Diagnosticへ正規化する。標準出力への暗黙fallbackは行わない。

`Path`の現行物理表現はboxed string carrierを用いる。`FileOptions`は公開layout `[append, truncate, permissions]`を検証し、append+truncate、非Bool field、不正Option/Permissions、Unix mode範囲外、DarwinでのWindows attributes指定をopen前に拒否する。`open`は`rb`、`create`はappendなら`ab`、それ以外は`wb`を基本modeとし、truncateはappendと排他的に扱う。permissions指定時は作成後にUnix modeを適用し、失敗時はdescriptorを閉じてErrを返す。

## failure・lifecycle・target境界

- `open/create`: path/options検証、権限、not-found、open/chmod失敗を`IoError`へ正規化する。検証失敗はfilesystem変更前に停止する。
- `buffered`: 不正reader、負capacity、上限超過を`IoError`へする。aggregate last-dropでreader retainを1件解放する。
- codec: 不正resource/options、limit、read/write/flush、BOM/UTF-8を既存の安定Diagnostic codeへする。
- `log_io`: 不正event/path/duration/sinkとsink delivery failureをDiagnosticにし、引数をretainしない。
- `File`: success ownerのlast-dropでclose exactly once。Err、option validation、permission適用失敗の全出口でdescriptor leakを残さない。

Darwin arm64 native archiveのsymbol、link、Reml CLI AOT実行、negative lifecycleをC2の昇格条件とする。unsupported engine/targetはproviderを解決せず、現行availability診断を維持する。

## C2必須証拠

- catalog: 8正準signature、ownership、effect、ABI、route、Darwin arm64 availability。
- frontend/backend: Reader制約、mutable borrow、具体`log_io`型、open/create direct-call lowering。
- runtime: options/default、buffered retain、codec Result、AuditSink delivery、File validation/drop exactly-once。
- execution: unified Reml fixtureの成功・失敗、C consumer、native archive symbol/link、Darwin arm64 CLI AOT。
- exclusion: MIR/JIT/Linux/Windows/Wasm/WASIをsupportedへ変更していないこと。
