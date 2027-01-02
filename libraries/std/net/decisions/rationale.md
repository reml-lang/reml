# libraries/std/net の設計判断

比較時の記録から、この領域の判断と理由を収録しています。現在の規則と対応範囲は仕様・API 参照資料を優先します。

## N87 OS名前解決の取消しと実処理の終了

2026-12-03 JST 採用。同期の `resolve` は OS の名前解決を開始する前と、結果を公開する前に期限・取消しを確認する。開始時点で期限切れまたは取消し済みなら OS に要求を渡さない。実行中の OS 呼び出しが戻るまで同期の呼び出し元も待つ場合があることを仕様に明記する。 [現行の取消しと期限](../reference.md#51-stdnetaddr-と-stdnetnaming) N28の取消しと後始末

非同期の `resolve_async` は、同じ OS の名前解決を利用し、待機中の期限切れや取消しを呼び出し元に返す。期限切れ、利用者の取消し、名前解決自体の失敗は区別する。OS への引き渡し前に期限切れや取消しが確定した要求は開始せず、待機終了後に届いた結果は破棄する。 [Go の OS 呼び出しと待機の取消し](https://go.dev/src/net/cgo_unix.go#L42) [Python の名前解決](https://docs.python.org/3/library/asyncio-eventloop.html#dns) [Node.js の名前解決方式](https://nodejs.org/api/dns.html#implementation-considerations)

ランタイムは実行待ちと実行中の件数に上限を設ける。呼び出し元が先に戻った場合も、実行中の OS 呼び出しが終わるまで実行枠と処理に必要な資源を保持し、終了時にランタイムが回収する。 [Go の同時実行数の制限](https://go.dev/src/net/net.go#L801) [libuv の要求取消し](https://docs.libuv.org/en/v1.x/request.html#c.uv_cancel)

反映時には、試験用リゾルバーで開始前の取消しと期限切れ、実行中の待機打ち切り、遅れて届いた結果の破棄、上限到達と実行枠の解放を対照する。実際の OS リゾルバーを使う確認では、呼び出し元に結果が返った時点と、OS 呼び出しが終了してランタイムが実行枠を解放した時点を別々に観測する。 F366の実行台帳

## N91 通信エラーと要求を再送できる条件

2026-12-03 JST 採用。`NetError.retryable` は、通信の失敗について再試行を検討するための参考情報として保持する。HTTP の再送可否は、要求の送信状況、操作の冪等性、本文を再現できるか、呼び出し側の再試行方針を合わせて判断する。 [現行のエラー契約](../reference.md#9-neterror) [N89の要求再利用と自動再送](#d08n89-http-の構築送信および所有権) [HTTP の自動再試行](https://www.rfc-editor.org/rfc/rfc9110.html#section-9.2.2)

HTTP のエラーには、その試行の要求が未送信と確認できた状態、送信済みの可能性がある状態、応答を受信し始めた状態、進行状況が不明な状態を呼び出し側が区別できる情報を持たせる。例えば注文を作る `POST` では、未送信と確認できればその試行による注文は作られていない。送信済みの可能性がある場合や進行状況が不明な場合は処理済みの可能性を考慮する。`201` を受信した後に本文の取得が途切れた場合は、取得済みの応答情報を用いて注文結果を照合できるようにする。 [HTTP エラーの現行フィールド](../reference.md#6-stdnethttp)

反映時には、接続前に失敗した要求、送信後に応答を受け取れなかった要求、応答の受信途中で失敗した要求、進行状況を取得できない要求を対照する。通信上は同じ失敗分類でも、呼び出し側が送信状況と既知の応答情報から異なる対応を選べることを公開経路で確認する。 F370の実行台帳

## N92 ネットワーク監査の相関と終了結果の集計

2026-12-03 JST 採用。一回の HTTP 呼び出しに共通の `audit_id` を付け、要求・応答・終了の各イベントを対応付ける。途中で再送する場合は、同じ呼び出しの中で試行番号を区別する。要求・応答イベントは通信経過の追跡に使い、結果の集計では一回の呼び出しにつき終了イベントを一件だけ数える。 [Reml の `AuditEnvelope`](../../../../runtime/reference/diagnostics-audit-capabilities.md#6-stdsystemaudit-auditenvelope) [OpenTelemetry のログ相関](https://opentelemetry.io/docs/specs/otel/logs/data-model/#trace-context-fields) [Go の段階別トレース](https://pkg.go.dev/net/http/httptrace#ClientTrace) [NGINX の終了時ログ](https://nginx.org/en/docs/http/ngx_http_log_module.html#log_format)

終了イベントに、応答受信完了・通信失敗・期限切れ・利用者による取消しの結果と、分かっているステータスやバイト数を記録する。例えば `200` の応答ヘッダーの後に本文の受信が期限切れになった場合は、`net.status = 200` と期限切れの終了理由を両方残す。値が不明ならキーを `null` で残し、実測がゼロなら `0` を記録する。そのイベントの必須キーが完全に欠落した場合は `net.audit.missing_metadata` として警告する。 [ネットワーク監査の現行契約](../reference.md#10-監査ログと診断キー) [メタデータ欠落の運用](../../../../docs/guides/tooling/audit-metrics.md#net-監査メタデータ欠落の運用) [OpenTelemetry の HTTP スパン状態](https://opentelemetry.io/docs/specs/semconv/http/http-spans/#span-status)

集計時に開始側の記録は観測できて終了イベントが見つからない呼び出しは、観測期限までは進行中、期限を過ぎたら結果未観測として扱う。通信失敗率は応答受信完了・通信失敗・期限切れが確認できた呼び出しを母数とし、通信失敗と期限切れを数える。利用者による取消しと結果未観測は別の件数として報告する。 既存の監査実測

反映時には、同じ URL の並行要求と途中の再送で相関と試行番号を照合し、終了イベントを呼び出しごとに一件と数えることを確認する。応答完了、ステータス取得後の部分応答と期限切れ、通信失敗、利用者による取消し、終了イベント未観測を対照する。`null`・実測ゼロ・必須キーの完全欠落について、集計と警告が区別できることも公開経路で確認する。 F370の実行台帳

## HTTP を `std.net.http` にまとめる

2027-01-02 採用。`official.net.http` を `std.net.http` に統合し、パッケージ `reml-official-net` をなくした。どちらもランタイムの同じ通信処理を使い、型も同じだった。片方だけに上限と取消しがあり、同じ名前の `request` が別の操作を指していたため、分けておく理由がなかった。

- `request` は要求の組み立て、`send` は送信を表す。一回で送る以前の `std.net.http.request(client, request)` はなくした。
- 上限と取消しは `RequestOptions` にまとめ、`send`、`get`、`get_json` に必ず渡す。
- 型の別名 `Body`、`HeaderName`、`ClientOptions` は、`bytes`、`string`、`ClientConfig` と同じなので移さなかった。
- 応答を少しずつ読む `body_stream`、`read_body`、`close` は、応答全体を受け取った後の値を分けるだけで、しかも使えなかったため外した。本文を受信しながら読む操作は、必要になったときに設計する。
- 不正なヘッダーは `send` が断る。`header` の返値は `Request` なので、組み立てでは失敗を返せない。

## D08・N89 HTTP の構築・送信および所有権

2026-12-03 JST 採用。設定だけで判定できる不正はクライアント生成時に検証し、`official.net.http.client` と、新設する `std.net.http.try_client` は `Result<Client, HttpError>` を返す。例えば負の `max_redirects` はこの時点でエラーにする。既存の `std.net.http.client` は互換入口とし、設定が不正なときは従来どおり最初の送信で通信開始前にエラーを返す。 2027-01-01 に、互換入口をなくして `std.net.http.client` が設定を検証する形にまとめた。 [標準の設定検証](../reference.md#6-stdnethttp) [公式の生成契約](../reference.md#6-stdnethttp) [reqwest のクライアント生成](https://docs.rs/reqwest/latest/reqwest/struct.ClientBuilder.html#method.build)

公式の `request(method, url)` で要求を組み立て、`send` で通信を始める。空の本文や `Bytes` を持つ現在の `Request` は `send` が借用し、成功・失敗・取消しの後も呼び出し元が再利用できる。送信前の取消し後は、同じ要求を新しい送信オプションで使える。一度しか読めない送信用ストリームを将来提供する場合は、専用の型と所有権を受け取る送信操作で表す。要求の再利用と自動再送の可否は別の契約とし、自動再送は HTTP メソッドの性質や明示的な再試行方針に従う。 [現行の本文型](../reference.md#6-stdnethttp) [現行の公式送信](../reference.md#6-stdnethttp) [Java の要求再利用](https://docs.oracle.com/en/java/javase/26/docs/api/java.net.http/java/net/http/HttpRequest.Builder.html#build()) [Go の本文再生成](https://pkg.go.dev/net/http#NewRequestWithContext) [HTTP の自動再試行](https://www.rfc-editor.org/rfc/rfc9110.html#section-9.2.2)

反映時には、不正設定が `client`・`try_client` のどこで拒否されるかを、公式と標準の新旧入口で照合する。空の本文と `Bytes` について、同じ要求を連続して送信できることと、送信の失敗・取消しの後に再利用できることを確認する。送信前の取消しでは通信が始まらず、新しい送信オプションで同じ要求を送信できることを公開経路で確認する。移行例には、標準の `request` から公式の `request` と `send` に分ける手順と、クライアント生成時のエラー処理を示す。 既存の検証と範囲 F367・F811の実行台帳

### 採用前の比較

Reml の標準 `request` は既に構築した値を借用して送信する。公式 `request` は値を新たに構築し、`send` がその要求を消費する。標準入口で同じ値から2回送信でき、公式入口では送信後の再使用を型検査が拒否した。Go の `NewRequest` と `Client.Do` も構築と送信を分け、`Do` は HTTP の非 2xx 応答を転送エラーにしない。Reml の標準入口でもループバックの 404 は `Ok` となった。 [Reml の標準 HTTP](../reference.md#6-stdnethttp) [Reml の公式 HTTP](../reference.md#6-stdnethttp) 検証 [Go `NewRequest`](https://pkg.go.dev/net/http#NewRequest) [Go `Client.Do`](https://pkg.go.dev/net/http#Client.Do)

構築と送信に別名を付ける方式は副作用の入口を見つけやすく、両パッケージが共存するコードで旧呼出しを段階的に移行できる。要求全体を消費する方式は使用済みの値を型検査で追跡できる。再試行にはファクトリーや再構築の契約が要る。再使用可能な要求データと一回だけ読める本文を型で分ける方式なら両用途を表現できるが、既存の `Request` と本文の所持・再生条件を見直す必要がある。

## HTTP サーバーを `std.net.http.server` に移す

2027-01-02 採用。実行プロファイル `profile.service.http` と `profile.service.form` を `std.net.http.server` にまとめた。OS のソケットだけで動き、外部ライブラリを使わないので、標準ライブラリの規則に合う。要求と応答の型は、もともと `std.net.http` のものだった。

- `form` の操作は `require_one` だけで、`query` と `form` の結果に使う。モジュールを分けずに、同じ場所へ置いた。
- `listen` と `serve_at` は、`std.net.tcp.bind` と同じ `net.tcp.listen` の許可を確かめる。標準ライブラリにある以上、許可なしで待ち受ける抜け道にしてはならない。以前は確かめていなかった。
- 型の名前 `ServiceError` などは変えていない。使っていなかった `ProviderMissing` と `Unsupported` だけをなくした。
- 古い成果物のために残していた `text`、`json`、`serve` の初版の ABI をなくした。

## N23 HTTPサービスの接続・読取り上限と停止

2026-12-03 JST 採用。`max_connections` は同時に開いている接続数の上限とする。上限に達したら新規受付を待ち、接続が閉じて枠が空いたら次を受け付ける。`max_header_bytes` と `max_body_bytes` は一件の要求に適用する。`read_timeout_ms` は、ヘッダーと本文を合わせた一件の要求の読取り総時間を制限する。要求のサイズ上限超過や読取り期限切れでは、該当する要求・接続を終了し、サービスは待ち受けを続ける。 [現行の上限](../http-server.md#型と上限) [Go の同時接続上限](https://pkg.go.dev/golang.org/x/net/netutil#LimitListener) [Go の読取り期限](https://pkg.go.dev/net/http#Server) [Node.js の要求受信期限](https://nodejs.org/api/http.html#serverrequesttimeout) [NGINX の本文読取り期限](https://nginx.org/en/docs/http/ngx_http_core_module.html#client_body_timeout)

`ServerOptions` は明示的に渡し、よく使う有限の上限値は名前付きのプリセットで選べるようにする。`max_requests` は `Some(n)` で総要求数の上限を指定し、`None` で明示的な停止要求まで待ち受ける。総要求数は受理した HTTP 要求を数え、接続数とは別に扱う。件数上限への到達や停止要求では新規受付を止め、処理中の要求を停止用の期限まで待つ。`ServeReport` で件数上限への到達と明示的な停止要求を区別できるようにする。 [現行の明示 options](../http-server.md#公開api) [Go の停止処理](https://pkg.go.dev/net/http#Server.Shutdown)

反映時には、`max_connections = 1` で同時に二件目の接続を受け付けず、一件目を閉じれば二件目を処理できることを確認する。読取り期限が 500 ms の場合に、接続後 10 ms で届く要求、ヘッダーと本文の読取り総時間が期限を超える要求、接続が来ないまま 500 ms を超える待ち受けを対照する。サイズ上限超過後の待ち受け継続と、`Some(2)` での件数到達、`None` での停止要求、処理中の要求を待つ期限と終了理由を公開経路で確認する。 [現行実装との差](../http-server.md#providerとtarget) F184・F187の実行台帳

## N24 HTTP応答のステータス検証

2026-12-03 JST 採用。`std.net.http.server`（当時は `profile.service.http`）の `text` と `json` は共通の検証済み `ResponseStatus` を受け取る。最終応答用の値域は `200..=599` とし、`1xx` は HTTP の中間応答として扱う。よく使う値は `ResponseStatus::Created` などの名前付き定数で指定できる。実行時に得た整数は `ResponseStatus::from_int` で検証し、範囲外なら型付きエラーを返す。 [HTTP ステータスの範囲と中間応答](https://www.rfc-editor.org/rfc/rfc9110.html#section-15) [Rust のステータス型と定数](https://docs.rs/http/latest/http/status/struct.StatusCode.html) [ASP.NET Core のテキスト応答](https://learn.microsoft.com/en-us/dotnet/api/microsoft.aspnetcore.http.typedresults.text?view=aspnetcore-10.0) [ASP.NET Core の JSON 応答](https://learn.microsoft.com/en-us/dotnet/api/microsoft.aspnetcore.http.typedresults.json?view=aspnetcore-10.0)

有効なステータスを受けた `text` は `Response` を直接返す。`json` は `Result<Response, ServiceError>` を返し、エンコード失敗と本文のサイズ超過を扱う。例えば設定のステータスが `700` なら、テキスト・JSON とも応答生成前の `from_int` で失敗する。 [変更前の応答生成契約](../http-server.md#resource-lifecycle)

反映時には、整数からの変換で `199`、`200`、`599`、`600`、`700` を対照し、範囲外の値に対して呼び出し元が型付きエラーを処理できることを確認する。同じ有効なステータスを `text` と `json` に渡し、構築された応答値と実際に送出されたステータスを照合する。有効なステータスでの JSON エンコード失敗とサイズ超過も、ステータス検証と区別して確認する。 [現行の公開署名](../http-server.md#公開api)
