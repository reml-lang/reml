# `official.db`

> 正準名: `official.db`, `official.db.query`, `official.db.transaction`（公式 package `reml-official-db`）
>
> 目的: データベースへの接続、query、transaction の契約を定める。

`std` に DB の API はない。スキーマの移行（`std.db.migration`）は2026年12月に外した。移行の計画と復旧は、使うプログラムかデータベースの道具で行う。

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
```

`Connection`、`Pool`、`PooledConnection`、`Statement`、`RowStream` は package provider が発行する opaque resource である。`DbResource` は、この閉じた resource 集合だけに実装する。generic `close` は、任意の値や異なる provider の handle を受理しない。

resource identity の kind、provider generation、一回性を検証する。stale、二重 close、異なる kind・provider の利用は、安定した `DbError` へ写像する。`SecretText` の内容は debug、display、diagnostic、audit に出さない。

| 操作 | 成功・失敗と所有の契約 |
| --- | --- |
| `query.bind` | 新しい引数を保持する別の `Statement` を返す。戻り値を式文として捨てた場合は `@must_use` の診断を出す。 |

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
