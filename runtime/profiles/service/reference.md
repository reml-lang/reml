# HTTP サービスのランタイムプロファイル

<a name="http-service-runtime-profile"></a>

同じ独立パッケージが、HTTP サーバーの `profile.service.http`、停止管理の `profile.service.lifecycle`、子処理を管理する `profile.service.supervisor` を提供する。

## パッケージと導入条件

| namespace | artifact | version | ABI variant |
| --- | --- | --- | --- |
| `profile.service.http`、`profile.service.lifecycle`、`profile.service.supervisor` | `reml-profile-service` | `0.1.x` | `reml-profile-service-0.1-v1` |

frontend は、解決済み artifact の identity と checksum を検証した場合だけ、対応する型・関数を登録する。core への登録、provider の暗黙選択、別 profile への fallback によって、この条件を省略してはならない。

**実装との照合:** profile 固有の版・ABI 条件と登録入口の対応は、他 profile と共通の課題 F175へ引き継ぐ。登録条件の規範と、現実装で確認した検証範囲を区別する。

## HTTP サーバー

サーバーを開くときに接続数、入力サイズ、読取り時間の上限を指定する。処理件数や停止時の待機期限は `serve` に渡す。

### 公開API

次の宣言は `profile.service.http` の公開操作を示す。`require_one` は `profile.service.form` に属する。所有権の詳細は [資源の寿命](#resource-lifecycle) を参照する。

```reml
pub fn safe_options() -> ServerOptions
pub fn listen(address: SocketAddress, options: ServerOptions)
  -> Result<Server, ServiceError> !{net}
pub fn close(server: Server) -> Result<(), ServiceError> !{net}
pub fn router() -> Router
pub fn route(
  router: Router,
  method: HttpMethod,
  pattern: string,
  handler: (Request) -> Result<Response, ServiceError>,
) -> Result<Router, ServiceError>
pub fn get(path: string, handler: (Request) -> Result<Response, ServiceError>) -> Route
pub fn post(path: string, handler: (Request) -> Result<Response, ServiceError>) -> Route
pub fn routes(entries: List<Route>) -> Result<Router, ServiceError>
pub fn header(request: Request, name: string) -> Option<string>
pub fn query(request: Request) -> Result<Map<string, List<string>>, InputError>
pub fn form(request: Request) -> Result<Map<string, List<string>>, InputError>
pub fn require_one(fields: Map<string, List<string>>, name: string)
  -> Result<string, InputError>
pub fn json_body(request: Request) -> Result<Json, InputError>
pub fn read_body(request: &write Request, limit: int)
  -> Result<bytes, ServiceError> !{io.async}
pub fn serve(server: Server, router: Router, shutdown: Shutdown)
  -> Result<ServeReport, ServiceError> !{net, io.async}
pub fn serve_at(address: string, router: Router, max_requests: uint, drain_timeout_ms: uint)
  -> Result<ServeReport, ServiceError> !{net, io.async}
pub fn ResponseStatus.from_int(status: int) -> Result<ResponseStatus, ServiceError>
pub fn text(status: ResponseStatus, value: string) -> Response
pub fn html(status: ResponseStatus, value: string) -> Response
pub fn json(status: ResponseStatus, value: Json)
  -> Result<Response, ServiceError>
pub fn redirect(status: ResponseStatus, location: string) -> Result<Response, ServiceError>
pub fn input_error(error: InputError) -> Response
```

| 目的 | 操作 |
| --- | --- |
| 有限の設定値を取得 | `safe_options` |
| listener の作成と終了 | `listen`、`close` |
| ルーターの作成とルートの追加 | `router`、`route`、`get`、`post`、`routes` |
| 受信ヘッダー、クエリ、本文の読取り | `header`、`query`、`read_body` |
| JSON とフォームの復号 | `json_body`、`form`、`require_one` |
| HTTP要求の受付・処理・停止 | `serve`、`serve_at` |
| 実行時の整数から最終応答ステータスを取得 | `ResponseStatus.from_int` |
| レスポンスの作成 | `text`、`html`、`json`、`redirect`、`input_error` |

ステータスを指定して応答を作る操作には検証済みの `ResponseStatus` を渡す。共有する `Response.status` フィールドは `int` で読み取る。`route`、`get`、`post` のハンドラは純粋な `(Request) -> Result<Response, ServiceError>` 関数である。

**実装との照合（route の効果）:** 公開型検査は、直接の関数値、既知の関数間の引数転送、分岐やレコードから選んだ関数値、呼出しで使う関数引数を捕捉した返却ラムダに `io` がある場合に拒否する。登録関数を引数に渡す経路でも、特定できた登録先が要求するハンドラの純粋性を、呼出しごとの実引数に適用する。 型検査とLLVM AOTの対照

**既存型の再利用:** 宣言が参照する既存型の定義先は次のとおりである。

| 再利用する型 | 定義・用途 |
| --- | --- |
| `SocketAddress` | [`std.net.addr`](../../../libraries/std/net/reference.md#51-stdnetaddr-と-stdnetnaming)のaddressとport |
| `Request`、`Response`、`HttpMethod` | [`std.net.http`](../../../libraries/std/net/reference.md#6-stdnethttp)のrequest・response・method |
| `Json` | [`std.encode` の JSON 契約](../../../libraries/std/encode/reference.md#ポータブル-codec)の値 |
| `bytes`、`string` | [言語の基本型](../../../spec/values/values-and-types.md#a1-プリミティブ基本型) |

これらの型 identity を再利用し、profile 固有の同名型を複製してはならない。文字列の正準名は `string` とする。

**実装との照合（文字列型）:** 旧 `Text` を含む catalog・fixture との同期は課題 F180で追跡する。この同期課題は、上の公開署名で旧名を使う根拠にはしない。

**実装との照合（数値型）:** 上の公開署名は `limit: int` としている。カタログに残る旧 `USize` は、現行フロントエンドで `uint` として解決される。署名と数値型 identity の対応は課題 F181で照合する。暗黙の符号変換や旧型名の復活で、この差を隠してはならない。

### 型と上限

呼び出し側は `listen` に `ServerOptions` を必ず渡す。`safe_options()` は同時接続16件、ヘッダー16 KiB、本文1 MiB、要求読取り5,000 msの設定値を返す。個別の上限を選ぶ場合は `ServerOptions` を構築する。

現行 contract IR は既定引数を表現しない。[初期の採用決定](decisions/p50-service-lifecycle-runtime-profile-multi-layer-gap-001-architecture-decision.md)では、候補の `ServerOptions = ServerOptions.safe()` を必須の `ServerOptions` 引数へ補正した。これは、上の宣言が options を省略できる形になっていない理由である。

#### 接続と受信の上限

`ServerOptions` は、次の4 fieldを持つ readonly record である。初期 provider は、すべての field が表の範囲を満たす場合だけ受理する。範囲は下限・上限の両端を含み、0および上限を超える値を許さない。

| field | 許される範囲 | 単位 |
| --- | --- | --- |
| `max_connections` | 1以上、1,024以下 | connection数 |
| `max_header_bytes` | 1以上、65,536以下 | bytes |
| `max_body_bytes` | 1以上、16,777,216以下（16 MiB） | bytes |
| `read_timeout_ms` | 1以上、60,000以下 | ms |

`max_connections` は開いている接続数に適用する。上限に達した場合、接続が閉じて枠が空くまで次の受付を待つ。`max_header_bytes` と `max_body_bytes` は一件の要求に適用する。ネイティブ提供元は接続受付時点から一つの `read_timeout_ms` を計り、ヘッダーと本文の読取りに共通して適用する。期限切れは408、ヘッダー上限超過は431、本文上限超過は413を返せる場合に送出し、該当する接続を閉じる。待ち受けは継続する。

#### 処理件数と停止

`Shutdown` の各フィールドを明示して `serve` に渡す。

`serve_at` は文字列から数値ソケットアドレスを解析し、`safe_options()` の上限で待ち受けて、指定件数で終了する。`max_requests` と `drain_timeout_ms` は下表と同じ範囲で、名前付き引数でも指定できる。アドレスと上限を検査してから待ち受けを始める。アドレスの解析に失敗した場合は `InvalidAddress` を返し、起動に失敗した場合は待受け先と原因を `ServiceError.message` に含める。`serve_at` が `Router` の所有権と後始末を引き受ける。外部からの取消しを指定する場合は `listen` と `serve` を使う。

| フィールド | 型 | 意味 |
| --- | --- | --- |
| `max_requests` | `Option<uint>` | `Some(n)` は1以上100,000以下。 `None` は明示的な停止まで待ち受ける。 |
| `cancellation` | `Cancellation` | 取消しを通知すると、停止を要求する。 |
| `drain_timeout_ms` | `uint` | 停止を始めてから処理中の接続を待つ最大時間。1以上60,000以下。 |

要求上限に達するか停止を要求されるとリスナーを閉じる。上限到達時はすでに受理した要求を待ち、以降の要求は受理しない。明示的な停止時はすでに開いている接続の処理を期限まで待つ。期限に達した場合、残っている接続を閉じて戻る。

`ServeReport.accepted` は完全に読み取って受理したHTTP要求の件数、`served` は処理を完了した件数、`rejected` は受付後に処理を完了できなかった接続・要求の件数とする。読み取る前の切断や上限超過を `rejected` に含める場合も `accepted` は増えない。`reason` は最初に確定した停止条件を `ServeReason.RequestLimitReached` または `ServeReason.ShutdownRequested` で返す。`forced` は期限に達して残っている接続を閉じたときに `true` となる。接続を閉じる処理は、すでに実行中の純粋なハンドラを中断する機構を伴わない。 [N23の採用仕様](decisions/rationale.md#n23-httpサービスの接続読取り上限と停止)

**実装との照合（数値型）:** 上の表は、値の許される範囲を示す。catalog に残る `USize` と数値型 identity の対応は、[公開APIの数値型注記](#公開api)と課題 F181で照合する。値が範囲を満たすことと、公開署名・record field の型が一致することは分けて確認する。

#### 最終応答ステータス

`ResponseStatus` は200以上599以下を表す。1xx は HTTP の中間応答用であり、最終応答のステータスには使えない。`ResponseStatus.from_int` は、範囲内の整数を検証済みの値として返し、範囲外では `ServiceErrorKind.InvalidStatus` とコード `profile.service.invalid_status` を返す。設定などから読み取った整数は、`text` や `json` を呼ぶ前に変換する。 [N24の採用仕様](decisions/rationale.md#n24-http応答のステータス検証) [RFC 9110の中間応答](https://www.rfc-editor.org/rfc/rfc9110.html#section-15.2)

| 名前付き定数 | ステータス |
| --- | --- |
| `ResponseStatus.Ok` | 200 |
| `ResponseStatus.Created` | 201 |
| `ResponseStatus.NoContent` | 204 |
| `ResponseStatus.SeeOther` | 303 |
| `ResponseStatus.BadRequest` | 400 |
| `ResponseStatus.NotFound` | 404 |
| `ResponseStatus.InternalServerError` | 500 |

ほかの値は `ResponseStatus.Other(ResponseStatusCode)` で保持する。`ResponseStatusCode` は検証済みの整数を保持する不透明型とする。

#### エラーの型とタグ

`ServiceError` は、操作が生成する readonly record であり、`kind`、`code`、`message` を持つ。

`ServiceErrorKind` の tag は、次の宣言順で0..10に固定する。

```reml
pub type ServiceErrorKind =
  | ProviderMissing | Unsupported | InvalidAddress | InvalidOptions
  | InvalidRoute | BodyTooLarge | Closed | LimitExceeded
  | ProviderFailure | InvalidStatus | JsonEncodeFailed
```

宣言順と tag の対応は次のとおりである。

| tag | `ServiceErrorKind` |
| --- | --- |
| 0 | `ProviderMissing` |
| 1 | `Unsupported` |
| 2 | `InvalidAddress` |
| 3 | `InvalidOptions` |
| 4 | `InvalidRoute` |
| 5 | `BodyTooLarge` |
| 6 | `Closed` |
| 7 | `LimitExceeded` |
| 8 | `ProviderFailure` |
| 9 | `InvalidStatus` |
| 10 | `JsonEncodeFailed` |

<a name="resource-lifecycle"></a>

### ルーティングと資源の寿命

本節では、所有権の移動、route の登録条件、body の読取り、response の生成を順に確認する。各操作の引数・返値・効果は[公開API](#公開api)を参照する。

#### 所有権の移動

`Server` は `listen` が発行する copy 不能な unique resource である。`Router` も copy 不能な unique value であり、各操作へ渡す所有権と後始末の責務は次のとおりである。

| 操作 | 受け渡す値 | 結果と後始末 |
| --- | --- | --- |
| `close` | `Server` | 成功・失敗のどちらでもproviderがcleanup責任を引き取る |
| `route` | 旧`Router`とhandler owner | 成功時だけ次の`Router`を返し、handler ownerをroute tableへ移す。失敗時は境界内でhandler ownerを解放する |
| `get`、`post` | handler owner | 読み取り専用の `Route` がハンドラを保持する |
| `routes` | 一覧を呼び出し中に借用する | 成功すると独立した `Router` が各ハンドラを保持する。失敗時に途中のルーターを返さない |
| `serve` | `Server`と`Router` | Serverは成功・失敗のどちらでも終端になり、providerがcleanup責任を引き取る |
| `serve_at` | `Router` | 成功・失敗のどちらでもルーターを解放する。待ち受けを始めた場合は同じ呼び出し内で停止する |

closed または foreign handle を再利用してはならない。

**実装との照合（無効handleと後始末）:** 無効な先行 handle を検出した場合に、他の owned 引数をどう後始末するかは課題 F182で照合を続ける。表が定める所有権の規範と、実装の早期失敗経路で確認した範囲を分ける。

#### ルートの登録と比較

初期 provider の規則は次のとおりである。

| 対象 | 規則 |
| --- | --- |
| 比較 | 要求先を最初の `?` でパスとクエリに分け、メソッドとパスを完全一致で比較する。クエリは `Request.url.query` へ保持する |
| 重複した組 | メソッドとパスの組が重複した場合は `InvalidRoute` を返す。`routes` のエラーは一覧内の0始まりの位置を含む |
| pattern | 先頭は `/` とし、NUL、`?`、`#` を含まない UTF-8 の最大2,048バイトとする |

`get` と `post` は、それぞれ GET と POST のパス・ハンドラを `Route` にまとめる。`routes` は一覧順に検査し、`route` と同じ規則で登録する。同じパスに異なるメソッドのハンドラを登録できる。パスとクエリの綴りは受信した文字列から保持する。たとえば `/health?probe=1` は `/health` に登録したハンドラを呼び、クエリを `Some("probe=1")` として渡す。区切りの `?` だけがあれば `Some("")`、区切りがなければ `None` となる。 [Web サーバーの例](../../../docs/examples/networking/web_server/main.reml)

**実装との照合（正規化）:** 正規化の適用先と比較規則の対応は課題 F184で照合する。ここで新しい正規化手順を補わない。

#### 受信ヘッダーと URL

`Request.headers` はヘッダー名を ASCII 小文字で保持し、値の前後の空白とタブを取り除く。`header(request, name)` は名前の大文字小文字を区別せず、見つからなければ `None` を返す。`Host`、`Content-Type`、`Content-Length` の重複は要求を `400` で拒否する。ほかの同名ヘッダーは受信順に `, ` で結合し、`Cookie` には `; ` を使う。

`Request.url` は標準の `Url` である。スキームは `http` で、authority は受信した `Host` から構成する。`Host` が省略された要求には `localhost` を使う。パスと復号前のクエリを `Request.url.path` と `Request.url.query` に保持する。 [標準 URL の型と所有権](../../../libraries/std/net/reference.md#url-の解析と構築)

#### JSON・フォーム・クエリの復号

`json_body` は `application/json` の本文を UTF-8 として厳密に復号し、標準の `Json` を返す。重複する JSON キーや上限を超えた入力は拒否する。`form` は `application/x-www-form-urlencoded` の本文を受け取る。どちらもメディア型本体を大文字小文字を区別せず照合し、復号時は UTF-8 を使う。本文を借りて復号するので、呼出し後も同じ `Request` を使える。

`query` と `form` は `+` を空白、`%HH` を1バイトに復号し、結果を UTF-8 として検査する。同じ名前の値は受信順の `List<string>` に格納する。空の値もリストに残り、クエリがなければ空のマップを返す。最大1,024組まで受け付ける。`require_one` は指定した名前に値が一つだけある場合に、その値を返す。 [フォームの符号化](https://url.spec.whatwg.org/#application/x-www-form-urlencoded)

`InputError` は応答に使う `status: int`、診断用の `code: string`、説明の `message: string` を持つ。`input_error(error)` はそのステータスと説明から UTF-8 のテキスト応答を作る。ハンドラは `Ok(Http.input_error(error))` を返して入力の失敗をクライアントへ伝える。

| 条件 | ステータス |
| --- | --- |
| 不正な UTF-8、JSON、フォーム、クエリ | 400 |
| 本文バイト数またはフォーム・クエリの項目数の上限超過 | 413 |
| `Content-Type` の欠落、または読み取り操作と異なるメディア型 | 415 |
| `require_one` が指定した項目の欠落または重複 | 422 |

#### リクエスト本文の読取り

`read_body` は `Request` を mutable borrow し、body を一度だけ読む。借用する対象と、返却する owned `bytes` を区別して、結果を次のように読む。

純粋な handler は、受け取った `Request.body` の `bytes` を直接参照できる。戻り値型を推論したラムダからこのフィールドを読み、渡された本文をそのままHTTP応答に返す例を、Darwin arm64のLLVM AOTで確認した。 公開実行の検証

| 条件 | 結果 |
| --- | --- |
| bodyが`limit`とServerOptionsの上限をともに超えない | body全体をowned `bytes`として返す |
| bodyが上限を超える | `BodyTooLarge`でfail-closeする。truncateした値や部分bytesを公開しない |
| 同じRequest bodyの二重読取り | 成功した空bodyとして扱わず、`Closed`とする |

**実装との照合（読取り後の状態）:** 成功した読取り後の body 消費と、失敗した読取り後の body 状態は分けて確認する。現 runtime での失敗後の再試行、空 body の Bytes carrier 差、invalid limit の扱いを課題 F183・数値型の課題 F181へ接続する。

失敗した試行まで必ず body を consume する、という新しい規則はここで採用しない。

#### レスポンスの生成

`text`、`html`、`json`、`redirect` は検証済みステータスを `Response.status` に設定する。サーバーはハンドラが返した `Response` のステータスを送信前に検査する。最終応答の範囲外なら空の500応答を返し、その要求を拒否件数に数える。

| 操作 | body の生成 | status と失敗の扱い |
| --- | --- | --- |
| `text` | UTF-8 bytesと `text/plain; charset=utf-8` を持つ `Response` を生成する | `Response` を直接返す |
| `html` | 渡した HTML を UTF-8 で送り、`text/html; charset=utf-8` を設定する | `Response` を直接返す |
| `json` | `Json` を決定的な UTF-8 JSON へ符号化する | 符号化失敗は `JsonEncodeFailed`、16 MiB超過は `BodyTooLarge` を返す |
| `redirect` | `Location` と空の本文を持つ応答を生成する | 301・302・303・307・308を受け付ける。位置には1文字以上の ASCII 可視文字を渡す |

`json` が受け取る値は `Json` だけである。`Http.json(.Ok, { status: "ok" })` のように、本文を [`Json` のリテラル](../../../spec/values/values-and-types.md#json-と-map-のリテラル)で書ける。型を決めたレコードや列挙型は、[`std.encode.data`](../../../libraries/std/encode/reference.md) の `to_json` で `Json` にしてから渡す。変換できない値は、応答を作る前に型検査か `to_json` の `Err` で分かる。

`html` は呼び出し側が組み立てた HTML をそのまま本文にする。外部入力を埋め込むときは、HTML 用のエスケープを行うテンプレートを使える。 [テンプレートの HTML モード](../../../libraries/std/text/reference.md#119-reml-official-text-v01-contract)

提供元は `Response.headers` の `Content-Type` などを送信する。`Content-Length` は符号化済み本文のバイト数から計算し、`Connection` と `Transfer-Encoding` は提供元が管理する。送信前にヘッダー名と値、大文字小文字を区別しない名前の重複、応答行を含めたヘッダー部の上限64 KiBを検査する。 [Web サーバーの通信確認](../../../docs/examples/networking/web_server/README.md)

<a name="lifecycleとsupervisor"></a>

## 停止管理と子処理の監督

同じ解決済みartifactは、停止の進行を管理する`profile.service.lifecycle`と、childの起動・停止を管理する`profile.service.supervisor`も提供する。次の14宣言を公開し、HTTPと同じartifact・version・ABIの条件に従う。

```reml
pub fn controller(options: ShutdownOptions)
  -> Result<ShutdownController, LifecycleError>
pub fn mark_ready(controller: &write ShutdownController)
  -> Result<(), LifecycleError> !{write}
pub fn readiness(controller: &ShutdownController) -> Readiness
pub fn request_shutdown(
  controller: &write ShutdownController,
  reason: ShutdownReason,
) -> Result<(), LifecycleError> !{io.async}
pub fn begin_drain(
  controller: &write ShutdownController,
  deadline: Deadline,
) -> Result<(), LifecycleError> !{io.async}
pub fn await_stopped(controller: &ShutdownController)
  -> Result<ShutdownReport, LifecycleError> !{io.async}
pub fn child(
  name: string,
  start: () -> Result<Worker, WorkerError>,
) -> Result<ChildSpec, LifecycleError>
pub fn events(supervisor: &Supervisor) -> AsyncStream<SupervisorEvent>
pub fn restart(child: ChildSpec, strategy: RestartStrategy) -> ChildSpec
pub fn supervisor(options: SupervisorOptions)
  -> Result<Supervisor, SupervisorError>
pub fn start_child(supervisor: &write Supervisor, child: ChildSpec)
  -> Result<ChildId, SupervisorError> !{io.async}
pub fn status(supervisor: &Supervisor, child: ChildId)
  -> Result<ChildStatus, SupervisorError>
pub fn stop_child(
  supervisor: &write Supervisor,
  child: ChildId,
  deadline: Deadline,
) -> Result<(), SupervisorError> !{io.async}
pub fn shutdown(supervisor: Supervisor, deadline: Deadline)
  -> Result<SupervisorReport, SupervisorError> !{io.async}
```

### 再利用する型と明示引数

`Deadline`、`AsyncStream`、`RestartStrategy`は[`std.concurrency`](../../../libraries/std/concurrency/reference.md)の正準型を再利用し、profile固有の同名型を作らない。strategyは検証済みの値を渡す。文字列は本章の他のAPIと同じ`string`を用いる。

[初期のlifecycle採用決定](decisions/p50-service-lifecycle-runtime-profile-multi-layer-gap-002-architecture-decision.md)では、候補manifestの`ShutdownOptions.default()`を暗黙に補わず、明示options引数へ補正した。抽象`async` effectも`io.async`へ収束した。[supervisorの採用決定](decisions/p50-service-lifecycle-runtime-profile-multi-layer-gap-003-architecture-decision.md)も明示optionsを要求する。以下の上限と、catalogに残る文字列・数値型identityの照合は、F180・F181を合わせて参照する。

### 停止コントローラーの状態と操作

`ShutdownOptions`は次の2 fieldを持つ。

| field | 型 | 許される範囲 |
| --- | --- | --- |
| `drain_timeout_ms` | `int` | 1以上、60,000以下（ms） |
| `event_capacity` | `int` | 1以上、4,096以下（event数） |

`ShutdownController`はcopy不能なopaque unique resourceである。状態は`Starting`、`Ready`、`Draining`、`Stopped`の順にのみ進む。重複ready、draining後のready、停止後の変更は`LifecycleErrorKind::InvalidTransition`とする。最初の`ShutdownReason`を保持し、後続の停止要求で上書きしてはならない。

| 操作 | 停止に関する契約 |
| --- | --- |
| `mark_ready` | controllerをmutableに借用してreadyを通知する。重複や停止開始後のreadyは拒否する |
| `readiness` | controllerを借用し、現在の`Readiness`を返す |
| `request_shutdown` | controllerをmutableに借用して停止を要求する。最初の理由を保持する |
| `begin_drain` | controllerをmutableに借用する。渡された`Deadline`を越えて待たず、期限超過を`DeadlineExceeded`とする |
| `await_stopped` | controllerを借用する。optionsの有限timeout内にterminal stateへ到達した場合だけ、保持したreasonとforced flagを持つ`ShutdownReport`を返す |

controllerのforeign handleまたはrelease後利用は`Closed`でfail-closeする。ただし、状態の順序が隣接遷移だけを許すか、各停止操作がいつ状態を進めるか、Resultを返さない`readiness`で失敗をどう表すかは、現実装との照合が必要である。F189で追跡し、即時停止する実装を待機契約の代わりにはしない。

### 子処理とイベント

`ChildSpec`は、1以上256以下のUTF-8 bytesの名前とstart closureを一度だけ所有する。`Worker`と`Supervisor`もcopy不能なopaque resourceである。`SupervisorEvent`は`kind`、`child`、`message`を持ち、messageは4,096 UTF-8 bytes以下とする。

event queueはoptionsのcapacityで有限にする。overflowを黙って捨てず、`QueueOverflow`として観測可能にする。Darwin providerの`events`は呼出し時の有限snapshotを正準`AsyncStream`で返す。snapshotが取り込んだイベントはSupervisorの終了後も読め、読み切ると正常終端を返す。公開LLVM AOTの`stream.request`は空snapshotで`completed`を返し、runtimeの`stream.next`はSupervisorの解放後に所有eventと正常終端を順に返した。将来のeventを購読する方式はF188で扱う。

### 監督する子処理の上限と識別子

`SupervisorOptions`は次の4 fieldを持つreadonly recordである。

| field | 許される範囲 | 上限の対象 |
| --- | --- | --- |
| `max_children` | 1以上、1,024以下 | 登録するchild数 |
| `event_capacity` | 1以上、4,096以下 | event queueの容量 |
| `restart_limit` | 0以上、1,024以下 | restart attempt数 |
| `max_backoff_ms` | 1以上、60,000以下 | backoff時間（ms） |

暗黙の`SupervisorOptions.default()`は導入しない。`supervisor`は渡されたoptionsを検証し、不正値を`SupervisorErrorKind::InvalidOptions`で返す。

`ChildId`は、supervisor identity、slot、generationからなるcopy可能なnominal値であり、providerだけが構築する。裸整数からの構築を許可しない。別supervisorのID、未登録slot、停止後に再利用されたslotの旧generationは、`InvalidChild`でfail-closeする。slotを再利用するときはgenerationを進める。

`ChildStatus`のtagは、`Starting`、`Running`、`Stopping`、`Stopped`、`Failed`の宣言順0..4である。`status`が`Option`ではなく`Result`を返すのは、stale IDと正常な不在を混同しないためである。

### 起動・再起動・終了

次の操作は、移動するownerと、借用するsupervisorを区別する。

| 操作 | 所有権と結果 |
| --- | --- |
| `restart` | 旧`ChildSpec`と検証済みstrategyをconsumeし、start closureのownerをちょうど一度だけ新しいspecへ移す |
| `start_child` | supervisorをmutableに借用し、specをregistryへ移した後にstart closureを高々一度呼ぶ。容量超過は`CapacityExceeded`、起動失敗は`ProviderFailure`とする |
| `status` | supervisorを借用し、generationを検証したchildの状態を返す |
| `stop_child` | supervisorをmutableに借用する。期限が開いている場合だけ`Stopping`から`Stopped`へ進め、期限超過時は既存状態を変更せず`DeadlineExceeded`を返す |
| `shutdown` | Supervisorをconsumeする。Running→Draining→Stoppedを一方向に進め、新規startを拒否し、全child ownerとevent stream終端を一度だけ処理する |

restart attemptはoptionsの`restart_limit`、backoffは`max_backoff_ms`を越えてはならない。通常の公開APIからのWorker生成・受渡しはF190、正準strategyの検証・保持からrestart処理へ至る経路はF191へ引き継ぐ。内部テスト専用Workerの生成やstrategyの保持だけを、公開経路の実行証拠として数えない。

`SupervisorReport`は、`started`、`stopped`、`failed`、`forced`の有限件数を持つ。`SupervisorError`は`kind`、`code`、`message`を持ち、kindのtagは次の宣言順に固定する。

| tag | `SupervisorErrorKind` |
| --- | --- |
| 0 | `InvalidOptions` |
| 1 | `InvalidChild` |
| 2 | `CapacityExceeded` |
| 3 | `DeadlineExceeded` |
| 4 | `Closed` |
| 5 | `ProviderFailure` |

<a name="providerとtarget"></a>

## 提供元と対応する実行先

**初期providerとbind先:** 初期 provider は Darwin arm64 の native socket artifact である。loopback を含む明示 `SocketAddress` だけへ bind し、ambient address を選択してはならない。

**HTTP 提供元の範囲。** TLS、HTTP/2、WebSocket、chunked request、unbounded keep-alive は、このABIに含まない。

### HTTP の ABI

新しくコンパイルする `serve` は `reml_profile_service_http_serve_v2` を使う。旧成果物の `reml_profile_service_http_serve_v1` は従来の有限上限型の引数と3フィールドの報告を受け持つ。 [型と上限](#型と上限)

検証済みステータスを受け取る `text` と `json` はそれぞれ `reml_profile_service_http_text_v2` と `reml_profile_service_http_json_v2` を使う。旧成果物には整数を受け取る従来の `_v1` シンボルを提供する。

### 対応する実行先と検証範囲

初期の採用・検証記録に基づき、対象ごとの対応範囲を示す。 検証記録

| 対象 | 扱いと必要な証拠 |
| --- | --- |
| Darwin arm64 native artifact | 初期の実行対象。解決済みartifactのLLVM AOT wrapper、独立C consumer、native loopbackの証拠を、それぞれ実行した範囲で確認する |
| その他のnative target、JIT、interpreter | 個別fixtureが揃うまでnot-audited |
| Wasm/WASI | socket host contractを持たないため、unsupportedとしてfail-closeする |

独立C consumerによるsymbolの発見・link・呼出しと、HTTP入力の境界・所有権・wireの意味の検証は区別する。in-process mockを、本番providerの証拠へ数えてはならない。

初期記録の PASS が示す実行範囲と、現在の未解決事項は分けて読む。実装との未照合事項は、各節に示す課題で追跡する。

### 停止管理と子処理の対応範囲

追加surfaceもDarwin arm64 native providerだけを初期supported targetとする。Linux/Windows/JIT/interpreterはnot-audited、Wasm/WASIは`profile.service.unsupported_target`でfail-closeする。初期採用時のclosure記録と、現在の個別検証の範囲は[providerとtarget](#providerとtarget)と同様に区別する。
