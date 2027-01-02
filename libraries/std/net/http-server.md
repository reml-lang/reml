# `std.net.http.server`

<a name="http-service-runtime-profile"></a>

HTTP/1.1 の要求を待ち受けて、パスごとの関数で応答する。要求と応答の型は、送信側の [`std.net.http`](reference.md#6-stdnethttp) と同じものを使う。

```reml
use std.net.http.server as Http

fn run() -> Result<ServeReport, ServiceError> {
  let router = try Http.routes([
    Http.get("/health", _ => Http.json(.Ok, { status: "ok" })),
  ])
  Http.serve_at("127.0.0.1:8080", router, max_requests: 10, drain_timeout_ms: 500)
}
```

`listen` と `serve_at` は、起動時の権限 `net.tcp.listen` を確かめる。`--capability net.tcp.listen` を渡す。`--capability net` だけでは足りない。許可がないと、待ち受けを始めずに `ServiceErrorKind.PermissionDenied` を返す。 [効果と capability](reference.md#4-効果タグと-capability)

## 公開API

次の宣言は `std.net.http.server` の公開操作を示す。所有権の詳細は [資源の寿命](#resource-lifecycle) を参照する。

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
pub fn read_body(request: &write Request, limit: uint)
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
| `SocketAddress` | [`std.net.addr`](reference.md#アドレスと名前解決)のaddressとport |
| `Request`、`Response`、`HttpMethod` | [`std.net.http`](reference.md#6-stdnethttp)のrequest・response・method |
| `Json` | [`std.encode` の JSON 契約](../encode/reference.md#ポータブル-codec)の値 |
| `bytes`、`string` | [言語の基本型](../../../spec/values/values-and-types.md#a1-プリミティブ基本型) |

## 型と上限

呼び出し側は `listen` に `ServerOptions` を必ず渡す。`safe_options()` は同時接続16件、ヘッダー16 KiB、本文1 MiB、要求読取り5,000 msの設定値を返す。個別の上限を選ぶ場合は `ServerOptions` を構築する。

上限を省略して `listen` を呼ぶことはできない。 [最初の採用決定](decisions/http-server-initial-decision.md)

### 接続と受信の上限

`ServerOptions` は、次の4 fieldを持つ readonly record である。サーバーは、すべての field が表の範囲を満たす場合だけ受理する。範囲は下限・上限の両端を含み、0および上限を超える値を許さない。

| field | 許される範囲 | 単位 |
| --- | --- | --- |
| `max_connections` | 1以上、1,024以下 | connection数 |
| `max_header_bytes` | 1以上、65,536以下 | bytes |
| `max_body_bytes` | 1以上、16,777,216以下（16 MiB） | bytes |
| `read_timeout_ms` | 1以上、60,000以下 | ms |

`max_connections` は開いている接続数に適用する。上限に達した場合、接続が閉じて枠が空くまで次の受付を待つ。`max_header_bytes` と `max_body_bytes` は一件の要求に適用する。サーバーは接続受付時点から一つの `read_timeout_ms` を計り、ヘッダーと本文の読取りに共通して適用する。期限切れは408、ヘッダー上限超過は431、本文上限超過は413を返せる場合に送出し、該当する接続を閉じる。待ち受けは継続する。

### 処理件数と停止

`Shutdown` の各フィールドを明示して `serve` に渡す。

`serve_at` は文字列から数値ソケットアドレスを解析し、`safe_options()` の上限で待ち受けて、指定件数で終了する。`max_requests` と `drain_timeout_ms` は下表と同じ範囲で、名前付き引数でも指定できる。アドレスと上限を検査してから待ち受けを始める。アドレスの解析に失敗した場合は `InvalidAddress` を返し、起動に失敗した場合は待受け先と原因を `ServiceError.message` に含める。`serve_at` が `Router` の所有権と後始末を引き受ける。外部からの取消しを指定する場合は `listen` と `serve` を使う。

| フィールド | 型 | 意味 |
| --- | --- | --- |
| `max_requests` | `Option<uint>` | `Some(n)` は1以上100,000以下。 `None` は明示的な停止まで待ち受ける。 |
| `cancellation` | `Cancellation` | 取消しを通知すると、停止を要求する。 |
| `drain_timeout_ms` | `uint` | 停止を始めてから処理中の接続を待つ最大時間。1以上60,000以下。 |

要求上限に達するか停止を要求されるとリスナーを閉じる。上限到達時はすでに受理した要求を待ち、以降の要求は受理しない。明示的な停止時はすでに開いている接続の処理を期限まで待つ。期限に達した場合、残っている接続を閉じて戻る。

`ServeReport.accepted` は完全に読み取って受理したHTTP要求の件数、`served` は処理を完了した件数、`rejected` は受付後に処理を完了できなかった接続・要求の件数とする。読み取る前の切断や上限超過を `rejected` に含める場合も `accepted` は増えない。`reason` は最初に確定した停止条件を `ServeReason.RequestLimitReached` または `ServeReason.ShutdownRequested` で返す。`forced` は期限に達して残っている接続を閉じたときに `true` となる。接続を閉じる処理は、すでに実行中の純粋なハンドラを中断する機構を伴わない。 [N23の採用仕様](decisions/rationale.md#n23-httpサービスの接続読取り上限と停止)

### 最終応答ステータス

`ResponseStatus` は200以上599以下を表す。1xx は HTTP の中間応答用であり、最終応答のステータスには使えない。`ResponseStatus.from_int` は、範囲内の整数を検証済みの値として返し、範囲外では `ServiceErrorKind.InvalidStatus` とコード `net.http.server.invalid_status` を返す。設定などから読み取った整数は、`text` や `json` を呼ぶ前に変換する。 [N24の採用仕様](decisions/rationale.md#n24-http応答のステータス検証) [RFC 9110の中間応答](https://www.rfc-editor.org/rfc/rfc9110.html#section-15.2)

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

### エラーの型とタグ

`ServiceError` は、操作が返す読み取り専用のレコードで、`kind`、`code`、`message` を持つ。`code` は `net.http.server.` で始まる。権限がないときは、ほかの操作と同じ `execution.capability.denied` などを返す。

| `ServiceErrorKind` | 返る条件 |
| --- | --- |
| `InvalidAddress` | アドレスや転送先の形が誤っている |
| `InvalidOptions` | 上限や停止条件が許される範囲にない |
| `InvalidRoute` | パスの形が誤っているか、同じメソッドとパスを登録済み |
| `BodyTooLarge` | 本文が上限を超える |
| `Closed` | 閉じたサーバーか、読み取り済みの本文を使った |
| `LimitExceeded` | 要求の読み取りが上限を超えたか、`read_body` の上限が大きすぎる |
| `ProviderFailure` | OS の待ち受けや通信が失敗した |
| `InvalidStatus` | 最終応答に使えないステータス |
| `JsonEncodeFailed` | `Json` を符号化できない |
| `PermissionDenied` | 起動時に `net.tcp.listen` が許可されていない |

<a name="resource-lifecycle"></a>

## ルーティングと資源の寿命

本節では、所有権の移動、route の登録条件、body の読取り、response の生成を順に確認する。各操作の引数・返値・効果は[公開API](#公開api)を参照する。

### 所有権の移動

`Server` は `listen` が発行する copy 不能な unique resource である。`Router` も copy 不能な unique value であり、各操作へ渡す所有権と後始末の責務は次のとおりである。

| 操作 | 受け渡す値 | 結果と後始末 |
| --- | --- | --- |
| `close` | `Server` | 成功・失敗のどちらでもサーバーの後始末を引き受ける |
| `route` | 旧`Router`とhandler owner | 成功時だけ次の`Router`を返し、handler ownerをroute tableへ移す。失敗時は境界内でhandler ownerを解放する |
| `get`、`post` | handler owner | 読み取り専用の `Route` がハンドラを保持する |
| `routes` | 一覧を呼び出し中に借用する | 成功すると独立した `Router` が各ハンドラを保持する。失敗時に途中のルーターを返さない |
| `serve` | `Server`と`Router` | Serverは成功・失敗のどちらでも終端になり、サーバーの後始末を引き受ける |
| `serve_at` | `Router` | 成功・失敗のどちらでもルーターを解放する。待ち受けを始めた場合は同じ呼び出し内で停止する |

closed または foreign handle を再利用してはならない。

### ルートの登録と比較

規則は次のとおりである。

| 対象 | 規則 |
| --- | --- |
| 比較 | 要求先を最初の `?` でパスとクエリに分け、メソッドとパスを完全一致で比較する。クエリは `Request.url.query` へ保持する |
| 重複した組 | メソッドとパスの組が重複した場合は `InvalidRoute` を返す。`routes` のエラーは一覧内の0始まりの位置を含む |
| pattern | 先頭は `/` とし、NUL、`?`、`#` を含まない UTF-8 の最大2,048バイトとする |

`get` と `post` は、それぞれ GET と POST のパス・ハンドラを `Route` にまとめる。`routes` は一覧順に検査し、`route` と同じ規則で登録する。同じパスに異なるメソッドのハンドラを登録できる。パスとクエリの綴りは受信した文字列から保持する。たとえば `/health?probe=1` は `/health` に登録したハンドラを呼び、クエリを `Some("probe=1")` として渡す。区切りの `?` だけがあれば `Some("")`、区切りがなければ `None` となる。 [Web サーバーの例](../../../docs/examples/networking/web_server/main.reml)

### 受信ヘッダーと URL

`Request.headers` はヘッダー名を ASCII 小文字で保持し、値の前後の空白とタブを取り除く。`header(request, name)` は名前の大文字小文字を区別せず、見つからなければ `None` を返す。`Host`、`Content-Type`、`Content-Length` の重複は要求を `400` で拒否する。ほかの同名ヘッダーは受信順に `, ` で結合し、`Cookie` には `; ` を使う。

`Request.url` は標準の `Url` である。スキームは `http` で、authority は受信した `Host` から構成する。`Host` が省略された要求には `localhost` を使う。パスと復号前のクエリを `Request.url.path` と `Request.url.query` に保持する。 [標準 URL の型と所有権](reference.md#url-の解析と構築)

### JSON・フォーム・クエリの復号

`json_body` は `application/json` の本文を UTF-8 として厳密に復号し、標準の `Json` を返す。重複する JSON キーや上限を超えた入力は拒否する。`form` は `application/x-www-form-urlencoded` の本文を受け取る。どちらもメディア型本体を大文字小文字を区別せず照合し、復号時は UTF-8 を使う。本文を借りて復号するので、呼出し後も同じ `Request` を使える。

`query` と `form` は `+` を空白、`%HH` を1バイトに復号し、結果を UTF-8 として検査する。同じ名前の値は受信順の `List<string>` に格納する。空の値もリストに残り、クエリがなければ空のマップを返す。最大1,024組まで受け付ける。`require_one` は指定した名前に値が一つだけある場合に、その値を返す。 [フォームの符号化](https://url.spec.whatwg.org/#application/x-www-form-urlencoded)

`InputError` は応答に使う `status: int`、診断用の `code: string`、説明の `message: string` を持つ。`input_error(error)` はそのステータスと説明から UTF-8 のテキスト応答を作る。ハンドラは `Ok(Http.input_error(error))` を返して入力の失敗をクライアントへ伝える。

| 条件 | ステータス |
| --- | --- |
| 不正な UTF-8、JSON、フォーム、クエリ | 400 |
| 本文バイト数またはフォーム・クエリの項目数の上限超過 | 413 |
| `Content-Type` の欠落、または読み取り操作と異なるメディア型 | 415 |
| `require_one` が指定した項目の欠落または重複 | 422 |

### リクエスト本文の読取り

`read_body` は `Request` を mutable borrow し、body を一度だけ読む。借用する対象と、返却する owned `bytes` を区別して、結果を次のように読む。

純粋な handler は、受け取った `Request.body` の `bytes` を直接参照できる。戻り値型を推論したラムダからこのフィールドを読み、渡された本文をそのままHTTP応答に返す例を、Darwin arm64のLLVM AOTで確認した。 公開実行の検証

| 条件 | 結果 |
| --- | --- |
| bodyが`limit`とServerOptionsの上限をともに超えない | body全体をowned `bytes`として返す |
| bodyが上限を超える | `BodyTooLarge` を返す。途中まで読んだ値は返さない。本文は残る |
| 同じRequest bodyの二重読取り | 成功した空bodyとして扱わず、`Closed`とする |

### レスポンスの生成

`text`、`html`、`json`、`redirect` は検証済みステータスを `Response.status` に設定する。サーバーはハンドラが返した `Response` のステータスを送信前に検査する。最終応答の範囲外なら空の500応答を返し、その要求を拒否件数に数える。

| 操作 | body の生成 | status と失敗の扱い |
| --- | --- | --- |
| `text` | UTF-8 bytesと `text/plain; charset=utf-8` を持つ `Response` を生成する | `Response` を直接返す |
| `html` | 渡した HTML を UTF-8 で送り、`text/html; charset=utf-8` を設定する | `Response` を直接返す |
| `json` | `Json` を決定的な UTF-8 JSON へ符号化する | 符号化失敗は `JsonEncodeFailed`、16 MiB超過は `BodyTooLarge` を返す |
| `redirect` | `Location` と空の本文を持つ応答を生成する | 301・302・303・307・308を受け付ける。位置には1文字以上の ASCII 可視文字を渡す |

`json` が受け取る値は `Json` だけである。`Http.json(.Ok, { status: "ok" })` のように、本文を [`Json` のリテラル](../../../spec/values/values-and-types.md#json-と-map-のリテラル)で書ける。型を決めたレコードや列挙型は、[`std.encode.data`](../encode/reference.md) の `to_json` で `Json` にしてから渡す。変換できない値は、応答を作る前に型検査か `to_json` の `Err` で分かる。

`html` は呼び出し側が組み立てた HTML をそのまま本文にする。外部入力を埋め込むときは、HTML 用のエスケープを行うテンプレートを使える。 [テンプレートの HTML モード](../text/reference.md#114-html-のエスケープ)

サーバーは `Response.headers` の `Content-Type` などを送信する。`Content-Length` は符号化済み本文のバイト数から計算し、`Connection` と `Transfer-Encoding` はサーバーが管理する。送信前にヘッダー名と値、大文字小文字を区別しない名前の重複、応答行を含めたヘッダー部の上限64 KiBを検査する。 [Web サーバーの通信確認](../../../docs/examples/networking/web_server/README.md)

<a name="providerとtarget"></a>

## 対応する環境

| 対象 | 扱い |
| --- | --- |
| macOS arm64 の LLVM AOT | 実際に通信して確かめている |
| ほかのネイティブの対象 | 確かめていない |
| MIR | 実行できない。`reml run --engine aot` を使う |
| Wasm と WASI | 待ち受けるソケットがないので、ビルドを拒否する |

待ち受けるアドレスは、呼び出し側が必ず指定する。TLS、HTTP/2、WebSocket、分割転送（chunked）の要求、接続の使い回しには対応しない。

<a name="std-net-http-server-migration"></a>

## 以前の名前からの書き換え

実行プロファイル `profile.service` を標準ライブラリに移した。古い名前を使うと、新しい名前を案内する。

| 以前 | 今 |
| --- | --- |
| `use package(ServiceProfile).profile.service.http as Http` | `use std.net.http.server as Http` |
| `use package(ServiceProfile).profile.service.form as Form` と `Form.require_one` | `Http.require_one` |
| パッケージ `reml-profile-service` の依存と、`--trait-lock`、`--trait-artifact` の指定 | 要らない |
| 診断コード `profile.service.…` | `net.http.server.…` |
| `ServiceErrorKind.ProviderMissing`、`ServiceErrorKind.Unsupported` | なくした。返す場面がなかった |
| 権限なしの `listen`、`serve_at` | `--capability net.tcp.listen` を渡す。ビルドしたプログラムを直接起動するときは `REML_LAUNCH_CAPABILITIES=net.tcp.listen@stable` を渡す |
