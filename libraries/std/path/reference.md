# `std.path`

`std.path`は、パスの型、構築、字句正規化、結合、検証、globを定める正本章である。パスの文字列表現を扱う操作と、filesystemを参照する操作を区別する。

まず[位置付け](#1-位置付け)と[基本公開面](#2-基本公開面)で型と操作を確認し、正準名と旧入口の違いは[§2.1](#21-正準字句操作と互換入口)へ進む。セキュリティ条件は[§3](#3-セキュリティヘルパ)、文字列とstyleを明示する操作は[§4](#4-文字列ユーティリティ)、値の所有権は[§8](#8-値グラフと所有権)で定める。

## 0. 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 正準名 | `std.path` |
| 効果タグ | `@pure`, `effect {io}`, `effect {io.blocking}`, `effect {security}`。適用する操作は各宣言に従う |
| 契約参照モジュール | `std.errors.diagnostic`, `std.system.diagnostics`, `std.time`, `std.platform.*` |
| 相互参照 | [標準ライブラリ overview](../stdlib-overview.md), [`std.io`](../io/reference.md), [`std.errors`](../errors/reference.md), [`std.system`](../system/reference.md) |

正式仕様という分類と、個々のtarget・engineでの実装状況は区別する。公開MIRの実行範囲は[§7](#7-公開mirの字句path-slice)を参照する。

## 1. 位置付け

本章は、パス生成・正規化・sandbox検証・globの契約をまとめる。ファイル実体とstreamは[`std.io`](../io/reference.md)が提供する。`std.path`に属することだけを理由に、すべての操作を純粋な字句処理として扱ってはならない。

| 操作の性質 | 本章で扱う範囲 |
| --- | --- |
| パスの表現・字句操作 | `Path` / `PathBuf`の構築、字句上の結合・親・filename・extension、正準字句操作 |
| 検証 | sandboxやpolicyに関する条件。字句上の条件と、実体・symlinkを調べる条件を[§3](#3-セキュリティヘルパ)で区別する |
| filesystemの参照 | `exists`、globなど。I/Oやcapabilityの条件を各APIの契約に従って扱う |

## 2. 基本公開面

**型と構築:** `Path`と`PathBuf`は別の名目的な型であり、`string`とも暗黙に同一視しない。`PathBuf`は所有するパスbufferを表す。公開APIが返す`Path`も、入力storageから独立したowned値として扱う。Rust内部の`Path<'a>`という借用viewの寿命を、Remlの公開`Path`へそのまま当てはめない。

`Path`と`PathBuf`は、構築時に決まった`Posix`または`Windows`の形式を保持する。`Native`を指定する入口は、構築時の実行環境に対応する具体的な形式を採用する。空文字とNULは検証付きの構築入口で拒否する。Windows形式のUNCパスにはサーバー名と共有名が必要になる。 [N82の採用決定](decisions/rationale.md#n82-pathとpathbufのposixwindows形式)

| 入口 | 返値と役割 |
| --- | --- |
| `path(string)` | `Native`形式で検証したowned `PathBuf`を`Result`で返す |
| `parse(string)` | `Native`形式で検証したowned `Path`を`Result`で返す |
| `path_with_style(string, PathStyle)` | 指定形式で検証したowned `PathBuf`を`Result`で返す |
| `parse_with_style(string, PathStyle)` | 指定形式で検証したowned `Path`を`Result`で返す |
| `from_string(string)` | `Native`形式の`Path`を直接返す既存互換入口 |

次の宣言は、基本操作の型・返値・明示されたeffectを示す。

```reml
fn path(str: string) -> Result<PathBuf, PathError>
fn path_with_style(text: string, style: PathStyle) -> Result<PathBuf, PathError>
fn join(base: PathBuf, segment: string) -> Result<PathBuf, PathError>
fn parent(path: PathBuf) -> Option<PathBuf>
fn filename(path: PathBuf) -> Option<string>
fn extension(path: PathBuf) -> Option<string>
fn normalize_lexically(path: Path) -> Result<Path, PathError>
fn is_absolute(path: Path) -> bool
fn parse(text: string) -> Result<Path, PathError>
fn parse_with_style(text: string, style: PathStyle) -> Result<Path, PathError>
fn from_string(text: string) -> Path
fn exists(path: Path) -> Result<bool, IoError> !{io, io.blocking}
fn resolve_under_lexically(root: Path, child: Path) -> Result<Path, PathSecurityError>
fn resolve_under(root: Path, child: Path) -> Result<Path, PathSecurityError>
fn relative_to(base: Path, target: Path) -> Result<Path, PathError>
fn glob(pattern: string) -> Result<List<PathBuf>, PathError>
```

**操作と失敗の境界:**

| 操作 | 読み分ける契約 |
| --- | --- |
| `is_absolute`、`normalize_lexically` | `Path`に対する純粋な字句操作。[§2.1](#21-正準字句操作と互換入口)に従う |
| `join` | `PathBuf`と1個のsegmentを受ける失敗可能な操作。空文字・NULを`PathError`で報告する。採用決定では、絶対childによるbaseの暗黙置換も拒否する |
| `parent`、`filename`、`extension` | 結果がない場合を`Option`で返す |
| `exists` | filesystem上の実在性を調べる。`io`と`io.blocking`を持つ |
| `resolve_under_lexically` | root配下への字句上の解決。[§3](#3-セキュリティヘルパ)の検査契約と合わせて読む |
| `resolve_under` | `resolve_under_lexically` と同じ字句検査を行う互換入口 |
| `relative_to` | `base`を基準ディレクトリとして`target`への相対パスを求める。[§5](#5-補助-api)に従う |
| `glob` | `io.fs.read` capabilityを検証する。`metadata.io.glob.pattern`と`metadata.io.glob.offending_path`を診断へ記録する |

`join`の[採用済みの失敗契約](../io/decisions/p50-io-filesystem-path-portable-std-multi-layer-gap-004-architecture-decision.md)と、Rust facade/native ABIの受理集合・正規化結果の差はF201で照合する。`glob`の公開登録、effectとcapabilityの接続はF202へ引き継ぐ。上の宣言を、すべての現engineで実行可能という表示にしない。

**PathErrorと診断:** `PathError`は`kind`、`message`、任意の入力pathを持つ公開recordである。`PathErrorKind`は字句入力と相対化の失敗を次の種類で区別する。

```reml
pub type PathError = {
  kind: PathErrorKind,
  message: string,
  path: Option<string>,
}

pub enum PathErrorKind =
  | Empty
  | NullByte
  | InvalidEncoding
  | InvalidPattern
  | UnsupportedPlatform
  | Io
  | StyleMismatch
  | RootMismatch
  | MixedAbsoluteRelative
  | MissingBaseContext
```

値の生成とパターン照合では、`PathErrorKind.Empty` のように型名からドットで構築子を選ぶ。

diagnosticsへの射影は[`std.errors`](../errors/reference.md)の`std.errors.diagnostic`を正本とし、表示・transportは[`std.system`](../system/reference.md)に従う。公開recordのfield型・構築を検証する既存fixtureと現source構文の同期はF203で追跡する。

### 2.1 正準字句操作と互換入口

通常公開の正準入口は `std.path.is_absolute` と `std.path.normalize_lexically` である。両APIは`Path`を受け取り、パスの字句表現を処理する。

この処理は純粋な操作であり、次の処理を行わない。

- ファイルシステム上の実体に基づく正規化（filesystem canonicalization）。
- パスが実在するかの検査。
- シンボリックリンクの追跡。
- I/O capability の検査。

`is_absolute`と`normalize_lexically`は値が保持する形式に従う。例えば`C:/Pictures`はWindows形式なら絶対パス、POSIX形式なら相対パスになる。`normalize_lexically`、`normalize`、`join`、`parent`、`resolve_under`、`sandbox_path`から得るパスも入力の形式を保持する。二つのパスを組み合わせる`resolve_under`と`sandbox_path`は、形式が異なると`PathSecurityErrorKind.InvalidInput`と`reason = "style_mismatch"`を返す。

**3つの互換入口:** `std.path.is_absolute_str`、`std.path.normalize`、`std.path.normalize_path_str`は、移行期間中も明示import可能なcompatibility-forwarderとして残す。これらは正準targetと同一Schemeのaliasではなく、変換を伴う別の署名を持つ。

| 互換入口 | 入出力の違い |
| --- | --- |
| `is_absolute_str` | `string`と`PathStyle`を受け、`bool`を返す |
| `normalize_path_str` | `string`と`PathStyle`を受け、`Result<string, PathError>`を返す |
| `normalize` | 構築済み`PathBuf`を受け、非失敗形の`PathBuf`を返す |

[P30の採用済み互換法則](decisions/p30-023-ordinary-public-path-projection-evidence.json)を次に示す。`adapt(text, style)`は、文字列とstyleを同じ意味を持つPath carrierへ写す抽象操作、`render(path, style)`は同じstyleで文字列へ戻す抽象操作である。法則中の補助操作名は説明のためのモデルであり、新しい公開宣言の追加ではない。

```text
std.path.is_absolute_str(text, style)
  = std.path.is_absolute(adapt(text, style))

std.path.normalize_path_str(text, style)
  = map(render(_, style), std.path.normalize_lexically(adapt(text, style)))

std.path.normalize(path_buf)
  = PathBuf.from_path(unwrap_valid(std.path.normalize_lexically(path_buf.as_path())))
```

`normalize(PathBuf) -> PathBuf`の非失敗形は、構築済み`PathBuf`の不変条件に基づく。文字列入口にも構築済みパスと同じ字句規則を適用する。`parse_with_style`で構築したパスを`normalize_lexically`で正規化し、`to_string`で表記を取り出すと、同じ形式の`normalize_path_str`に一致する。

3互換入口をpreludeまたは浅い別namespaceへ再exportしない。入力`Path` / `PathBuf` / `string`はcall中だけ借用し、`PathStyle`はcopyする。`bool`はcopy、正規化した`Path` / `PathBuf` / `string`と`PathError`は入力storageから独立したowned値である。

## 3. セキュリティヘルパ

本節は、policyに基づくパス検証、字句上のcontainment、symlink自体の検査を区別する。字句操作の成功を、実在性やfilesystem全体の安全性の証拠として扱ってはならない。

```reml
fn validate_path(path: PathBuf, policy: SecurityPolicy) -> Result<PathBuf, PathSecurityError> !{security}
fn sandbox_path(path: PathBuf, root: PathBuf) -> Result<PathBuf, PathSecurityError>
fn is_safe_symlink(path: PathBuf) -> Result<bool, PathSecurityError> !{io, io.blocking, security}
```

**入力policyと操作が返すエラー:** `SecurityPolicy`は利用者が構築できるreadonly record、`PathSecurityError`はpath security operationだけが生成するnominal readonly recordである。

```reml
pub type SecurityPolicy = {
  allowed_roots: List<PathBuf>,
  allow_relative: bool,
  allow_symlinks: bool,
}

pub type PathSecurityError = {
  kind: PathSecurityErrorKind,
  message: string,
  path: Option<PathBuf>,
  reason: string,
}

pub enum PathSecurityErrorKind =
  | InvalidInput
  | SandboxViolation
  | SymlinkViolation
  | CapabilityDenied
  | Io

pub type SecurityError = PathSecurityError
pub type SecurityErrorKind = PathSecurityErrorKind
```

| policyのfield | 意味・条件 |
| --- | --- |
| `allowed_roots` | 各要素は空でない絶対pathで、parent componentを含まない。利用するoperationの開始時に、副作用より前に検証する |
| `allow_relative` | 相対入力を許可する。parent traversalの許可とは別であり、`..`は値にかかわらず拒否する |
| `allow_symlinks` | policy dataとして保持・検証する。`validate_path`が実際にsymlinkを追跡・検査する指定ではない |

旧field名`allow_traversal`は、M4 major reviewまで`allow_relative`へのdeprecated source aliasとして受理する。利用時にはwarningと置換fix-itを要求し、内部表現とMIRでは正準名へ正規化する。現frontendのmigration note・正規化と、CLI/LSPで適用できるTextEditの接続はF207で確認する。

**4操作の役割:** 基本公開面の`resolve_under_lexically`も、次の比較に含める。path・root・policyは呼出し中だけ借用し、成功したpathやerrorは入力storageから独立したowned値として返す。

| 操作 | 検証・解決する対象 | 実体へのアクセス |
| --- | --- | --- |
| `sandbox_path(path, root)` | component単位で字句正規化し、root配下に収まるか調べる。root内を指す絶対pathも受理する | pure。filesystem I/O、実在性、canonicalization、symlink追跡、Capability検証を行わない |
| `resolve_under_lexically(root, child)` | 相対child専用。rootは絶対path、両入力はparent componentなしとし、正規化後もroot配下であることを確認する | pure。絶対childはroot内を指していても拒否する |
| `validate_path(path, policy)` | `security` capability下でpolicyと字句制約を検証する | filesystem I/O、実在性、canonicalization、symlink追跡を行わない |
| `is_safe_symlink(path)` | 対象をfollowせずに、通常ファイルかsymlinkか、リンクtargetが条件を満たすか調べる | `io`、`io.blocking`、`security`とproviderの検査能力を伴う |

`resolve_under_lexically`と`sandbox_path`は、引数順、Path/PathBuf carrier、絶対pathの受理集合が異なる。どちらもパスの構成要素を検査する。個別リンクを調べるには `std.io.fs.inspect_symlink`、許可済みディレクトリを基準に実ファイルを開くには `std.io.fs.open_under` を使う。 [ルートを制約した読み取り](../io/reference.md#531-ルートを制約した読み取り)

**validate_pathの受理条件:** 入力と各rootを字句正規化するが、parent componentを正規化で消して許可することはしない。次の条件をすべて満たす必要がある。

| 入力・policyの条件 | 結果 |
| --- | --- |
| 不正な`allowed_roots`、または入力にparent componentがある | 拒否する |
| 相対入力で`allow_relative = false` | 拒否する |
| 相対入力で`allow_relative = true`、`allowed_roots`は空 | 許可する |
| 相対入力で`allowed_roots`が空でない | `allow_relative`がtrueでも拒否する |
| 絶対入力で`allowed_roots`は空 | 他の字句条件を満たせば許可する |
| 絶対入力で`allowed_roots`が空でない | 正規化後にいずれかのroot配下にある場合だけ許可する |

成功時は独立したowned `PathBuf`を返す。capabilityの検証をどの境界で行うかはF206でRust facadeとnative ABIを照合する。`allow_symlinks`の値や字句検証の成功を、実体のsymlink検査の代わりにしない。

**is_safe_symlinkの結果:**

| 対象・検査結果 | 返値または失敗 |
| --- | --- |
| 通常ファイル | `Ok(false)` |
| parent componentを含まない相対targetのsymlink | `Ok(true)` |
| 絶対target、またはparent traversal target | `SymlinkViolation` |
| metadata取得の失敗 | `Io` |
| providerが検査能力を提供しない | `CapabilityDenied` |

この操作はtargetの実在性やリンク先全体の安全性を保証しない。元のtargetにparent componentが含まれるかを、正規化で消す前に検査する契約と、現Rust facade/native ABIとの差はF205へ接続する。検査能力の判定もF206で照合する。

**エラーの公開境界:** `PathSecurityError`の4 fieldは読み取れるが、構造record literalで偽造してはならない。`reason`は機械処理可能な安定snake_case識別子、`message`は表示用、`kind`は公開5分類、`path`は拒否入力を表す。OS番号や内部診断metadataを公開fieldへ混入させない。diagnosticへ射影するときは、同じreasonを`metadata.security.reason`へ記録する。

`PathSecurityErrorKind`は上記5 constructorのclosed sumである。名前と意味を契約とし、数値tagやRust/C layoutを公開契約にしない。`SecurityError`と`SecurityErrorKind`はM4までのsource互換名として残すが、正準型identityはそれぞれ`PathSecurityError`と`PathSecurityErrorKind`であり、別の論理型には数えない。

## 4. 文字列ユーティリティ

文字列とstyleを明示する境界では、次の契約を用いる。通常公開の3文字列操作ではstyleを省略せずに渡す。古いaliasと入力List/Sliceの公開射影はF204で照合し、宣言と現frontendの受理範囲を区別する。

```reml
pub enum PathStyle = Native | Posix | Windows

fn normalize_path_str(text: string, style: PathStyle) -> Result<string, PathError>
fn join_paths_str(parts: List<string>, style: PathStyle) -> Result<string, PathError>
fn is_absolute_str(text: string, style: PathStyle) -> bool

fn normalize_path(text: string, style: PathStyle) -> Result<string, PathError>
fn join_paths(parts: List<string>, style: PathStyle) -> Result<string, PathError>
```

**正準の値名とconstructor:** `std.path.NATIVE`、`std.path.POSIX`、`std.path.WINDOWS`は非callableな定数の正準名である。たとえば`use std.path as P`で明示importした`P.NATIVE`を値として参照し、関数として呼ばない。

| 正準の値名 | `PathStyle`のconstructor |
| --- | --- |
| `std.path.NATIVE` | `PathStyle.Native` |
| `std.path.POSIX` | `PathStyle.Posix` |
| `std.path.WINDOWS` | `PathStyle.Windows` |

各定数は参照ごとに対応するowned `PathStyle`値をmaterializeする。現ABIでは順にtag 0、1、2へ対応するが、source契約は正準名とconstructor identityであり、数値tag自体には依存しない。旧free-standing value pathの`std.path.Native`、`std.path.Posix`、`std.path.Windows`は、M0互換aliasとしてM4 major reviewまで同じ型・canonical API IDへforwardする。

`Native`は`platform_info().os`に従う。解決やstyle差のplatform情報は`std.platform.*`を参照するが、移植的なpath意味論の正本は本章に残す。

**文字列化と互換入口:** `to_string(path: Path) -> string`はPathを呼出し中だけ借用し、字句表現を変えずに独立したowned `string`を返す。filesystem参照、正規化、style変換は行わない。

新規コードではPath carrierを使う`is_absolute`と`normalize_lexically`を優先する。文字列境界が必要な既存コードは`*_str`を利用でき、`normalize_path`と`join_paths`はさらに古い互換aliasとして残す。List入力、styleの明示、古いalias・定数のsource参照を、F204で個別に検証する。

`InvalidEncoding`と`UnsupportedPlatform`は、IDE向けには`Diagnostic.extensions["cfg"].evaluated`と併せて説明することを推奨する。

## 5. 補助 API

`components`は構築済みパスの字句componentを列挙する公開APIである。

```reml
fn components(path: PathBuf) -> List<string>
```

パスの構築と形式指定は[§2](#2-基本公開面)に従う。パスを文字列として受け渡す場合は、`to_string`が返す表記と、その表記を解釈するための`PathStyle`を伝える。

**構築済みpathからの参照:**

| 操作 | 結果と保証の範囲 |
| --- | --- |
| `components` | filesystem走査やlazy iteratorではなく、字句componentを順序どおり所有する有限`List<string>` snapshotを返す。root/prefixを保持し、`.`と`..`は構築済み`PathBuf`のinvariantに従う。空の相対`PathBuf`は空Listとなる |
| `filename`、`extension`、`parent` | filesystemを参照しない字句操作。結果がなければ`Option.None`を返し、存在するpayloadは入力storageから独立して所有される |
| `exists` | ファイルやディレクトリの存在を確認した場合は `Ok(true)`、欠落を確認した場合は `Ok(false)`。シンボリックリンクは参照先を調べ、参照先が欠落した場合は `Ok(false)` |

`exists` のエラーは、権限不足を `IoErrorKind.PermissionDenied`、空のパスやNUL、ホスト形式と異なるパスを `IoErrorKind.InvalidInput`、存在確認を提供しない実行環境を `IoErrorKind.UnsupportedPlatform` で返す。実ファイルを調べるCLI実行では `--capability filesystem` を指定する。`let present = try exists(path)` と書くと確認失敗を呼出し元に伝え、確認できた結果を真偽値として使える。結果は確認時点の情報として扱う。 [N84の採用仕様](decisions/rationale.md#n84-existsの欠落と確認失敗)

componentのroot/prefix・dot処理とOption境界は、[採用済みの字句契約](../io/decisions/p50-io-filesystem-path-portable-std-multi-layer-gap-004-architecture-decision.md)に従う。現Rust facade/native ABIの結果差はF209で照合する。snapshotの所有権と入力の借用は[§8](#8-値グラフと所有権)を参照する。

**パス値の相対化:** `relative_to(base: Path, target: Path) -> Result<Path, PathError>`は、`base`を基準ディレクトリとする相対パスを返す。入力は呼出し中だけ借用し、成功したパスを入力と同じ形式のowned値として返す。両パスを字句正規化し、共通の構成要素を除いて基準からの上向きの移動と目的地の残りを組み立てる。同じ位置を表す入力の結果は`.`になる。処理は純粋で、シンボリックリンクの解決や作業ディレクトリの取得を行わない。

同じルートの絶対パス同士を相対化できる。相対パス同士は共通の起点からの指定として扱う。Windows形式では、共通部分とUNCのサーバー名・共有名をASCIIの大文字・小文字を区別せずに照合する。ドライブ相対パス同士で同じドライブを指定する場合や、ドライブを省略したルート付きのパス同士も、共通の起点として扱える。相対結果の先頭の構成要素がドライブ接頭辞として解釈される表記の場合は、`.\`で始めて構成要素としての解釈を保つ。

| `PathErrorKind` | 相対化を行えない条件 |
| --- | --- |
| `StyleMismatch` | 入力が保持するパス形式が異なる |
| `RootMismatch` | ルートが異なる。例として、異なるドライブ、異なるUNC共有がある |
| `MixedAbsoluteRelative` | 一方が絶対パス、他方が相対パスである |
| `MissingBaseContext` | 共通の起点を確定する追加情報が必要である。例として、ドライブ相対の`C:logs`とドライブを指定しない`results`、`../logs`を基準に`results`へ戻る場合がある |

Rustの文字列補助関数`reml_runtime::path::relative_to(base, target, style)`は、形式を別引数で受け取り、ルートが異なる場合は正規化した`target`を返す互換契約を持つ。 [N85の採用決定](decisions/rationale.md#n85-relative_toの相対パス保証)

## 7. 公開MIRの字句Path slice

本節は、公開MIR engineが扱う字句操作の範囲と、対応する公開契約を区別する。`Path`と`PathBuf`は文字列と区別したtagged valueとして保持する。

| 操作 | 対応する公開の返値・失敗契約 |
| --- | --- |
| `from_string` | 直接`Path`を返す互換入口 |
| `path` | `Result<PathBuf, PathError>`。空文字とNULは`PathError`で拒否する |
| `normalize` | 構築済み`PathBuf`を受け、非失敗形の`PathBuf`を返す |
| `normalize_lexically` | `Path`を受け、`Result<Path, PathError>`を返す正準入口 |
| `is_absolute` | `Path`を受け、`bool`を返す正準入口 |
| `sandbox_path` | `Result<PathBuf, PathSecurityError>`。root非絶対、入力またはrootのparent component、字句正規化後のroot逸脱を拒否する |
| `resolve_under_lexically`、`resolve_under` | `Result<Path, PathSecurityError>`。第1引数の絶対ルートの下で第2引数の相対パスを解決する。絶対の第2引数は `relative_path_denied` として拒否する |

`path`の入力エラーと`sandbox_path`のsecurity errorを一括して同じ型へ写してはならない。`PathError`は§2の3 field、`PathSecurityError`は§3の4 fieldを公開する。

MIRの `sandbox_path` と `resolve_under_lexically` は字句正規化の前に元のパスの `..` を検査する。失敗時の `PathSecurityError` は `kind`、`message`、`path`、`reason` を持つ。 公開CLIでの照合結果

このsliceの`sandbox_path`が定めるのはcomponent単位の字句containmentである。実filesystemのcanonicalization、symlink追跡、実在性、platform固有prefixの完全同等性はruntime ownerの別契約であり、公開MIRの成功だけから一般化しない。

## 8. 値グラフと所有権

次の操作は、入力の参照を呼出し中だけ借用する。結果の所有権が呼び出し側へ移ることと、入力の所有権を消費することを区別する。

| 操作 | 返値と所有する内容 |
| --- | --- |
| `from_string` | 入力文字列から独立したowned `Path` |
| `path` | 正常・異常とも独立したowned `Result<PathBuf, PathError>`。空文字、null表現、不正なNULを含む入力はowned `Err` |
| `exists` | owned `Result<bool, IoError>`。エラーには調べたパスと操作名 `exists` を含める |
| `is_safe_symlink` | owned `Result<bool, PathSecurityError>`。入力carrierを保持せず、成功payloadまたはエラーrecordは入力ownerから独立する |
| `sandbox_path` | owned `Result<PathBuf, PathSecurityError>`。`Ok`は正規化・root解決後の独立した`PathBuf`で、入力ownerをpayloadとして再利用しない。`Err`は`kind`、`message`、任意の入力path snapshot、`reason`を所有する |
| `to_string` | 借用した`Path`のpayloadをaliasしないowned `string` |
| `validate_path` | `PathBuf`とreadonly `SecurityPolicy`を借用し、正常時の正規化済み`PathBuf`と異常時の`PathSecurityError`を独立して所有する |

**native bridgeの表現:** `Path`と`PathBuf`は、具体的な形式を示す内部タグとReml ARC文字列のpayloadを持つ。返却されたownerはnative呼出し側が一度解放する。

同じ型の`Path`同士または`PathBuf`同士の`==`は、保存された形式と表記がともに一致すれば`true`を返す。`!=`はその結果を反転する。表記は保存されたUnicodeスカラ値の列で比較し、大文字と小文字、合成済みの文字と結合文字列、区切りや`.`の有無を区別する。比較そのものは純粋な値操作である。

`a//./b`と`a/b`の表記をそろえて比較するには、同じ形式で`normalize_lexically`を適用する。ファイル実体の同一性は`std.io.fs.same_file`で調べる。パスのハッシュを提供する場合は、等値比較と同じ形式・表記の組を使う。 [同一ファイルの判定](../io/reference.md#53-filesystem-path操作) [N83の採用決定](decisions/rationale.md#n83-パスの値比較字句正規化実体の比較)

`Path`、`PathBuf`、`PathError`、`PathSecurityError`はgeneric Reml ARCのcopy/drop対象である。後続の型再整形でtagged path専用表現へ移行する場合も、ここで定めた借用/ownedの境界と、参照数が最後に減るときの値グラフの再帰的解放（last-drop）を維持する。

<a name="6-互換注記"></a>

## 互換と移行

旧`2-7-core-io-path.md`のPath部分を本章へ移した。`std.io`からの補助参照は維持するが、pathの契約を定める責務は本章へ集約する。

file watcherは引き続き`std.io`の責務である。本章はpath、glob、sandboxを扱い、watcherの利用条件は`std.io`で確認する。
