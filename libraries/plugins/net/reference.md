# `official.net` の HTTP・TLS・WebSocket

<a name="official-net-package-specification"></a>

HTTP の構築・送信・読取り、TLS の接続と証明書情報、WebSocket の送受信を扱う。利用するときは、[パッケージの有効化](#1-適用範囲)と[対応環境](#9-compatibilityとavailability)を確認する。TLS と WebSocket の対応表には、適合性試験で検証した範囲を記載する。

<a name="1-適用範囲"></a>

## パッケージの有効化

`reml-official-net` は、上限・取消し・明示的な資源のライフサイクル（resource lifecycle）を備えた HTTP、TLS、WebSocket API を提供する、版を持つ公式 package（versioned official package）である。

core `std.*` には含まれない。解決・検証済み package artifact がある consumer だけで、`official.net` namespace を公開する。

| 項目 | 値 |
| --- | --- |
| package | `reml-official-net@0.1.x` |
| namespace | `official.net` |
| ABI | `reml-official-net-0.1-v1` |

package が不在の場合は、import/package 解決時に拒否する。次の処理を禁止する。

- core registry への暗黙の登録。
- ambient HTTP/TLS provider への委譲。
- 未検証 target への availability の外挿。

標準面と製品 API の位置付けは[std.net §6](../../std/net/reference.md#6-stdnethttp)、互換性と対応環境は[互換性・ABI・対応環境](#互換性abi対応環境)を参照する。package の登録・検証条件と各 consumer の対応は実行台帳F807で照合する。

<a name="2-公開型と既存型の再利用"></a>

## 公開型と既存型の再利用

HTTP、TLS、WebSocket の3 slice は、次の package 型を追加する。

```reml
pub type Body = bytes
pub type HeaderName = string
pub type ClientOptions = ClientConfig

pub readonly record RequestOptions {
  max_body_bytes: uint,
  max_json_depth: uint,
  cancellation: Cancellation,
}

pub opaque type BodyReader

pub readonly record TlsClientOptions {
  use_system_roots: bool,
  alpn_protocols: List<string>,
  max_certificate_bytes: uint,
}

pub opaque type TlsClient
pub opaque type TlsStream
pub opaque type TlsError

pub readonly record CertificateInfo {
  subject: string,
  issuer: string,
  dns_names: List<string>,
  valid_from_unix_seconds: int,
  valid_to_unix_seconds: int,
  der_sha256: string,
}

pub readonly record WebSocketOptions {
  max_frame_bytes: uint,
  max_message_bytes: uint,
  receive_queue_capacity: uint,
  subprotocols: List<string>,
  cancellation: Cancellation,
}

pub opaque type WebSocket
pub opaque type WebSocketError
pub type Message = Text(string) | Binary(bytes)
pub type CloseCode = uint
```

| 対象 | 再利用・構築・所有の条件 |
| --- | --- |
| `Request`、`Response`、`Client`、`HttpError`、`Url` | `std.net` の同名型と同じ carrier を使う。 |
| `JsonDecode` | `std.encode.JsonDecode` を使う。 |
| `RequestOptions` | 利用者が構築できる readonly record。`max_body_bytes` と `max_json_depth` は、いずれも1以上でなければならない。 |
| `BodyReader` | body bytes を単独で所有する、一意所有の opaque handle。 |

既存 HTTP 型は[std.net §6](../../std/net/reference.md#6-stdnethttp)、`Url` は[std.net §5](../../std/net/reference.md#5-stdneturl)、`JsonDecode` は[std.encode §8.3](../../std/encode/reference.md#83-portable-base64--binary--csv--hex--typed-json-codec)を参照する。資源の移譲・解放は[HTTP 資源の所有と解放](#http-資源の所有と解放)、HTTP の上限と decode は[本文の上限・取消し・JSON デコード](#本文の上限取消しjson-デコード)と読み合わせる。共有型・trait の同一性は実行台帳F808、package 固有型の readonly・構築権限・所有は実行台帳F809で照合する。

## HTTP

クライアントを作り、リクエストを構築して `send` に渡す。GET には `get` や `get_json` も使える。取得した応答は本文を読み、`body_stream` で残りを移すか `close` で解放する。 [標準 HTTP からの移行例](#41-標準httpからの移行)

<a name="3-http第1-slice-api"></a>

### クライアントとリクエストの構築

default 引数は artifact ABI へ投影しない。options は明示する。

```reml
pub fn official.net.http.body(request: Request, body: Body) -> Request
pub fn official.net.http.body_stream(response: Response) -> BodyReader
pub fn official.net.http.client(options: ClientOptions) -> Result<Client, HttpError>
pub fn official.net.http.close(response: Response) -> Result<(), HttpError> !{net}
pub fn official.net.http.get(client: Client, url: Url, options: RequestOptions) -> Result<Response, HttpError> !{net, io.async}
pub fn official.net.http.get_json<T: JsonDecode>(client: Client, url: Url, options: RequestOptions) -> Result<T, HttpError> !{net, io.async}
pub fn official.net.http.header(request: Request, name: HeaderName, value: string) -> Request
pub fn official.net.http.query(request: Request, name: string, value: string) -> Request
```

`body`、`header`、`query` は、入力を呼出し中だけ借用する persistent builder である。入力を変更せず、再帰フィールドを保持する独立した owned `Request` を返す。

| 操作 | 入力・結果の規則 |
| --- | --- |
| `header` | name は空でない ASCII RFC token でなければならない。name と value の CR/LF を拒否する。 |
| `query` | UTF-8 byte を percent encoding し、既存 query へ挿入順に追加する。fragment は変更しない。 |

`client`・`body_stream`・`close` の資源の扱いは[HTTP 資源の所有と解放](#http-資源の所有と解放)、`get`・`get_json` の上限と取消しは[本文の上限・取消し・JSON デコード](#本文の上限取消しjson-デコード)を参照する。builder の失敗表現・所有と各 consumer の対応は実行台帳F810で照合する。

<a name="4-http第2-slice-api"></a>

### 送信と応答本文の読み取り

```reml
pub fn official.net.http.read_body(response: &write Response, limit: uint) -> Result<bytes, HttpError> !{net, io.async}
pub fn official.net.http.request(method: HttpMethod, url: Url) -> Request
pub fn official.net.http.send(client: Client, request: Request, options: RequestOptions) -> Result<Response, HttpError> !{net, io.async}
```

| 対象 | 構築・所有・失敗の条件 |
| --- | --- |
| `request` | method と URL を呼出し中だけ借用し、空の headers と body を持つ新しい owned `Request` を返す。 |
| `send` の入力 | `Client`、`Request`、`RequestOptions` を呼出し中だけ借用する。空の本文または `bytes` を持つ要求は成功・失敗・取消しの後も再利用できる。 |
| `send` の取消し・上限・失敗 | transport 前の取消しと transport 後の body 上限は `get` と同じとする。送信前の取消しの後は、別の `RequestOptions` で同じ要求を送信できる。 |

`read_body` は `Response` を借用したまま、その `Response` 固有の読取り位置（cursor）から、最大 `limit` byte を新しい owned `bytes` として返す。

| 条件・後続操作 | 結果と cursor の扱い |
| --- | --- |
| `limit == 0` | 空の bytes を返す。cursor は進めない。 |
| EOF 後の反復 read | 空の bytes を返す。 |
| 後続の `body_stream` | 未読残量だけを所有する。 |
| `close` | cursor の状態も破棄する。 |

同じ `Response` への並行 read は直列化する。呼出し順以外の公平性は保証しない。

要求を再利用できることと、要求を安全に自動再送できることは別の契約である。再送の判断には、送信状況、HTTPメソッド、本文の再現可否、呼出し側の再試行方針を使う。共有型は[公開型と既存型の再利用](#公開型と既存型の再利用)、`Response` の消費と解放は[HTTP 資源の所有と解放](#http-資源の所有と解放)、HTTP の上限と取消しは[本文の上限・取消し・JSON デコード](#本文の上限取消しjson-デコード)を参照する。 [D08・N89の採用仕様](decisions/rationale.md#d08n89-http-の構築送信および所有権) [HTTPの再送条件](https://www.rfc-editor.org/rfc/rfc9110.html#section-9.2.2)

`get`、`get_json`、`send` の通信失敗は、標準HTTPと同じ `HttpError.progress` を返す。送信前の取消しは `NotSent` を返す。ネイティブ提供元はソケットの送受信待ちにも取消しを確認する。応答の受信開始後に取り消した場合や、応答の解析・本文上限の判定で失敗した場合は `ResponseStarted` を返し、確認できたステータスとヘッダーを `status` と `response_headers` に引き継ぐ。各呼び出しの監査イベントは一つの `audit_id` で結び、送信前・受信途中の取消しも終了イベントへ記録する。 [共有の失敗型](../../std/net/reference.md#6-stdnethttp) [HTTP監査の契約](../../std/net/reference.md#10-監査ログと診断キー)

<a name="8-上限取消しdecode"></a>

### 本文の上限・取消し・JSON デコード

| 操作 | body・decode の条件と失敗 |
| --- | --- |
| `get` | GET `Request` を構築する。transport 成功後も、`max_body_bytes` を超える body を `HttpError.BodyTooLarge` として破棄する。 |
| `get_json` | 同じ body 上限を先に適用し、UTF-8 と JSON を検証する。nesting が `max_json_depth` を超えた場合は `HttpError.InvalidResponse` へ写像する。 |

decode 途中の値と `Response` は、success/error の双方で漏らさない。

| 取消しの時点 | 確認する位置 |
| --- | --- |
| 既に cancel 済みの token | DNS/connect より前に失敗する。 |
| 実行中の取消し | transport の connect、write、read、decode の phase 境界で確認する。 |

取消しは、安定 diagnostic key `official.net.http.cancelled` を持つ `HttpError` とする。通常の成功値へ変換しない。

options と共有型は[公開型と既存型の再利用](#公開型と既存型の再利用)、`get`・`get_json` の署名は[クライアントとリクエストの構築](#クライアントとリクエストの構築)を参照する。body/depth の測定、型付き decode、実行中の phase ごとの取消しと失敗時の所有は、実行台帳F816へ引き継ぐ。

<a name="7-resource-lifecycle"></a>

### HTTP 資源の所有と解放

`Client` は、`std.net` の一意所有の versioned handle ABI を再利用する。HTTP operation は、呼出し中だけ `Client` を借用する。

不正な `ClientOptions` はクライアント生成時に `ProtocolViolation` と `official.net.http.invalid_client_options` を返す。

`body_stream` と `close` は、`Response` を消費する排他的な操作である。

| 操作・対象 | 移譲・解放の条件 |
| --- | --- |
| `body_stream` 成功時 | `Response` body を1個の `BodyReader` へ移す。元の `Response` の alias を残さない。 |
| `close` | `Response` の再帰 graph を解放する。 |
| `BodyReader` の final drop | payload を一度だけ解放する。 |

reader 取得後の `Response` 利用、close 後利用、二重 close は、source ownership 検査で拒否する。foreign/stale な runtime carrier も fail-close する。

リクエストと応答本文の操作条件は[クライアントとリクエストの構築](#3-http第1-slice-api)と[送信と応答本文の読み取り](#4-http第2-slice-api)を参照する。所有権検査、実行時の拒否、最終解放の対応は実行台帳F815で照合する。

<a name="41-標準httpからの移行"></a>

### 標準 HTTP からの移行

`reml-official-net` を依存に加え、解決した依存の別名を `OfficialNet` とする。標準HTTPで `std.net.http.request(client, request)` を使っていたコードでは、公式の構築と送信を次のように分ける。クライアント生成の `Err` は送信前に伝播する。

```reml
use package(OfficialNet).official.net as Net

fn fetch(url: Url, config: ClientConfig, options: RequestOptions) -> Result<Response, HttpError> {
  let client = try Net.http.client(config)
  let request = Net.http.request(HttpMethod.Get, url)
  Net.http.send(client, request, options)
}
```

新しい成果物は借用を受け取る `reml_official_net_http_send_v2` を使う。既存成果物の `reml_official_net_http_send_v1` は、渡された所有参照を受け取る従来の呼出し規則を保つ。 変更前のABIの検証

<a name="5-tls-api"></a>

## TLS

```reml
pub fn official.net.tls.client(options: TlsClientOptions) -> Result<TlsClient, TlsError> !{security}
pub fn official.net.tls.close(stream: TlsStream) -> Result<(), TlsError> !{net}
pub fn official.net.tls.connect(client: TlsClient, stream: TcpStream, server_name: string, deadline: Option<Deadline>) -> Result<TlsStream, TlsError> !{net, security}
pub fn official.net.tls.negotiated_protocol(stream: TlsStream) -> Option<string>
pub fn official.net.tls.peer_certificate(stream: TlsStream) -> Result<CertificateInfo, TlsError>
```

| 対象 | 上限・入力条件 |
| --- | --- |
| `TlsClientOptions.alpn_protocols` | 最大32要素。各要素は1..255 byte。 |
| `max_certificate_bytes` | 1..16 MiB。 |
| `server_name` | 最大253 byte の ASCII DNS 名。 |

不正な options、不正または stale な carrier、期限切れは、network handshake 前に安定 key を持つ `TlsError` へ写像する。

| 操作・対象 | 借用・消費・返却値の条件 |
| --- | --- |
| `connect` の借用入力 | `TlsClient`、server name、deadline を借用する。 |
| `connect` の stream | success/error の双方で `TcpStream` を消費する。成功時は、単独所有の `TlsStream` へ underlying stream を移す。 |
| `close` | `TlsStream` を消費する。二重 close は source ownership 検査または runtime fail-close で拒否する。 |
| `negotiated_protocol` | stream を借用する。ALPN 未選択は `None` とする。 |
| `peer_certificate` | stream を借用し、peer metadata を新しい owned `CertificateInfo` として返す。 |

Darwin arm64 の初回 provider は、決定的な conformance carrier である。検証する範囲は、ABI、所有権、上限、metadata の投影とする。

次の項目は、この slice では未監査である。

- 暗号 handshake。
- trust store の検証。
- 実サーバーとの TLS/HTTPS 相互運用。

この carrier の成功証拠を、実運用の secure transport の保証へ外挿してはならない。

公開型は[公開型と既存型の再利用](#公開型と既存型の再利用)、ABI と対応環境は[互換性・ABI・対応環境](#互換性abi対応環境)を参照する。失敗時の `TcpStream` 消費、上限の測定対象、ALPN の重複条件と conformance の範囲は、本文・設計判断・実装の照合事項として実行台帳F812へ引き継ぐ。

<a name="6-websocket-api"></a>

## WebSocket

```reml
pub fn official.net.websocket.close(socket: WebSocket, code: CloseCode, reason: string) -> Result<(), WebSocketError> !{net, io.async}
pub fn official.net.websocket.connect(url: Url, options: WebSocketOptions) -> Result<WebSocket, WebSocketError> !{net, io.async}
pub fn official.net.websocket.ping(socket: WebSocket, payload: bytes) -> Result<(), WebSocketError> !{net, io.async}
pub fn official.net.websocket.receive(socket: WebSocket, cancellation: Cancellation) -> Result<Option<Message>, WebSocketError> !{net, io.async}
pub fn official.net.websocket.send(socket: WebSocket, message: Message, cancellation: Cancellation) -> Result<(), WebSocketError> !{net, io.async}
pub fn official.net.websocket.upgrade(request: Request, options: WebSocketOptions) -> Result<(Response, WebSocket), WebSocketError> !{net, io.async}
```

`connect` は、`ws` または `wss` scheme の `Url` だけを受理する。正準 `Url` carrier は、HTTP/TLS の `http`・`https` と UDP の `udp` に加え、次の default port を保持する。

| scheme | default port |
| --- | --- |
| `ws` | 80 |
| `wss` | 443 |

`upgrade` は、success/error の双方で `Request` を消費する。成功時は、status 101 の `Response` と新しい `WebSocket` を返す。

| 対象 | 上限・入力条件 |
| --- | --- |
| `WebSocketOptions.max_frame_bytes` | 1..1 MiB。 |
| `max_message_bytes` | 1..16 MiB。 |
| frame 上限と message 上限の関係 | frame 上限は message 上限以下でなければならない。 |
| `receive_queue_capacity` | 1..1024。 |
| subprotocol | 最大32要素。各要素は1..255 byte の ASCII。 |
| ping payload | 最大125 byte。 |
| close reason | 最大123 byte。 |
| close code | 1000..4999 から、1004、1005、1006、1015 を除く。 |

`send`、`receive`、`ping` は socket を借用する。`close` は socket を消費する。

`WebSocket` は open 状態と上限付きの受信キューを単独で所有する。close 後の利用、二重 close、他の提供元の値は、所有権検査または実行時の検査で拒否する。 実行台帳F815

| 操作・条件 | queue・状態・返値の規則 |
| --- | --- |
| `send` | メッセージ全体を一度に（atomic に）公開する。 |
| `ping` | payload をアプリケーションのメッセージ queue へ入れない。 |
| 既に cancel 済みの token | queue や connection state を変更する前に `WebSocketError` とする。 |
| `Message` の tag | `Message::Text` は明示 tag 0、`Message::Binary` は明示 tag 1 を持つ。 |
| `receive` の `None` | terminal であり、かつ queue が drain 済みの場合だけを表す。 |
| open 状態で直ちに値を返せない場合 | 決定的な conformance carrier は `official.net.websocket.would_block` を返す。 |

Darwin arm64 の初回 provider は、上限を持つプロセス内 queue（bounded in-process queue）による conformance 実装である。検証する範囲は、状態、ABI、所有権とする。

次の項目は未監査である。

- 実際の HTTP upgrade。
- wire framing。
- remote peer との相互運用。
- TLS transport との相互運用。

公開型は[公開型と既存型の再利用](#公開型と既存型の再利用)、資源の消費・解放は[HTTP 資源の所有と解放](#http-資源の所有と解放)、対応環境は[互換性・ABI・対応環境](#互換性abi対応環境)を参照する。URL・上限・upgrade の照合事項は実行台帳F813、queue・terminal・取消しと既決の送信・ping 条件への追従は実行台帳F814へ引き継ぐ。

<a name="9-compatibilityとavailability"></a>

## 互換性・ABI・対応環境

既存の `std.net.http.client` と `std.net.http.request` は、別 API ID を持つ compatibility surface として維持する。本 package の提供は、次の変更を許可するものではない。

- 既存 source の削除。
- core builtin 化。

22 value は、次の versioned symbol へ接続する。内訳は本章の宣言群に対応する。

| API 群 | value 数 | 接続する symbol |
| --- | --- | --- |
| HTTP | 11 | `send` は `reml_official_net_http_send_v2`。その他は `reml_official_net_http_<operation>_v1` |
| TLS | 5 | `reml_official_net_tls_<operation>_v1` |
| WebSocket | 6 | `reml_official_net_websocket_<operation>_v1` |

対応環境と結果の扱いは、次の表に示す。

| 区分 | 対応環境・結果の扱い |
| --- | --- |
| 初回 conformance | 明示 package artifact、direct Rust provider、Darwin arm64 LLVM AOT に限定する。 |
| Wasm/WASI | package ABI を持たない間は fail-close する。 |
| 結果を外挿しない環境 | JIT、interpreter、Linux、Windows、実際の TLS/HTTPS/WebSocket 相互運用。 |

標準 HTTP 面との署名・所有権の比較は[std.net §6](../../std/net/reference.md#6-stdnethttp)を参照する。互換 adapter・22経路・各環境の証拠は実行台帳F817、章内の残件と再訪条件は実行台帳「4.12 Net の章内確認と引継ぎ」へ引き継ぐ。
