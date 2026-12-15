# P50 IO filesystem/path portable-std multi-layer-gap 002 architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

## 決定

8候補をcopy、print、whole-input、filesystem traversal/resource closeの4 laneに分ける。`std.io.stream.copy`は境界解決後の正準IDが既存`std.io.copy`物理面を既に所有しているため、その2引数契約へ収束し、新しいproviderやoverloadを作らない。残る7候補をC2で新規実装する。

## 正準signature

```reml
pub fn std.io.fs.temp_dir(prefix: Str) -> Result<TempDir, IoError> !{io, io.blocking}
pub fn std.io.fs.walk(path: Path, max_depth: UInt, max_entries: UInt) -> Result<List<PathBuf>, IoError> !{io, io.blocking}
pub fn std.io.print(text: Str) -> Unit !{io}
pub fn std.io.read_bytes(path: Path, limit: UInt) -> Result<Bytes, IoError> !{io, io.blocking}
pub fn std.io.read_stdin(limit: UInt) -> Result<Bytes, IoError> !{io, io.blocking}
pub fn std.io.read_text(path: Path, limit: UInt, options: TextDecodeOptions) -> Result<Str, IoError> !{io, io.blocking}
pub fn std.io.stream.close<R: Close>(resource: R) -> Result<Unit, IoError> !{io}
pub fn std.io.stream.copy<R: Reader, W: Writer>(reader: R, writer: W) -> Result<UInt, IoError> !{io, io.blocking}
```

Remlの現行公開語彙へ合わせ、`Text`は`Str`、`usize` / `u64`は`UInt`、`() `は`Unit`へ正規化する。未実装のdefault argumentや`Limits.*`をsignatureへ埋め込まず、resource ceilingは必須`UInt`引数とする。`limit == 0`、`max_depth == 0`、`max_entries == 0`は有効な空上限であり、上限を超える前に`IoErrorKind::LimitExceeded`を返す。

## copy lane

`IAPI-A93BFA09E139`は`IAPI-114DD9A580A2`からのboundary compatibility edgeを通じて既存物理面を所有する。C2ではowner censusをこのresolved edgeへ同期し、物理面を増やさず、既存`std.io.copy`を明示import可能aliasとして維持する。草案の3引数limit extensionは同名overloadを作らず、将来の別名`copy_with_limit`判断へ送る。

## print lane

`print`は`println`と同じborrowed `Str`表現とstdout streamを使うが、末尾改行を追加しない。戻り値は既存print familyと同じownerなし`Unit`とし、silent successを意味するのではなく、初期実装で公開できるtargetだけをsupportedにする。Darwin native AOTとWASI command adapterを別々に実測し、未接続engineはstable unsupportedとする。

## whole-input lane

- `read_bytes`はregular fileをEOFまで読むが、`limit + 1` byteを観測した時点でowned partial bufferを破棄して`LimitExceeded`を返す。結果Bytesは入力Pathとfile bufferから独立する。
- `read_stdin`は現在位置からEOFまで一度だけ読み、stdin handleを所有・closeしない。limit超過、read failure、allocation failureでpartial Bytesを公開しない。
- `read_text`はまず同じlimit付きbyte読取を行い、その後`TextDecodeOptions`のBOM/invalid-sequence方針でdecodeする。返却Strは独立ownerで、decode failureを`IoError`へ写す際もoperation/path/private causeを保持する。

file metadataが事前にlimitを超える場合はallocation前に拒否するが、metadataだけを信用せずstreaming read中にも上限を検査する。FIFO/device/directoryを通常fileと同じ一括読取成功へ推定しない。

## filesystem traversalとTempDir

`walk`はroot自身を含まず、root直下以下のdescendantを`PathBuf`正準文字列表現の昇順で返す有限snapshotとする。symlinkをfollowせずentryとして一度だけ返し、directory cycleを作らない。深さは直下を1とし、`max_depth`より深いdirectoryへ入らない。`max_entries`を超えることが判明した時点で全partial listを破棄して`LimitExceeded`を返す。途中のpermission/read errorはskipせず全体Errにする。

`temp_dir`はOS temporary root配下に、検証済みprefixと衝突耐性のあるrandom suffixでmode 0700相当のdirectoryを作り、一意`TempDir` ownerを返す。`TempDir.path`はowned `PathBuf` snapshotである。`Close.close(self)`はrecursive cleanupの成功/失敗をResultで返し、成功または失敗後もtokenを失効させて二重cleanupを防ぐ。scope dropはbest-effort fallbackであり、cleanup成功の証拠には数えない。process abort時cleanupは保証しない。

## Close trait

`Close`はconsuming traitであり、`stream.close`はtrait witness経由で一度だけ呼ぶ。初期実装対象は`TempDir`と、既に明示close契約を持つ標準resourceだけに限定する。`Reader` / `Writer`を満たすことだけでは`Close`実装とみなさず、user-defined implementationも通常のtrait coherenceを通す。close後、move後、二重closeは値を再利用できないことをfrontend negativeとruntime tokenで確認する。

## target availabilityとC2証拠

- Darwin arm64 native AOT: 7新規候補と既存copy identityをsuccess/failure/lifecycle込みで検証する。
- wasm32-wasip2 command: `print`と`read_stdin`だけを個別にcompile/run検証してからsupportedへ進める。filesystem、TempDir、walk、native file read、generic closeは初期段階でstable unsupportedとする。
- public MIR: 既存`stream.copy`の測定済みsupportだけを維持し、新規7候補へ外挿しない。
- JIT、Linux、Windows、interpreter: C2で直接測定しない限りnot-auditedまたはstable unsupportedを維持する。

C2 evidenceは、empty/exact/over-limit input、invalid UTF-8、partial read cleanup、stdin non-close、walk ordering/depth/entry ceiling/symlink、TempDir explicit cleanup/drop fallback、close move/double-close negative、stdout newline差、全owned Resultのallocation/free均衡を含む。
