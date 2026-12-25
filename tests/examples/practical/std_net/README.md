# std.net practical サンプル

`std.net` の URL、HTTP、UDP、TCP の使い方を、機能ごとの最小の例で示します。どの例も URL を解析し、失敗時は診断キーを返します。

- 型検査はフロントエンドの試験 `example_sources` が、このディレクトリのすべての例に対して行います。
- ランタイムの結果は [成功時の期待値](../../../expected/runtime_smoke/net/current/README.md) と [失敗時の期待値](../../../expected/runtime_smoke/net/failure/current/README.md) で確かめます。
- 監査の内容は `tests/expected/practical/std_net/` の `canonical.audit.jsonl` にあります。

## `http_get/`

- `std.net.url.parse` と `std.net.http.request` を組み合わせた最小 HTTP GET。
- loopback endpoint は `http://127.0.0.1:18080/health?x=1#frag`。
- `HttpErrorKind::InvalidUrl` への正規化と request/response 監査キーを確認する。
- request line は `/health?x=1` として送られ、`fragment` は wire に出さない。response 側では `Content-Type: text/plain` と `X-Reml-Reply: network_api_completion` を `Response.headers` current truth として読む。

## `http_post/`

- `std.net.url.parse` と `std.net.http.request` を組み合わせた最小 HTTP POST。
- loopback endpoint は `http://127.0.0.1:18080/submit?x=1#frag`。
- request line は `/submit?x=1` として送られ、`fragment` は wire に出さない。
- current truth では `Content-Length: 4`、wire body `ping`、response body `ok` を practical oracle と fixed pipeline で確認する。

## `udp_send/`

- `std.net.socket.udp.bind` と `send_to` を組み合わせる最小 UDP 送信。
- ローカルの送信元は `127.0.0.1:19002`。自動割り当てを使う例は [UDPプロファイルへの移行](../../../../libraries/std/net/reference.md#81-profilenetudp-への製品境界) を参照する。
- loopback peer は `127.0.0.1:19000`。
- URLとUDPの失敗時は診断キーを返す。通信時は `net.peer` と `net.request_bytes` を確認する。

## `udp_recv/`

- `std.net.socket.udp.bind` と `recv_from` を組み合わせる最小 UDP 受信。
- loopback bind は `127.0.0.1:19001`、固定 sender は `127.0.0.1:19002`。
- `Datagram` return contract と `net.peer` / `net.response_bytes` を確認する。

## `udp_close/`

- `std.net.socket.udp.bind` と `close` を組み合わせる最小 UDP lifecycle representative。
- loopback bind は `127.0.0.1:19003`。
- `Udp.close` が `Result<(), NetError>` を返し、close 後 handle が再利用不能へ正規化される current surface を確認する。

## `tcp_connect/`

- `std.net.socket.tcp.connect` を使う最小 loopback connect。
- loopback endpoint は `http://127.0.0.1:20001/`。
- `NetErrorKind::InvalidAddress` への正規化と `net.tcp.connect` 監査キーを確認する。

## `tcp_listen/`

- `std.net.socket.tcp.listen` を使う最小 loopback listen。
- loopback endpoint は `http://127.0.0.1:20002/`。
- `NetErrorKind::InvalidAddress` への正規化と `net.tcp.listen` 監査キーを確認する。

## `tcp_accept/`

- `std.net.socket.tcp.accept` を使う最小 TCP accept。
- loopback endpoint は `http://127.0.0.1:20003/`。
- current boundary では `net.tcp.listen` capability / audit にぶら下がる return contract を確認する。

## `tcp_close/`

- `std.net.socket.tcp.close` を使う最小 TCP stream close。
- loopback endpoint は `http://127.0.0.1:20004/`。
- current boundary では `net.tcp.connect` capability にぶら下がる lifecycle contract を確認し、新しい audit event は追加しない。

## `tcp_listener_close/`

- `std.net.socket.tcp.listener.close` を使う最小 TCP listener close。
- loopback endpoint は `http://127.0.0.1:20005/`。
- current boundary では `net.tcp.listen` capability にぶら下がる listener lifecycle contract を確認し、新しい audit event は追加しない。

関連ドキュメント:
- [std-net-basics.md](../../../../docs/guides/runtime/std-net-basics.md)
- [2-9-std-net.md](../../../../libraries/std/net/reference.md)
