# P50 IO filesystem/path portable-std multi-layer-gap 001 architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

## 決定

8 APIは同sliceで閉じるが、`eprintln`のprint laneと7 filesystem APIのnative laneを実装・証拠上で分離する。`eprintln`は既存`println`と同じ文字列表現・末尾改行規則を使い、出力先だけをstderrへ変える。filesystem 7 APIはDarwin arm64 native AOTだけを初期supportedとし、MIR、JIT、Linux、Windowsはnot-audited、Wasm/WASIとinterpreterはunsupportedを維持する。

## 正準signatureとeffect

- `eprintln(text: Str) -> Unit !{io}`
- `fs.atomic_replace(source: Path, destination: Path) -> Result<Unit, IoError> !{io, io.blocking}`
- `fs.copy_file(source: Path, destination: Path) -> Result<UInt, IoError> !{io, io.blocking}`
- `fs.create_dir(path: Path) -> Result<Unit, IoError> !{io, io.blocking}`
- `fs.metadata(path: Path) -> Result<FileMetadata, IoError> !{io, io.blocking}`
- `fs.move_path(source: Path, destination: Path) -> Result<Unit, IoError> !{io, io.blocking}`
- `fs.read_dir(path: Path) -> Result<List<PathBuf>, IoError> !{io, io.blocking}`
- `fs.remove(path: Path) -> Result<Unit, IoError> !{io, io.blocking}`

全Path/Str引数はcall中だけborrowする。filesystem Result、`FileMetadata`、`List<PathBuf>`と各PathBuf要素は入力storageとOS dirent bufferから独立したownerである。`eprintln`は結果ownerを作らず、入力Strを消費しない。

`read_dir`は直下要素だけを一括取得する有限snapshot APIとする。各要素は入力directoryへentry名をjoinしたowned `PathBuf`で、symlinkを解決せず、metadataも暗黙取得しない。providerはPathBufの正準文字列表現による昇順へ安定sortしてから返す。再帰walk、lazy stream、OS列挙順は後続APIへ分離する。

## namespaceとforwarding

- `std.io.fs.metadata`と`std.io.fs.remove`を物理正準surfaceへ昇格し、既存`std.io.metadata` / `std.io.remove`は同じsignature、effect、Result、availabilityを持つ明示import可能aliasとする。
- 候補名`std.io.fs.copy` / `std.io.fs.move`は予約語segmentのためsourceから参照不能であり、正準名を`std.io.fs.copy_file` / `std.io.fs.move_path`へ補正する。旧候補文字列はmigration lineageにだけ残し、呼出可能aliasにはしない。
- `std.io.fs.copy_file(Path, Path)`はpath-to-path copyであり、`std.io.stream.copy<R: Reader, W: Writer>`および互換入口`std.io.copy`とは別identityである。引数型によるoverloadや暗黙forwardは行わない。
- 残るfilesystem値に浅い`std.io.*` aliasを追加しない。

## filesystem意味論

### create_dir

親directoryを自動作成しない単一directory作成である。対象が既に存在する場合は、directoryであっても成功扱いにせず、filesystem side effect前またはprovider failureを`IoErrorKind::InvalidInput`へ正規化する。recursive作成は別候補`create_dir_all`へ分離する。

### copy

regular fileの内容をdestinationへcopyし、成功時にcopy byte数を返す。destinationは作成またはtruncateされ、source permission snapshotを可能な範囲で反映する。操作はatomicではなく、open後の失敗ではpartial destinationが残り得る。sourceとdestinationが同一pathまたは同一file identityならtruncate前に`InvalidInput`で拒否する。

### move

同一filesystem内のfileまたはdirectory entryを、destination非存在を条件に移動する。destinationを上書きせず、cross-filesystem時にcopy/deleteへfallbackしない。成功時だけsource名が消える。Darwin providerは排他的rename primitiveを用い、存在確認とrenameのTOCTOUで既存destinationを上書きしてはならない。既存destinationとcross-filesystem failureは現行`IoErrorKind`閉包内で`InvalidInput`へ正規化し、operation/path metadataで原因を区別する。

### atomic_replace

sourceはregular file、destinationは欠落またはnon-directory fileとする。同一filesystem内の単一rename commitでdestinationをsource内容へ置換し、成功時だけsource名が消える。commit前failureでは両pathを変更しない。成功はdirectory entry置換のatomicityだけを保証し、data/metadataのdurabilityは保証しない。必要なら呼出し側が事前に`sync_all`を行う。cross-filesystem、directory入力、同一file identityはside effect前に`InvalidInput`で拒否する。

### metadata / remove

`metadata`はsymlinkを追跡する既存`FileMetadata` snapshot契約を維持する。`remove`はfileまたはsymlinkだけを削除し、directory treeを削除しない。directory入力は`InvalidInput`、providerがないtargetは変更前に`UnsupportedPlatform`とする。

## failure、availability、evidence

- null、不正tag、NULを含むpath、空path、不正なsource/destination組合せはfilesystem side effect前に拒否する。
- OS errorは既存`IoErrorKind`へ正規化し、少なくともNotFound、PermissionDenied、InvalidInput、Interrupted、OutOfMemory、UnsupportedPlatformを安定させる。現行enumで独立variantを持たないalready-exists / cross-filesystemはInvalidInputとoperation metadataで区別する。
- filesystem native providerのC2証拠はDarwin arm64 AOTのsuccess、stable failure、partial-copy、non-overwrite move、atomic replacement、sorted read_dir、metadata owner graph、Wasm artifact fail-closeを含む。
- `eprintln`はLLVM AOTとWasm loweringでstderrへの一回のline出力を確認し、stdoutと混線しないfixtureを持つ。

## 非目標

- recursive directory作成・削除・walk。
- filesystem transaction、copy rollback、rename後のdurability保証。
- Linux、Windows、MIR、JIT、WASI filesystem providerの同時昇格。
- `read_dir`でのmetadata取得、symlink追跡、OS列挙順の公開。
