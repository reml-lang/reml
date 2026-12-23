# `std.db`

> 現行物理互換名: `std.db`, `std.db.migration`
>
> 論理配置: `official.db`、`official.db.migration`（公式 package `reml-official-db`）
>
> 目的: DB package の接続・query・transaction と、migration の計画・検証・実行・復旧の契約を定義する。現行の `std.db.migration.*` と公式 package 側の配置を読み分ける。

## 0. 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 効果タグ | `@pure`, `effect {diagnostic}`, `effect {audit}`, `effect {io}`, `effect {migration}`, `effect {db}`, `effect {io.async}`, `effect {write}`, `effect {mem}` |
| 現行物理互換名 | `std.db`, `std.db.migration` |
| 論理正準配置 | `official.db`、`official.db.migration`（`reml-official-db` / independent semver） |
| 契約参照モジュール | `std.errors.diagnostic`, `std.system.audit`, `std.system.inspect`, `std.collections.table`, `std.encode.schema` |
| 相互参照 | [`std.system`](../system/reference.md), [`std.encode`](../encode/reference.md), [`std.math`](../math/reference.md) |

効果タグ欄は章全体の案内である。個別 API の効果は、§1.3・§2・§3の署名と説明で確認する。一覧のすべての効果を各 API に要求するものではない。「正式仕様」は文書の区分を表し、処理系・実行方式・target ごとの対応状況は§1.4の範囲を別に確認する。

## 1. 位置付け

本章は DB 系列の正本章である。DB package の基盤と migration の運用を定め、schema 自体のモデル・評価とは責務を分ける。

| 確認する対象 | 正本と責務 |
| --- | --- |
| 接続、query、transaction などの package 基盤 | 本章§1.3の `official.db.*`。package の利用条件と公開契約を定める。 |
| migration の運用、バックアップ、ロールバック、検証実務 | 本章の `std.db.migration.*`。公式 package 側の論理配置との関係は§1.1に従う。 |
| schema モデル、schema diff、品質評価、統計 | [`std.encode`](../encode/reference.md) の `std.encode.schema.*`。 |

接続やトランザクションを利用する場合は、[公式パッケージへの配置](#11-product--package-投影)を確認してから[接続とクエリの公開契約](#13-reml-official-db-package-基盤)へ進む。スキーマを移行する場合は[計画](#2-stddbmigration-側の計画-api)を作り、[検証・実行・復旧](#3-stddbmigration-側の要約運用境界)の条件を確認する。

### 1.1 product / package 投影

**論理配置と現行の物理面。** 次の7 APIの論理正準配置は `official.db.migration.*` であり、API ID を維持する。

`backup_before_migration`、`diff_to_table`、`estimate_migration_cost`、`render_summary`、`rollback_migration`、`validate_migration`、`verify_migration`

配置 owner は公式 package `reml-official-db`（`PKG-OFFICIAL-DB`）である。version 管理には独立した semver（independent semver）を使い、portable std や prelude へ再exportしない。現行 compiler / runtime の `std.db.migration.*` は、移行期間の配置互換面（`placement-compatibility`）として、既存の型契約、direct-native route、provider symbol を維持する。

**artifact への接続と利用条件。** checksum 検証済みの `reml-official-db@0.1.0` artifact から versioned package symbol へ接続する操作は、次の6 APIである。既存 `std.db.migration.*` と同じ API ID、signature、provider の意味を維持する。

| 操作 | 要求する利用条件 |
| --- | --- |
| `backup_before_migration`、`rollback_migration`、`validate_migration`、`verify_migration` | package 依存と `experimental_migration` feature。 |
| `diff_to_table`、`render_summary` | package 依存だけを要求する。 |

`estimate_migration_cost` は論理配置の対象に含まれる。上の表は、この版でパッケージ成果物に接続する6 APIの条件を示す。package artifact または resolver 統合がない target では、`official.db.migration.*` の実行可能面を unsupported とする。core compiler の checked std registry へ `official.db.*` を builtin として注入しない。feature が有効でない場合に、別の処理へ暗黙に fallback しない。

**互換面を変更する条件。** `std.db.migration.*` の削除、rename、警告導入には、別 RFC、移行期間、明示的な destructive migration authorization を要求する。

### 1.2 本章の読み方

利用条件を確認してから、必要な操作の契約へ進む。

| 確認したいこと | 読む範囲 |
| --- | --- |
| 論理配置、物理互換面、package 依存と feature | §1.1 |
| DB package の公開入口と対応する実行範囲 | §1.3・§1.4 |
| `std.db.migration.plan` / `verify` / `run` / `rollback` の基本契約 | §2 |
| CLI / review tool / 監査ログへ渡す要約形式と運用境界 | §3 |
| `std.encode` / `std.system` との責務分担 | §4 |

### 1.3 `reml-official-db` package 基盤

`official.db` は、package lock で checksum を検証した `reml-official-db` artifact に明示依存する module だけに公開する。core checked std には含めない。

依存がない module、package identity が異なる場合、lock と artifact の checksum が一致しない場合は、名前解決前または artifact 検証時に拒否する。

**接続・リソース・マイグレーションの入口。**

```reml
fn connect(url: SecretText, options: ConnectOptions) -> Result<Connection, DbError> !{db, io.async}
fn pool(url: SecretText, options: PoolOptions) -> Result<Pool, DbError> !{db}
fn acquire(pool: Pool, deadline: Option<Deadline>) -> Result<PooledConnection, DbError> !{db, io.async}
fn health(connection: Connection) -> Result<DbHealth, DbError> !{db, io.async}
fn close<T: DbResource>(resource: T) -> Result<(), DbError> !{db}
fn secret_text(text: string) -> Result<SecretText, DbError>
@must_use
fn query.bind<T: DbEncode>(statement: Statement, name: Parameter, value: T) -> Result<Statement, DbError>
fn query.close(rows: RowStream) -> Result<(), DbError> !{db}
fn migration.apply<T>(connection: &write Connection, plan: MigrationPlan<T>, deadline: Deadline) -> Result<MigrationReport, MigrationError> !{db}
```

`Connection`、`Pool`、`PooledConnection`、`Statement`、`RowStream` は package provider が発行する opaque resource である。`DbResource` は、この閉じた resource 集合だけに実装する。generic `close` は、任意の値や異なる provider の handle を受理しない。

resource identity の kind、provider generation、一回性を検証する。stale、二重 close、異なる kind・provider の利用は、安定した `DbError` へ写像する。`SecretText` の内容は debug、display、diagnostic、audit に出さない。

| 操作 | 成功・失敗と所有の契約 |
| --- | --- |
| `query.bind` | 新しい引数を保持する別の `Statement` を返す。戻り値を式文として捨てた場合は `@must_use` の診断を出す。 |
| `migration.apply` | 成功時だけ、commit 済みの `MigrationReport` を返す。step または deadline の失敗時は、rollback 済みの `MigrationError` を返す。 |

**クエリとプールの入口。**

```reml
fn query.prepare<C: DbSession>(connection: &write C, sql: Text) -> Result<Statement, DbError> !{db}
fn query.execute<C: DbSession>(connection: &write C, statement: Statement, deadline: Option<Deadline>) -> Result<ExecuteResult, DbError> !{db, io.async}
fn query.execute_with_args<C: DbSession>(connection: &write C, statement: Statement, arguments: Map<string, bytes>, deadline: Option<Deadline>) -> Result<ExecuteResult, DbError> !{db, io.async}
fn query.query<C: DbSession>(connection: &write C, statement: Statement, options: QueryOptions) -> Result<RowStream, DbError> !{db, io.async}
fn query.query_with_args<C: DbSession>(connection: &write C, statement: Statement, arguments: Map<string, bytes>, options: QueryOptions) -> Result<RowStream, DbError> !{db, io.async}
fn query.next(rows: &write RowStream) -> Result<Option<Row>, DbError> !{db, io.async}
fn query.parameter(text: string) -> Result<Parameter, DbError>
fn query.get_bytes(row: Row, column: string) -> Result<bytes, DbError>
fn query.get<T: DbDecode>(row: Row, column: Column) -> Result<T, DbError>
fn query.decode<T: RowDecode>(row: Row) -> Result<T, DbError>
fn register_driver(driver: Driver) -> Result<(), DbError> !{runtime}
fn release(connection: PooledConnection) -> Result<(), DbError> !{db}
```

`DbSession` は `Connection`、`PooledConnection`、および後述の `Transaction` に実装する sealed trait である。

可変ローカルのセッションや `RowStream` は変数名をそのまま引数に渡す。呼び出しの間だけ可変借用される。

| 操作 | 入力・返値・状態の契約 |
| --- | --- |
| `prepare` | 空または空白だけの query を拒否する。生成した `Statement` は SQL 文字列を独立して所有する。 |
| `execute`、`query` | 接続とステートメントを借用し、ステートメントに保存した引数を使う。期限超過、行数上限ゼロ、無効なリソースは `DbError` を返す。 |
| `execute_with_args`、`query_with_args` | この実行で渡した引数を、ステートメントに保存した同名の引数より優先する。保存済みの引数は引き続き後続の実行で使える。 |
| 実行開始時に必須引数が不足 | `DbError.code` は `official.db.missing_parameter`。`DbError.parameter` は SQL に最初に現れる不足した引数名を `Some(name)` で保持する。 |
| `query`、`query_with_args` の `RowStream` | 実行開始時の SQL と確定した引数から、独立して所有する行を生成する。別の引数で再実行した場合や元のステートメントを閉じた場合も、元の行を読み続けられる。接続、プールの貸出、トランザクションの操作はそれぞれの寿命に従う。 |
| `next` | stream ごとの cursor を単調に進める。終端後は繰り返し `None` を返す。 |

`Column` は名前または zero-based index を表す。`get<T: DbDecode>` と `decode<T: RowDecode>` の型付き変換は、package 内の codec witness が担う。decode の失敗と、column が存在しない場合を区別する。

メモリプロバイダーでは、SQL 中の `:name` を名前付き引数として扱う。名前に使える文字は ASCII の英数字と `_` である。引用符、コメント、`::` で始まる型変換に含まれる名前は引数として数えず、同じ引数名は一度だけ検査する。`query.parameter` はこの名前を `Parameter` にする。各実行の引数は、名前からエンコード済みの `bytes` へのマップとして渡す。`query.get_bytes` は列を名前で指定してバイト列として読み、存在しない列には `official.db.unknown_column` を返す。

Reml のネイティブ境界では、読み取り専用の `DbError` に `code` と `parameter` を保持し、読み取り専用の `ExecuteResult` に `rows_affected` を保持する。`parameter` は名前を伴わない失敗では `None` になる。`ConnectOptions` と `TransactionOptions` の `read_only` は `bool`、`PoolOptions.maximum_connections` と `QueryOptions.maximum_rows` は `int` である。`secret_text` で構築した `SecretText` は接続先の表示・診断に含めない。

versioned C ABI では型 parameter を直接表現せず、row bytes を owned erased value として返す。具体型の復元は、選択済み witness を使う package 側の adapter 境界で行う。

| 操作・状態 | registry と lease の契約 |
| --- | --- |
| `register_driver` | package-local registry に driver scheme を一度だけ登録し、空・不正な scheme と重複を拒否する。core std registry は変更しない。fixture provider の `memory:` 対応を、新規 driver 登録の証拠へ読み替えない。 |
| `release` と pool close | `release` は pool の lease 数を一度だけ減らす。pool close 後は新規 acquire を停止する。close 前に発行した lease は引き続き release でき、二重 release は `AlreadyClosed` となる。 |

**transaction と savepoint の入口。** 第3の package 実装 slice は、次の6入口を扱う。

```reml
fn transaction.begin(connection: &write Connection, options: TransactionOptions) -> Result<Transaction, DbError> !{db, io.async}
fn transaction.commit(transaction: Transaction) -> Result<(), DbError> !{db, io.async}
fn transaction.rollback(transaction: Transaction) -> Result<(), DbError> !{db, io.async}
fn transaction.savepoint(transaction: &write Transaction, name: Text) -> Result<Savepoint, DbError> !{db}
fn transaction.rollback_to(transaction: &write Transaction, savepoint: Savepoint) -> Result<(), DbError> !{db}
fn transaction.with_transaction<T>(connection: &write Connection, options: TransactionOptions, run: (Transaction) -> Result<T, DbError>) -> Result<T, DbError> !{db, io.async}
```

`Transaction` は一意終端 owner である。同じ `Connection` 上で同時に live にできるのは1件だけである。`commit` と `rollback` は owner を一度だけ消費し、二重終端と終端後の利用を `AlreadyClosed` へ写像する。

`Transaction` は query API の `DbSession` として利用できる。親 connection や別 provider の transaction へ読み替えてはならない。

`Savepoint` は、親 transaction の identity と作成順を保持する子 owner である。

| 条件・操作 | Savepoint の扱い |
| --- | --- |
| 空の名前、同じ transaction 内で live な同名 | 拒否する。 |
| `rollback_to` に別 transaction の savepoint を渡す | `InvalidSavepoint` として拒否する。 |
| `rollback_to` を行う | 対象より後に作成された savepoint を即時失効させる。対象自身は live のまま維持する。 |
| transaction が終端する | 残るすべての savepoint を失効させる。 |

`with_transaction` は callback の結果に従って次のように動作する。

| callback の結果 | 処理と返す失敗 |
| --- | --- |
| `Ok` | この場合だけ commit する。 |
| `Err` | rollback を一度だけ試み、元の `DbError` を返す。 |
| panic 相当の境界失敗 | rollback 後に `CallbackFailure` へ正規化する。 |

generic `T` と callback closure を C ABI へ直接露出しない。versioned ABI では erased callback / result carrier を使い、具体型の検証と復元は package adapter が担う。

### 1.4 availability

対応範囲は、provider の種類と実行証拠を分けて確認する。

| 対象 | 対応範囲の境界 |
| --- | --- |
| 最初の実行 provider | 決定的な `memory:` fixture だけである。 |
| 実 DB 製品、資格情報を使う network 接続、JIT、Wasm、Linux、Windows | supported とはしない。 |
| macOS arm64 のフロントエンドと LLVM AOT | 解決済み公式パッケージを用い、実行引数、再バインド、行ストリーム、接続・プール・トランザクションの各セッションをメモリプロバイダーで検証した。 |
| 公開 MIR | `not-audited`。 |

Rust 側の in-memory provider の unit test だけを、実 DB との互換性の証拠へ読み替えてはならない。

## 2. `std.db.migration` 側の計画 API

```reml
fn validate_migration<T>(old: Schema<T>, new: Schema<T>) -> Result<MigrationPlan<T>, MigrationError> // `@pure`
fn estimate_migration_cost<T>(plan: MigrationPlan<T>) -> Result<MigrationCost, MigrationError>      // `@pure`
fn backup_before_migration<T>(schema: Schema<T>, data: T, backup_path: Path) -> Result<BackupHandle, MigrationError>
fn rollback_migration<T>(backup: BackupHandle) -> Result<T, MigrationError>
fn verify_migration<T>(old_data: T, new_data: T, schema: Schema<T>) -> Result<(), ValidationError>
```

| 操作 | 責務上の区分 |
| --- | --- |
| `validate_migration`、`estimate_migration_cost` | `std.db.migration.plan` |
| `verify_migration` | `std.db.migration.verify` |
| `backup_before_migration`、`rollback_migration` | `std.db.migration.run` / `rollback` |

バックアップ、ロールバック、検証を分離し、CLI、review tool、監査が段階的に利用できるようにする。

**公開型と所有権。** `BackupHandle`、`MigrationCost`、`MigrationError` は型引数0、`MigrationPlan<T>` は型引数1の、操作生成専用 opaque 型である。利用者による raw 構築は認めない。`MigrationPlan<T>` の `T` は、公開型同一性を保持する phantom parameter である。

`validate_migration` の `Ok<MigrationPlan>`、`estimate_migration_cost` の現行 ABI の `Ok<MigrationCost>`、`backup_before_migration` の `Ok<BackupHandle>` は、Rust 側 payload を Reml ARC の `foreign-owner` に載せた owned value である。外側の `Result` が payload を所有し、最後の owner が drop されたときに、入れ子の Rust 値も一度だけ破棄される。

`estimate_migration_cost` と `rollback_migration` は入力 owner を借用し、呼出し後も入力の所有権を移動・解放しない。返す値は入力から独立した owned value である。型タグが無効な場合や payload が null の場合は、`migration.decode.invalid` として扱う。

`MigrationError` は `code` と `message` を分離して保存する nominal owner である。表示用の結合文字列は診断 projection に限って使い、正準 payload にはしない。

`verify_migration` の `ValidationError` は `code` と `message` を持つ。現行 native provider は、`string` の値の不一致を `migration.verify.data_mismatch`、機能が無効な構成を `migration.experimental.disabled`、schema carrier を読み取れない場合を `migration.decode.invalid` で返す。

**実装注記。** planning、backup、rollback、verify の native provider は `experimental_migration` を要求する。現在の backup / rollback / verify の実行証拠は `T = string` に限定する。他の `T` を supported へ昇格しない。

以下は、記録の日付時点の検証範囲を保持した履歴である。履歴中の「current contract」は当時の範囲を指し、現在の全型・実行方式・target の実証とは区別する。

<details>
<summary>2026-04-11のplanning・verify・backup/rollback検証履歴</summary>

2026-04-11 時点の fixed pipeline owner は planning lane の [std-canonical-db-migration-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-db-migration-smoke.reml)、[std-canonical-db-migration-added-field-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-db-migration-added-field-smoke.reml)、[std-canonical-db-migration-removed-field-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-db-migration-removed-field-smoke.reml)、[std-canonical-db-migration-changed-field-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-db-migration-changed-field-smoke.reml)、[std-canonical-db-migration-required-changed-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-db-migration-required-changed-smoke.reml) に加えて、verify lane の [std-canonical-db-migration-verify-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-db-migration-verify-smoke.reml) と [std-canonical-db-migration-verify-mismatch-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-db-migration-verify-mismatch-smoke.reml)、backup/rollback lane の [std-canonical-db-migration-backup-rollback-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-db-migration-backup-rollback-smoke.reml) と [std-canonical-db-migration-backup-invalid-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-db-migration-backup-invalid-smoke.reml) である。current contract は planning lane の empty / added / removed / changed(data_type) / changed(required)、`verify_migration(string, string, Schema<string>)` の equality / mismatch、`backup_before_migration(Schema<string>, string, Path)` / `rollback_migration(BackupHandle)` の round-trip / invalid-path に限定する。当時の出力名は [移行試験の入力と出力名](../decisions/smoke-history.md#stddb) を参照する。

</details>

### 2.1 schema 差分との接続

本節は、[`std.encode`](../encode/reference.md)で定義する `std.encode.schema.plan` の接続契約を参照する。以下はその署名である。DB 運用の `MigrationPlan<T>` を返す API は§2で定める。

```reml
fn plan<T>(old: Schema<T>, new: Schema<T>) -> ChangeSet                        // `@pure`
```

`plan` が返す `ChangeSet` の構造は、[`std.encode`](../encode/reference.md) の `std.encode.schema.diff` を正本とする。

- `MigrationRiskLevel` は `None | Low | Medium | High | Critical` を正準名とする。

## 3. `std.db.migration` 側の要約・運用境界

```reml
fn diff_to_table(diff: ChangeSet) -> Table<string, Json>   // `effect {write}`
fn render_summary(diff: ChangeSet, fmt: OutputFormat) -> string // `effect {mem}`
```

| 操作 | 表示上の役割 |
| --- | --- |
| `diff_to_table` | CLI や監査ログ向けに、差分を表形式へ変換し、所有する `Table` を返す。各パスの値は変更後の `Json`、存在しなければ変更前の `Json`、どちらもなければ JSON の null とする。 |
| `render_summary` | review や report 向けに、人が読むための要約を返す。 |

### 3.1 CLI / ツール境界

次の5コマンドは、いずれも `QualityReport` または `ChangeSet` と互換な JSON を返す。

- `reml-data validate`
- `reml-data diff`
- `reml-data migrate`
- `reml-data quality run`
- `reml-data stats collect`

| 共通に扱う対象 | 契約 |
| --- | --- |
| 終了コード | `attach_exit_code(diag)` は、CLI 側の終了コード決定を pure に保つ補助 API とする。 |
| 診断・監査の metadata | `audit_id` と `diagnostics[].locale` を CLI / LSP / 監査ログで共通に保持する。 |

### 3.2 監査イベント ID

イベントの識別子、出所、主なフィールドを次の表で対応付ける。

| イベント ID | 出所 | 主なフィールド |
| --- | --- | --- |
| `reml.data.validate` | `reml-data validate` | `audit_id`, `diagnostics`, `profile`, `stats` |
| `reml.data.migrate` | `reml-data migrate` | `audit_id`, `changes`, `duration_ms`, `status` |
| `reml.data.rollback` | `reml-data migrate --rollback` | `audit_id`, `actions`, `reason` |
| `reml.data.quality` | `reml-data quality run` | `audit_id`, `profile`, `findings`, `severity_max`, `stats` |
| `reml.data.quality.rule` | `register_quality_rule`, `reml-data quality rules list` | `rule_id`, `scope`, `severity`, `owner` |

| 照合する値 | 一致・不一致の扱い |
| --- | --- |
| `severity_max` | CLI 出力と監査ログで一致しない場合は、`DataQualityMismatch` を生成して失敗させる。 |
| `audit_id` | `QualityReport` と監査イベントの両方で同じ値を共有する。 |

## 4. encode / system との境界

| 本章と関連する対象 | 正本・参照先 |
| --- | --- |
| schema モデル、builder、schema diff、quality、stats、advanced schema ops | [`std.encode`](../encode/reference.md) の `std.encode.schema.*`。 |
| manifest | [`std.encode`](../encode/reference.md) の `std.encode.manifest.*`。 |
| 互換プロファイル、run config 解決 | [`std.system`](../system/reference.md) の `std.system.config.*`。 |

本章は、`official.db.*` の package 基盤と、現行物理互換面 `std.db.migration.*` の運用を扱う DB 側の正本章である。論理配置との関係は§1.1、package 基盤の公開契約は§1.3に従う。
