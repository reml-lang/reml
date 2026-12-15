# P50 IO filesystem/path portable-std multi-layer-gap 004 architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

判断日: 2026-09-12  
状態: C1 COMPLETE / implementation authorized

## 1. 型収束

draft専用の`WriteOptions`と`PathComponent`は追加しない。既存の`FileOptions`、`Path`、`PathBuf`、`Str`、`List`へ収束し、`Text`と`Str`、`Path`と`PathBuf`を暗黙に同一視しない。

```reml
fn std.io.write_text(path: Path, text: Str, options: FileOptions) -> Result<Unit, IoError> !{io, io.blocking}

fn std.path.components(path: PathBuf) -> List<Str>
fn std.path.extension(path: PathBuf) -> Option<Str>
fn std.path.filename(path: PathBuf) -> Option<Str>
fn std.path.is_absolute(path: Path) -> Bool
fn std.path.join(base: PathBuf, segment: Str) -> Result<PathBuf, PathError>
fn std.path.normalize_lexically(path: Path) -> Result<Path, PathError>
fn std.path.parent(path: PathBuf) -> Option<PathBuf>
```

`components`はlazy iteratorやfilesystem走査ではなく、入力の字句componentを順序どおり所有する有限`List<Str>` snapshotである。root/prefix componentは捨てず、`.`と`..`は入力PathBufの構築済みinvariantに従う。空の相対PathBufは空Listを返す。

`extension`は最後のfilename componentについて最後のdot以後を返す。先頭dotだけの名前、末尾dot、root、parentなしは`None`とする。`filename`はroot/prefixだけ、空path、末尾separatorでは`None`とする。両者の`Str`は入力storageから独立したowned valueである。

`parent`は字句上の親を独立したowned `PathBuf`として返し、root/prefixまたは親なしは`None`とする。filesystemの実在性・symlink・canonicalizationは調べない。

`join`は既存正式仕様を維持し、`PathBuf`と1個の`Str` segmentを受ける。空segment、NUL、不正encodingを`PathError`で返す。childが絶対pathを表す場合にbaseを暗黙置換せず、`PathError`でfail-closedにする。成功結果は入力から独立したowned `PathBuf`である。

## 2. write_text

`write_text`は`Str`をUTF-8 byte列として、既存`write_bytes`と同じopen、全量write、close順序で書く。BOM、改行、正規化、atomic replaceは暗黙に追加しない。`FileOptions`のappend/truncate/no-overwrite/permissions検証を再利用し、default引数は導入しない。

open/writeが失敗した場合はそのprimary `IoError`をclose errorで上書きしない。正常write後のclose失敗はErrとする。Path、Str、FileOptionsはcall中だけ借用し、内部File ownerを外へ漏らさない。

## 3. effect、ownership、target

7 path APIはpureである。入力Path/PathBuf/Strはcall中だけ借用し、Boolだけcopy、List/Option/Resultおよびそのpayloadは独立owned Reml ARC graphとする。入力ownerは成功・None・Errの全経路で呼出側に残る。

`is_absolute`と`normalize_lexically`は既存P30 scheme/native helperを正準identityへ接続し、別providerを増やさない。残るpath APIは同じ字句style/invariantを共有するdirect-native providerとする。`write_text`はDarwin native direct providerとする。

WASIはこのsliceのResult/List/Option owner ABIとfilesystem write routeを個別実証するまでunsupportedのままfail-closeする。Linux、Windows、JIT、interpreter、追加MIR routeは未監査であり、隣接providerから昇格しない。

## 4. C2 exit

C2はspec/authoring、frontend signature、backend route、native provider、UTF-8 write、component/root/dot/extension/join/parent negative、入力owner維持、出力last-drop、Darwin arm64 Reml AOT、WASI fail-closeを一組で検証する。C3の正式G0〜G11 PASS前に台帳を`complete / input-ready`へ昇格しない。
