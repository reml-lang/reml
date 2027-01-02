# std.net practical サンプル

`std.net` の URL、HTTP、UDP、TCP の使い方を、機能ごとの最小の例で示します。失敗したときは、診断キーを返します。

- 型検査はフロントエンドの試験 `example_sources` が、このディレクトリのすべての例に対して行います。
- ランタイムの結果は [成功時の期待値](../../../expected/runtime_smoke/net/current/README.md) と [失敗時の期待値](../../../expected/runtime_smoke/net/failure/current/README.md) で確かめます。
- 監査の内容は `tests/expected/practical/std_net/` の `canonical.audit.jsonl` にあります。

## `http_get/`

- `std.net.url.parse`、`std.net.http.request`、`std.net.http.send` を組み合わせた最小 HTTP GET。
- loopback endpoint は `http://127.0.0.1:18080/health?x=1#frag`。
- `HttpErrorKind::InvalidUrl` への正規化と request/response 監査キーを確認する。
- request line は `/health?x=1` として送られ、`fragment` は wire に出さない。response 側では `Content-Type: text/plain` と `X-Reml-Reply: network_api_completion` を `Response.headers` current truth として読む。

## `http_post/`

- `std.net.url.parse`、`std.net.http.request`、`std.net.http.send` を組み合わせた最小 HTTP POST。
- loopback endpoint は `http://127.0.0.1:18080/submit?x=1#frag`。
- request line は `/submit?x=1` として送られ、`fragment` は wire に出さない。
- current truth では `Content-Length: 4`、wire body `ping`、response body `ok` を practical oracle と fixed pipeline で確認する。

## `tcp_echo/`

- `std.net.tcp` で待ち受けと接続を行い、`ping` を送って受け取り、書き込み側の終了と、3つのソケットの終了まで行う。
- ポートは `127.0.0.1:0` を渡して自動で割り当て、`Tcp.local_address` で調べる。
- 起動時に `--capability net --capability net.tcp.connect --capability net.tcp.listen` を渡す。監査には `net.tcp.listen` と `net.tcp.connect` が残る。

## `udp_echo/`

- `std.net.udp` で開いたソケットから自分自身へ `ping` を送り、データグラムを受け取って閉じる。
- 起動時に `--capability net --capability net.udp.bind --capability net.udp.send --capability net.udp.receive` を渡す。監査には `net.udp.send` と `net.udp.receive` が残る。

関連ドキュメント:
- [std-net-basics.md](../../../../docs/guides/runtime/std-net-basics.md)
- [2-9-std-net.md](../../../../libraries/std/net/reference.md)
