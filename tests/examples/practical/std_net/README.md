# std.net practical サンプル

`std.net` の URL / HTTP GET/POST / UDP send/recv/close / TCP connect / TCP listen / TCP accept / TCP close / TCP listener close を、監査メタデータ付きで確認する practical スイート。

> role note: [canonical.reml](http_get/canonical.reml) は HTTP GET の practical representative、[canonical.reml](http_post/canonical.reml) は HTTP POST の practical representative、[canonical.reml](udp_send/canonical.reml) は `std.net.socket.udp.bind` / `send_to`、[canonical.reml](udp_recv/canonical.reml) は `std.net.socket.udp.recv_from`、[canonical.reml](udp_close/canonical.reml) は `std.net.socket.udp.close` を確認する UDP representative、[canonical.reml](tcp_connect/canonical.reml) は `std.net.socket.tcp.connect`、[canonical.reml](tcp_listen/canonical.reml) は `std.net.socket.tcp.listen`、[canonical.reml](tcp_accept/canonical.reml) は `std.net.socket.tcp.accept`、[canonical.reml](tcp_close/canonical.reml) は `std.net.socket.tcp.close`、[canonical.reml](tcp_listener_close/canonical.reml) は `std.net.socket.tcp.listener.close` を確認する TCP representative として扱う。
> current boundary: 現時点の repo truth では practical sample から minimal runtime bridge まで接続済みであり、loopback 実 I/O を前提に `net.*` audit metadata contract へ寄せている。`Url.parse` は `scheme`, `authority`, `path`, `query`, `fragment` を持つ current record surface を返し、`authority` は `user_info`, `host`, `port` へ分離済みである。Gate 48 以降は `Url.build` も `UrlParts = { scheme, user_info, host, port, path, query, fragment } -> Result<Url, UrlError>` の pure builder として current truth に含める。HTTP practical representative は GET が `http://127.0.0.1:18080/health?x=1#frag`、POST が `http://127.0.0.1:18080/submit?x=1#frag` を current canonical URL とし、wire 上では `path + ?query` を送り `fragment` は送らない。Gate 49 以降は [std-canonical-net-http-get-smoke.reml](../../runtime_smoke/std-canonical-net-http-get-smoke.reml) を source-level behavior owner として追加し、`Response { status: 200, body: "ok" }` を source smoke から直接固定する。Gate 54 以降は [std-canonical-net-http-header-smoke.reml](../../runtime_smoke/std-canonical-net-http-header-smoke.reml) を header owner として追加し、`default_headers` と request `headers` の merge、request 側 override、`Host` / `Connection` / `Content-Length` の reserved header 再構成を source smoke から直接固定する。Gate 55 以降は [std-canonical-net-http-post-smoke.reml](../../runtime_smoke/std-canonical-net-http-post-smoke.reml) を POST/body owner として追加し、`POST`、non-empty body、`Content-Length` の body byte 数再構成を source smoke から直接固定する。Gate 56 以降は [std-canonical-net-http-response-headers-smoke.reml](../../runtime_smoke/std-canonical-net-http-response-headers-smoke.reml) を response headers owner として追加し、`Response.headers` が `Content-Type: text/plain` と `X-Reml-Reply: network_api_completion` を返す current truth を source smoke から直接固定する。Gate 57 以降は [canonical.reml](http_post/canonical.reml) を POST practical owner として追加し、practical oracle [canonical.audit.jsonl](../../../expected/practical/std_net/http_post/canonical.audit.jsonl) と fixed pipeline owner `reports/build-artifacts/stdlib-rebuild-pipeline/core-net-http-post` で `POST` の audit / loopback 実 I/O を固定する。source-level representative と oracle は [std-canonical-net-http-get-smoke.reml](../../runtime_smoke/std-canonical-net-http-get-smoke.reml) / [std-canonical-net-http-header-smoke.reml](../../runtime_smoke/std-canonical-net-http-header-smoke.reml) / [std-canonical-net-http-post-smoke.reml](../../runtime_smoke/std-canonical-net-http-post-smoke.reml) / [std-canonical-net-http-response-headers-smoke.reml](../../runtime_smoke/std-canonical-net-http-response-headers-smoke.reml) / [std-canonical-net-audit-smoke.reml](../../runtime_smoke/std-canonical-net-audit-smoke.reml) / [std-canonical-net-tcp-connect-smoke.reml](../../runtime_smoke/std-canonical-net-tcp-connect-smoke.reml) / [std-canonical-net-udp-recv-smoke.reml](../../runtime_smoke/std-canonical-net-udp-recv-smoke.reml) / [std-canonical-net-udp-lifecycle-smoke.reml](../../runtime_smoke/std-canonical-net-udp-lifecycle-smoke.reml) / [std-canonical-net-url-build-smoke.reml](../../runtime_smoke/std-canonical-net-url-build-smoke.reml) / [tests/expected/runtime_smoke/net/current/](../../../expected/runtime_smoke/net/current) に分離し、practical oracle は [tests/expected/practical/std_net/http_get/canonical.audit.jsonl](../../../expected/practical/std_net/http_get/canonical.audit.jsonl) / [tests/expected/practical/std_net/http_post/canonical.audit.jsonl](../../../expected/practical/std_net/http_post/canonical.audit.jsonl) / [tests/expected/practical/std_net/udp_send/canonical.audit.jsonl](../../../expected/practical/std_net/udp_send/canonical.audit.jsonl) / [tests/expected/practical/std_net/udp_recv/canonical.audit.jsonl](../../../expected/practical/std_net/udp_recv/canonical.audit.jsonl) に固定する。fixed pipeline 層では HTTP は `reports/build-artifacts/stdlib-rebuild-pipeline/core-net-http-get` を GET の practical / bridge / loopback 実 I/O の正本、`reports/build-artifacts/stdlib-rebuild-pipeline/core-net-http-post` を POST の practical / bridge / loopback 実 I/O の正本、`reports/build-artifacts/stdlib-rebuild-pipeline/std-canonical-net-audit-smoke` を audit metadata shape の正本として扱い、generated binary の stdout current truth は GET / POST ともに `net.http.request` / `net.http.response` の audit 2 行とする。UDP 側は `reports/build-artifacts/stdlib-rebuild-pipeline/core-net-udp-send` と `reports/build-artifacts/stdlib-rebuild-pipeline/std-canonical-net-udp-lifecycle-smoke` を併存させ、send-side helper は `udp-recv-once --ready-file <path>` で bind 完了を通知し、stdout current truth は send-side が 0 byte、lifecycle 側が `net.udp.receive` audit 1 行である。TCP 側は `reports/build-artifacts/stdlib-rebuild-pipeline/std-canonical-net-tcp-close-smoke`、`reports/build-artifacts/stdlib-rebuild-pipeline/std-canonical-net-tcp-accept-smoke`、`reports/build-artifacts/stdlib-rebuild-pipeline/std-canonical-net-tcp-lifecycle-smoke` の 3 本併存で、stdout はすべて 0 byte を current truth とする。

## HTTP owner matrix

- runtime/front oracle:
  [runtime/src/lib.rs](../../../../runtime/src/lib.rs) の `net_bridge_http_*` と [tests/expected/runtime_smoke/net/current/README.md](../../../expected/runtime_smoke/net/current/README.md) / [tests/expected/runtime_smoke/net/failure/current/README.md](../../../expected/runtime_smoke/net/failure/current/README.md)
- source owner:
  [std-canonical-net-http-get-smoke.reml](../../runtime_smoke/std-canonical-net-http-get-smoke.reml) / [std-canonical-net-http-header-smoke.reml](../../runtime_smoke/std-canonical-net-http-header-smoke.reml) / [std-canonical-net-http-post-smoke.reml](../../runtime_smoke/std-canonical-net-http-post-smoke.reml) / [std-canonical-net-http-response-headers-smoke.reml](../../runtime_smoke/std-canonical-net-http-response-headers-smoke.reml) / [std-canonical-net-http-response-invalid-smoke.reml](../../runtime_smoke/std-canonical-net-http-response-invalid-smoke.reml) / [std-canonical-net-http-response-header-strict-invalid-smoke.reml](../../runtime_smoke/std-canonical-net-http-response-header-strict-invalid-smoke.reml)
- audit owner:
  `reports/build-artifacts/stdlib-rebuild-pipeline/std-canonical-net-audit-smoke`
- practical owner:
  [canonical.reml](http_get/canonical.reml) / [canonical.reml](http_post/canonical.reml)
- fixed pipeline owner:
  `reports/build-artifacts/stdlib-rebuild-pipeline/core-net-http-get` / `reports/build-artifacts/stdlib-rebuild-pipeline/core-net-http-post`

読む順:

1. runtime/front oracle
2. source owner
3. audit owner
4. practical owner
5. fixed pipeline owner

deferred:

- response headers practical owner は未追加
- multi-value header / case folding / richer normalization は未追加
- response-side dedicated practical / fixed pipeline owner は未追加

## `http_get/`

- `std.net.url.parse` と `std.net.http.request` を組み合わせた最小 HTTP GET。
- practical owner は [canonical.reml](http_get/canonical.reml)、source owner は [std-canonical-net-http-get-smoke.reml](../../runtime_smoke/std-canonical-net-http-get-smoke.reml) として分離して読む。
- header owner は [std-canonical-net-http-header-smoke.reml](../../runtime_smoke/std-canonical-net-http-header-smoke.reml) として source owner から分離して読む。
- POST/body owner は [std-canonical-net-http-post-smoke.reml](../../runtime_smoke/std-canonical-net-http-post-smoke.reml) として source owner / header owner から分離して読む。
- response headers owner は [std-canonical-net-http-response-headers-smoke.reml](../../runtime_smoke/std-canonical-net-http-response-headers-smoke.reml) として GET / header / POST owner から分離して読む。
- response failure owner は [std-canonical-net-http-response-invalid-smoke.reml](../../runtime_smoke/std-canonical-net-http-response-invalid-smoke.reml) と [std-canonical-net-http-response-header-strict-invalid-smoke.reml](../../runtime_smoke/std-canonical-net-http-response-header-strict-invalid-smoke.reml) として success owner から分離して読む。
- loopback endpoint は `http://127.0.0.1:18080/health?x=1#frag`。
- `HttpErrorKind::InvalidUrl` への正規化と request/response 監査キーを確認する。
- request line は `/health?x=1` として送られ、`fragment` は wire に出さない。response 側では `Content-Type: text/plain` と `X-Reml-Reply: network_api_completion` を `Response.headers` current truth として読む。

## `http_post/`

- `std.net.url.parse` と `std.net.http.request` を組み合わせた最小 HTTP POST。
- practical owner は [canonical.reml](http_post/canonical.reml)、source owner は [std-canonical-net-http-post-smoke.reml](../../runtime_smoke/std-canonical-net-http-post-smoke.reml) として分離して読む。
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
