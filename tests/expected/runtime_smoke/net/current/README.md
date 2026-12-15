# `std.net` current oracle

このディレクトリには、2026-03-29 時点で current 実装から再現できる `net.*` source-level audit representative の oracle を置く。

- representative:
  [std-canonical-net-audit-smoke.reml](../../../../examples/runtime_smoke/std-canonical-net-audit-smoke.reml)
- fixed pipeline の source は representative 本体で確認する
- event payload の正本は runtime helper test が読むこの fixture に寄せる

`timestamp` や `audit_id` は runtime 生成値なので oracle には含めない。ここでは次の current truth だけを固定する。

HTTP cluster の owner は `runtime/front oracle -> source representative -> audit owner -> practical owner -> fixed pipeline owner` の順で読む。current README は runtime/front oracle の正本であり、source owner / practical owner / fixed pipeline owner の選び方は [std-net-basics.md](../../../../../docs/guides/runtime/std-net-basics.md) と [tests/examples/practical/std_net/README.md](../../../../examples/practical/std_net/README.md) を参照する。

- `event.kind`
- `event.domain`
- `capability`
- HTTP request/response:
  `net.url`, `net.method`, `net.status`, `net.request_bytes`, `net.response_bytes`, `net.elapsed_ms`
- UDP send:
  `net.peer`, `net.request_bytes`, `net.elapsed_ms`
- UDP receive:
  `net.peer`, `net.response_bytes`, `net.elapsed_ms`
- TCP lifecycle result:
  `tcp-accept-success.result.json`, `tcp-close-success.result.json`, `tcp-listener-close-success.result.json`
- HTTP response result:
  `http-get-success.result.json`
- HTTP header result:
  `http-header-success.result.json`
- HTTP post result:
  `http-post-success.result.json`
- HTTP response headers result:
  `http-response-headers-success.result.json`
- HTTP owner matrix で runtime/front oracle が担う範囲:
  GET success / request header policy / POST body / response success decode
- URL round-trip result:
  `url-parse-build-roundtrip-success.result.json`, `url-build-parse-roundtrip-success.result.json`
- URL text result:
  `url-to-text-success.result.json`

`net.audit.missing_metadata` を起こす failure path はまだここへ入れない。failure current oracle は [tests/expected/runtime_smoke/net/failure/current/](../failure/current) に分離して持つ。
