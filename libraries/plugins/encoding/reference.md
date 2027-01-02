# 書庫の公式パッケージ

<a name="公式-encoding-packages--archivemimetoml"></a>

まず[対象と標準ライブラリとの境界](#対象と標準ライブラリとの境界)で利用条件を、[パッケージの識別と有効化](#パッケージの識別と有効化)で登録条件を確認する。機能ごとの契約は、次の順で読む。

| 扱う機能 | 読む範囲 |
| --- | --- |
| 書庫処理 | [公開 API・型・所有権](#officialarchive-の操作)と[書庫処理の安全条件](#書庫処理の安全条件) |

<a name="0-仕様メタデータ"></a>

## 対象と標準ライブラリとの境界

- 状態: experimental
- 対象package: `reml-official-archive`
- 公開namespace: `official.archive`
- versioning: package ごとに独立したセマンティック バージョニング（independent semver）
- 初期実装owner: `P50-encoding-official-package-multi-layer-gap-001`

この章は、core の `std.encode` に含めない書庫処理について、公式 package の境界を定める。package は、明示依存がある場合にのみ利用できる。次の場所へ暗黙に注入してはならない。

- core checked std registry。
- prelude。

core の `std.encode` との責務の違いは、[std.encode §1](../../std/encode/reference.md#1-位置付け)を参照する。上記の `experimental` は本章の状態であり、実装・target ごとの対応状況は[提供元と対応環境](#提供元と対応環境)で別に確認する。初期実装 owner と後続 slice の証拠の対応は、実行台帳F775で照合する。

<a name="1-package-identityと解決"></a>

## パッケージの識別と有効化

| package | identity owner | namespace | ABI family |
|---|---|---|---|
| `reml-official-archive` | `PKG-OFFICIAL-ARCHIVE` | `official.archive` | `reml-official-archive-0.1-v1` |

コンパイラは、lock snapshot に一致する次の情報がある場合だけ、package 側の型・値の契約を登録する。

- package 名。
- version。
- artifact checksum。

次の場合は、型検査または artifact load 時に拒否する（fail closed）。

- 依存の欠落。
- version の不一致。
- checksum の不一致。
- 別 package の artifact による namespace の詐称。

lock 情報と artifact の検証、型・値の登録、package 間の分離を確認する際は、実行台帳F776を参照する。

<a name="2-officialarchive-公開api"></a>

## `official.archive` の操作

```reml
fn open<R: Reader>(format: ArchiveFormat, reader: R, limits: ArchiveLimits)
  -> Result<ArchiveReader, ArchiveError> !{io, io.blocking}

fn entries(reader: &write ArchiveReader)
  -> Iter<Result<ArchiveEntryInfo, ArchiveError>> !{io}

fn extract(
  reader: &write ArchiveReader,
  destination: Path,
  policy: ExtractPolicy = { allow_symlinks: false },
) -> Result<ExtractReport, ArchiveError> !{io, io.blocking}

fn close(reader: ArchiveReader) -> Result<(), ArchiveError> !{io}
```

上の宣言は4つの公開 API を示す。利用条件は[パッケージの識別と有効化](#パッケージの識別と有効化)、各型の役割は[書庫処理の型](#書庫処理の型)、所有権と終了時の条件は[書庫処理の所有権](#書庫処理の所有権)と読み合わせる。公開 trait と provider の対応は、実行台帳F777で照合する。

<a name="21-公開型"></a>

### 書庫処理の型

| 型 | 役割と制約 |
| --- | --- |
| `ArchiveReader` | 内部表現を公開しない terminal resource。package provider だけが構築できる。 |
| `ArchiveFormat` | 書庫形式を表す直和型。`ArchiveFormat.Tar` は非圧縮 POSIX USTAR を選択する。 |
| `ArchiveLimits` | [資源の上限](#資源の上限)の6個の正の `uint` を持つレコード。 |
| `ArchiveEntryInfo` | 検査済みの `path: string`、`directory: bool`、`size: uint` を持つレコード。 |
| `ExtractPolicy` | `allow_symlinks: bool` を持つレコード。`extract` で省略した場合は `{ allow_symlinks: false }` が適用される。 |
| `ExtractReport` | 公開した `destination: Path` と、処理した `entries: uint`、`input_bytes: uint`、`output_bytes: uint` を持つレコード。 |
| `ArchiveError` | 安定した `code`、`kind: ArchiveErrorKind`、`message` と[エラーと診断](#エラーと診断)の調査情報を持つレコード。 |

`Reader` は、Reml の公開 I/O trait の境界である。package 固有の raw pointer とは区別する。provider が対応できない実装は `unsupported_reader` として拒否し、成功したように扱ってはならない。

`Reader` の基本宣言は[std.io §4.2](../../std/io/reference.md#42-sibling-章への読み分け)、上限の条件は[資源の上限](#資源の上限)、エラーから診断へ渡す情報は[エラーと診断](#エラーと診断)を参照する。公開型と provider の表現の対応は、実行台帳F778で照合する。

<a name="22-所有権"></a>

### 書庫処理の所有権

| 操作 | 入力へのアクセスと結果 | 終了・失敗時の条件 |
| --- | --- | --- |
| `open` | 入力 `Reader` を消費し、`max_input_bytes` の上限内で入力を取り込む。 | 返却した `ArchiveReader` が入力を独立所有する。USTAR の entry 検査は `entries` または `extract` が行う。 |
| `entries` | `ArchiveReader` を mutable borrow し、検査済み entry 情報と最初のエラーを iterator として返す。 | USTAR 提供元の iterator は自身の情報を所有する。終了と早期 drop ではその情報だけを解放する。 |
| `extract` | reader を borrow し、公開が完了した後で `ExtractReport` を返す。 | 展開のための entry 読み取りを始める前の失敗では同じ reader を再使用できる。読み取り開始後の失敗では終端し、再試行には新しい reader が必要になる。 |
| `close` | reader の owner を消費する。 | 一度だけ terminal 化する。stale、double close、別 package の resource は安定したエラーとなる。 |

`entries` と `extract` の最初の引数には `var` の局所束縛か既存の可変参照を渡す。表の解放条件と実装の対応、失敗時の owner の扱いは、実行台帳F779で照合する。

<a name="3-archive安全制約"></a>

### 書庫処理の安全条件

[展開先のパス](#展開先のパス)ではパスの拒否条件と判定方法、[資源の上限](#資源の上限)では資源上限と失敗時の扱いを確認する。使う型は[書庫処理の型](#書庫処理の型)、所有権と解放の条件は[書庫処理の所有権](#書庫処理の所有権)と読み合わせる。

<a name="31-path-containment"></a>

#### 展開先のパス

`extract` は各 entry を一時ディレクトリへ書き込む前に、UTF-8 の path を Unicode NFC に揃え、`.` とルート内で解決できる `..` を取り除く。次の entry は拒否する。

| 区分 | 拒否する入力 |
| --- | --- |
| 絶対パス・prefix | absolute path、drive prefix、UNC prefix、バックスラッシュまたはコロンを含む path。 |
| 親ディレクトリへの移動 | destination 外へ出る `..`。 |
| 不正・過大な要素 | 制御文字、空 component、255 byte を超える component、`max_path_bytes` を超える path 全体。 |
| リンク | symlink と hardlink。`allow_symlinks: true` を指定した場合は `UnsupportedPolicy` を返す。 |
| 特殊な entry | device、socket、FIFO 等。 |
| 重複 | 正規化後の重複、通常ファイルとディレクトリの衝突、ファイルシステム上で同一になる名前。 |

containment 判定は、正規化済み component の境界で行う。文字列の prefix 比較で行ってはならない。

展開には `filesystem` の実行権限が必要になる。native provider はシンボリックリンクを辿らず展開先の親を開く。親は実行ユーザーが所有し、他のユーザーへ書き込みを許さない必要がある。パスを安全に辿れない場合は `UnsafeDestination` を返す。entry の作成と削除は、同じファイルシステム上に作成した専用の一時ディレクトリのディレクトリ記述子を起点に行う。

すべての entry と終端の検査を終えた後、展開先の親で上書きなしの原子的な rename を一度行う。事前検査時に展開先が存在する場合も、公開までの間に展開先を作られた場合も `DestinationExists` を返す。ファイルシステムが排他的 rename を提供しない場合は読み取り開始前に `UnsupportedPlatform` を返す。失敗時は一時ディレクトリの削除を試み、削除できない場合は元のエラーと残存情報を返す。 [N186の採用仕様](decisions/rationale.md#n186-アーカイブ展開の検証公開再試行)

字句上の Path 操作は[std.path §2.1](../../std/path/reference.md#21-正準字句操作と互換入口)、provider の対応範囲は[提供元と対応環境](#提供元と対応環境)を参照する。作用前の拒否と provider ごとの検査の対応は、実行台帳F780で照合する。

<a name="32-resource-limits"></a>

#### 資源の上限

全操作は少なくとも次の上限を0より大きい有限値として検証する。

| 上限の識別子 | 対象 |
| --- | --- |
| `max_entries` | 展開する entry 数。 |
| `max_input_bytes` | 入力から読み取る byte 数。 |
| `max_output_bytes` | ファイルに書き込む合計 byte 数。 |
| `max_expansion_ratio` | 入力全体に対する出力の比率の上限。 |
| `max_path_bytes` | 正規化前後の path 全体の UTF-8 byte 数。 |
| `max_iterations` | USTAR の entry ヘッダー、終端と後続のゼロパディングを確認する回数。 |

上限超過時は、次のように処理する。

- 部分成功に見せない。
- 超過した上限の識別子と、停止時点の処理件数・入出力 byte 数を持つ `LimitExceeded` を返す。

整数 overflow、unknown size、zero-progress decoder も、同じ fail-closed 規則に従う。

上限値の成立条件と失敗時の情報は実行台帳F781、エラーから診断へ渡す情報は[エラーと診断](#エラーと診断)を参照する。

<a name="5-errorとdiagnostic"></a>

## エラーと診断

`ArchiveError`は少なくとも次を満たす。

| 対象 | 条件 |
| --- | --- |
| code と kind | package 固有の安定 code と closed kind を持つ。 |
| message と audit | raw payload、全 archive 内容、任意 header 本文を複製しない。 |
| entry path と offset | 上限付き・sanitized metadata として保持する。 |
| nested I/O failure | 公開情報を失わない Diagnostic へ変換できる。 |
| 資源の不正 | invalid handle、wrong resource kind、foreign provider generation を区別する。 |

`ArchiveError` の `byte_offset: Option<uint>` と `entry_path: Option<string>` は判明した失敗位置を示す。`checked_entries`、`input_bytes`、`output_bytes` は停止時点の件数・byte 数、`limit: Option<string>` は超過した上限の識別子、`io_code: Option<int>` は提供元の OS エラー番号を示す。`reader_reusable: bool` は同じ reader を使って再試行できるかを示す。

`cleanup_error: Option<string>` と `remaining_path: Option<string>` は一時ディレクトリの削除にも失敗したときに設定する。元の `code`、`kind`、失敗位置と検査結果も保持する。

次を公開 failure envelope として使用しない。

- panic。
- null。
- 空 success。
- process abort。

公開型の境界は[書庫処理の型](#書庫処理の型)を参照する。失敗から診断へ保持する情報と資源の区別は実行台帳F788で照合する。

<a name="6-availability"></a>

## 提供元と対応環境

証拠のある環境は macOS arm64 native runtime と LLVM AOT。解決済み package artifact を使用し、決定的な fixture に加え、`ArchiveFormat.Tar` の非圧縮 POSIX USTAR を `std.io` のファイル `Reader` から実ファイルシステムへ展開する経路を対象とする。USTAR の対応 entry は通常ファイルとディレクトリ。

次は個別証拠がない限りnot-auditedまたはunsupportedとする。

| 対象 | 個別証拠が必要な範囲 |
| --- | --- |
| 形式の相互運用 | 一般的な ZIP/TAR 等との完全相互運用 |
| 入力 | arbitrary user-defined Reader |
| 追加形式・操作 | ZIP、GNU/PAX 拡張、圧縮済み書庫 |
| target・実行方式 | Linux、Windows、JIT、Interpreter、Wasm/WASI |

unsupported target では、安定した target/package availability 診断を返す。package symbol 欠落や link error へ落としてはならない。

本章の位置付けは[対象と標準ライブラリとの境界](#対象と標準ライブラリとの境界)、必要な検証は[検証要件](#検証要件)を参照する。artifact・provider・target・実行方式ごとの証拠は実行台帳F789で照合する。

<a name="7-検証要件"></a>

## 検証要件

packageごとに次を検証する。

| 検証対象 | 確認する内容 |
| --- | --- |
| 1. 登録境界 | 明示依存ありの型・値登録と、依存なし・checksum 不一致・別 package identity の拒否。 |
| 2. 形式・I/O・上限 | 正常系、truncated/invalid format、unknown tag、I/O failure、limits 超過。 |
| 3. 資源の不正 | stale、double terminalization、cross-kind、cross-package、foreign generation の拒否。 |
| 4. owner の解放 | iterator の早期 drop、callback/stream failure、nested Diagnostic を含む全 owner の解放。 |
| 5. 検証と公開 | パスと entry の拒否、上限超過、既存の展開先、公開時の競合、一時ディレクトリの削除失敗、読み取り開始前後の reader 状態。 |
| 6. ABI・実行環境 | native AOT symbol、所有権 lowering、allocation/free 均衡、および unsupported target 診断。 |

登録と解決は[パッケージの識別と有効化](#パッケージの識別と有効化)、所有権は[書庫処理の所有権](#書庫処理の所有権)、パスと上限は[書庫処理の安全条件](#書庫処理の安全条件)、失敗情報は[エラーと診断](#エラーと診断)、対応範囲は[提供元と対応環境](#提供元と対応環境)を参照する。6要件と個別の証拠・未確認範囲の対応は、実行台帳F790で照合する。
