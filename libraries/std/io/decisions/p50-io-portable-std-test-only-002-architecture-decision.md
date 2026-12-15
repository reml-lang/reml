# P50 IO portable-std test-only 002 architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

## 決定

7 APIは同sliceで閉じる。ただし、既存providerを再検証する5値と、新規providerを接続する`sync_all` / `sync_data`の2 laneを分離する。初期availabilityはDarwin arm64 native AOTだけをsupportedとし、MIR/JIT/Linux/Windowsはnot-audited、Wasm/WASIとinterpreterはunsupportedを維持する。

## 正準signatureとeffect

- `read_line<R: Reader>(&mut BufferedReader<R>) -> Result<Option<Str>, IoError> !{io, io.blocking, mut}`
- `reader_open(Str) -> Result<Reader, IoError> !{io, io.blocking}`
- `writer_create(Str) -> Result<Writer, IoError> !{io, io.blocking}`
- `sync_all(&mut File) -> Result<Unit, IoError> !{io, io.blocking, mut}`
- `sync_data(&mut File) -> Result<Unit, IoError> !{io, io.blocking, mut}`
- `with_reader<T>(Path, (Reader) -> Result<T, IoError>) -> Result<T, IoError> !{io, io.blocking}`
- `with_writer<T>(Path, (Writer) -> Result<T, IoError>) -> Result<T, IoError> !{io, io.blocking}`

`read_line`は仕様側の具体`BufferedReader<Reader>`を一般化する。先行sliceで`buffered<R: Reader>`を正準化しており、callback-backed Readerもnative providerが処理できるためである。`with_reader/with_writer`のcallback引数は未宣言の`FileReader/FileWriter`ではなく、公開trait object境界の`Reader/Writer`へ統一する。

## ownership / lifecycle

- `read_line`と`sync_all/sync_data`はresourceをcall中だけ可変借用し、resource ownerを消費しない。
- `reader_open/writer_create`の`Str`はcopy ABIであり、providerは検証済みNUL終端snapshotだけを使う。成功時はforeign-owner resourceを持つowned Resultを返す。
- `with_reader/with_writer`はPathとclosureをborrowし、callbackへ渡したresourceをcallback終了直後に失効・closeする。callback Resultは独立ownerとして呼出し元へ移送する。
- `sync_all/sync_data`はFile foreign-owner payloadを検証し、成功・失敗のいずれでもFileをcloseまたはreleaseしない。`sync_all`は完全flush、`sync_data`はdata-only flushを意図し、Darwinでは`fsync` / `fcntl(F_FULLFSYNC)`等の実装差を診断へ正規化する。

## failure / ABI

- 7 APIはすべてowned `Result` pointerを返し、失敗は公開`IoError` graphへ正規化する。
- 不正tag、失効resource、null closure、path変換失敗はfilesystem操作またはcallback実行前に拒否する。
- scoped callbackのnull、非Result、Errはそれぞれ安定診断またはowned callback Resultとして扱い、二重closeを起こさない。
- Wasm/WASI backendはnative symbolを生成せず、stable unsupported診断でartifact publishを拒否する。

## C2検証

1. contract/frontendでgeneric constraint、具体Path/Reader/Writer、borrow、effectを固定する。
2. backendで7 direct-native ABIとResult変換、initial Wasm fail-closeを固定する。
3. native DEBUGでread/EOF/error、open/create失敗、scoped success/Err/escape、sync success/invalid ownerを検証する。
4. 7 APIを通るReml→MIR→LLVM→Mach-O fixtureでexit 0とallocation/free一致を確認する。

## 非目標

- MIR engine、JIT、Linux、Windows、WASI providerの同時実装。
- scoped Reader/Writerのcallback外escape許可。
- File、Reader、Writerをclone可能な共有resourceへ変更すること。
