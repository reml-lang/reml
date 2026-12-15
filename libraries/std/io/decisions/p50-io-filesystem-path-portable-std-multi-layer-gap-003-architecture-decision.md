# P50 IO filesystem/path portable-std multi-layer-gap 003 architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

判断日: 2026-09-12  
状態: C1 COMPLETE / implementation authorized

## 1. identityと型収束

draft専用の`OpenOptions`、`FileReader`、`FileWriter`、`WriteOptions`は追加しない。公開済みの一意`File`、利用者構築readonly `FileOptions`、`Reader` / `Writer` traitへ収束する。

```reml
fn std.io.stream.open_reader(path: Path) -> Result<File, IoError> !{io, io.blocking}
fn std.io.stream.open_writer(path: Path, options: FileOptions) -> Result<File, IoError> !{io, io.blocking}
fn std.io.write_bytes(path: Path, bytes: Bytes, options: FileOptions) -> Result<Unit, IoError> !{io, io.blocking}
```

`open_reader`は`std.io.open`と同じread-only File provider、`open_writer`は`std.io.create`と同じ検証済みFileOptions/providerを使う。ただし正準logical identityは維持し、互換名や重複したresource型にはしない。default引数は導入せず、呼出側が既存options providerまたはrecord literalを明示する。

## 2. stream operation契約

```reml
fn std.io.stream.flush<W: Writer>(writer: &mut W) -> Result<Unit, IoError> !{io, mut}
fn std.io.stream.read<R: Reader>(reader: &mut R, max_bytes: UInt) -> Result<Bytes, IoError> !{io, mut}
fn std.io.stream.read_exact<R: Reader>(reader: &mut R, size: UInt) -> Result<Bytes, IoError> !{io, mut}
fn std.io.stream.write<W: Writer>(writer: &mut W, bytes: Bytes) -> Result<UInt, IoError> !{io, mut}
fn std.io.stream.write_all<W: Writer>(writer: &mut W, bytes: Bytes) -> Result<Unit, IoError> !{io, mut}
```

- `read`は最大`max_bytes`を1回の公開operationで読み、EOFでは空Bytes、short readは成功として実際の長さを返す。`max_bytes`は0を許し、実装上限1 MiBを超える値はside effect前に`LimitExceeded`とする。
- `read_exact`は`size` byteが揃うまで反復し、途中EOFは`UnexpectedEof`とする。部分BytesをErr payloadへ公開せず、全ownerを破棄する。0は空Bytes成功、1 MiB超は`LimitExceeded`である。
- `write`は1回の公開operationで書けたbyte数を返し、0〜入力長のpartial成功を許す。返却値が入力長を超えるproviderは`InvalidInput`としてfail-closedにする。
- `write_all`は全byteを書き切るまで反復する。非空入力で進捗0は`WriteZero`、途中失敗はその`IoError`を返す。成功は全byteがresourceへ渡されたことを意味し、永続媒体への同期を意味しない。
- `flush`はWriterのuserspace bufferを吐き出すが、filesystem durabilityを保証しない。永続化は既存`sync_data` / `sync_all`の責務である。
- `Interrupted`は同一operation内で再試行できるが、`TimedOut`やその他のerrorを成功へ変換しない。上限・overflow検査はI/Oより前に行う。

## 3. ownershipと失敗順序

stream 5 APIはreceiverを`BorrowedMut`とし、成功・失敗のどちらでもconsume/closeしない。入力Bytesはcall中だけ借用する契約に正規化し、write後も呼出側ownerを維持する。read/read_exactのBytesと全Result/IoErrorは独立owned Reml ARC graphである。

open_reader/open_writerはPath/FileOptionsをcall中だけ借用し、成功時だけunique File ownerを返す。`write_bytes`はPath/Bytes/FileOptionsを借用し、内部File ownerを外へ漏らさない。open、write_all、closeの順で処理し、primary open/write errorをclose errorで上書きしない。正常書込み後のclose失敗はErrとする。`write_bytes`はatomic replaceを約束せず、`FileOptions`のappend/truncate矛盾とpermissionsを既存create規則で検証する。

## 4. loweringとtarget境界

generic stream operationはtrait witnessに基づくtyped custom loweringとし、具体Fileでは既存File Reader/Writer implへ解決する。open_reader/open_writer/write_bytesはDarwin native direct providerを持つ。別logical identityから既存実装を再利用しても、診断とartifact metadataは呼出元の正準API IDを保持する。

最初の昇格対象はfrontend、Darwin arm64 LLVM AOT、macOSである。WASIはResult/Bytes/File owner runtimeとtrait dispatchの直接compile/run証拠が揃うまでunsupportedを維持する。JIT、MIR interpreter、Linux、Windowsはnot-auditedであり、隣接providerから推測して昇格しない。

## 5. C2 exit

C2は正準spec/authoring、frontend trait制約と可変借用、backend custom/direct route、native provider、short/exact/partial/WriteZero/flush/close failure、File last-drop、Darwin arm64 Reml AOT、WASI fail-close、lifecycle/aggregate inventoryを一組で検証する。C3はclosure evidence v2と正式G0〜G11 PASS後にだけ台帳を昇格する。
