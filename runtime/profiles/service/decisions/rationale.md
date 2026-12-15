# runtime/profiles/service の設計判断

比較時の記録から、この領域の判断と理由を収録しています。現在の規則と対応範囲は仕様・API 参照資料を優先します。

## N23 HTTPサービスの接続・読取り上限と停止

2026-12-03 JST 採用。`max_connections` は同時に開いている接続数の上限とする。上限に達したら新規受付を待ち、接続が閉じて枠が空いたら次を受け付ける。`max_header_bytes` と `max_body_bytes` は一件の要求に適用する。`read_timeout_ms` は、ヘッダーと本文を合わせた一件の要求の読取り総時間を制限する。要求のサイズ上限超過や読取り期限切れでは、該当する要求・接続を終了し、サービスは待ち受けを続ける。 [現行の上限](../reference.md#型と上限) [Go の同時接続上限](https://pkg.go.dev/golang.org/x/net/netutil#LimitListener) [Go の読取り期限](https://pkg.go.dev/net/http#Server) [Node.js の要求受信期限](https://nodejs.org/api/http.html#serverrequesttimeout) [NGINX の本文読取り期限](https://nginx.org/en/docs/http/ngx_http_core_module.html#client_body_timeout)

`ServerOptions` は明示的に渡し、よく使う有限の上限値は名前付きのプリセットで選べるようにする。`max_requests` は `Some(n)` で総要求数の上限を指定し、`None` で明示的な停止要求まで待ち受ける。総要求数は受理した HTTP 要求を数え、接続数とは別に扱う。件数上限への到達や停止要求では新規受付を止め、処理中の要求を停止用の期限まで待つ。`ServeReport` で件数上限への到達と明示的な停止要求を区別できるようにする。 [現行の明示 options](../reference.md#公開api) [既存の停止管理](../reference.md#lifecycleとsupervisor) [Go の停止処理](https://pkg.go.dev/net/http#Server.Shutdown)

反映時には、`max_connections = 1` で同時に二件目の接続を受け付けず、一件目を閉じれば二件目を処理できることを確認する。読取り期限が 500 ms の場合に、接続後 10 ms で届く要求、ヘッダーと本文の読取り総時間が期限を超える要求、接続が来ないまま 500 ms を超える待ち受けを対照する。サイズ上限超過後の待ち受け継続と、`Some(2)` での件数到達、`None` での停止要求、処理中の要求を待つ期限と終了理由を公開経路で確認する。 [現行実装との差](../reference.md#providerとtarget) F184・F187の実行台帳

## N24 HTTP応答のステータス検証

2026-12-03 JST 採用。`profile.service.http` の `text` と `json` は共通の検証済み `ResponseStatus` を受け取る。最終応答用の値域は `200..=599` とし、`1xx` は HTTP の中間応答として扱う。よく使う値は `ResponseStatus::Created` などの名前付き定数で指定できる。実行時に得た整数は `ResponseStatus::from_int` で検証し、範囲外なら型付きエラーを返す。 [HTTP ステータスの範囲と中間応答](https://www.rfc-editor.org/rfc/rfc9110.html#section-15) [Rust のステータス型と定数](https://docs.rs/http/latest/http/status/struct.StatusCode.html) [ASP.NET Core のテキスト応答](https://learn.microsoft.com/en-us/dotnet/api/microsoft.aspnetcore.http.typedresults.text?view=aspnetcore-10.0) [ASP.NET Core の JSON 応答](https://learn.microsoft.com/en-us/dotnet/api/microsoft.aspnetcore.http.typedresults.json?view=aspnetcore-10.0)

有効なステータスを受けた `text` は `Response` を直接返す。`json` は `Result<Response, ServiceError>` を返し、エンコード失敗と本文のサイズ超過を扱う。例えば設定のステータスが `700` なら、テキスト・JSON とも応答生成前の `from_int` で失敗する。 [変更前の応答生成契約](../reference.md#resource-lifecycle)

反映時には、整数からの変換で `199`、`200`、`599`、`600`、`700` を対照し、範囲外の値に対して呼び出し元が型付きエラーを処理できることを確認する。同じ有効なステータスを `text` と `json` に渡し、構築された応答値と実際に送出されたステータスを照合する。有効なステータスでの JSON エンコード失敗とサイズ超過も、ステータス検証と区別して確認する。 [現行の公開署名](../reference.md#公開api)
