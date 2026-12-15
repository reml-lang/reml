# `std.net` failure current oracle

このディレクトリには、2026-03-29 時点で current 実装から再現できる `std.net` failure contract の oracle を置く。

- representative owner:
  `runtime/src/lib.rs` の `net_bridge_*` runtime test
- HTTP cluster の owner は `runtime/front oracle -> source representative -> audit owner -> practical owner -> fixed pipeline owner` の順で読む。failure README は runtime/front oracle の failure 面の正本であり、source-level failure owner は [std-canonical-net-http-response-invalid-smoke.reml](../../../../../examples/runtime_smoke/std-canonical-net-http-response-invalid-smoke.reml) と [std-canonical-net-http-response-header-strict-invalid-smoke.reml](../../../../../examples/runtime_smoke/std-canonical-net-http-response-header-strict-invalid-smoke.reml) が担う。
- current scope:
  - `Url.parse` unsupported scheme
  - `Url.parse` missing authority
  - `Url.parse` invalid host
  - `Url.parse` invalid port
  - `Url.parse` invalid fragment
  - `Url.build` invalid scheme
  - `Url.build` invalid host
  - `Url.build` invalid port
  - `Url.build` invalid path
  - `Url.build` invalid query
  - `Url.build` invalid fragment
  - `Http.request` connect refused
  - `Http.request` invalid response (missing terminator)
  - `Http.request` invalid response (invalid status line)
  - `Http.request` invalid response (malformed header)
  - `Http.request` invalid response (duplicate header)
  - `Tcp.listen` invalid address
  - `Tcp.listen` bind failed
  - `Tcp.accept` invalid listener
  - `Tcp.accept` failed
  - `Tcp.close` invalid stream
  - `TcpListener.close` invalid listener
  - `Udp.bind` invalid address

ここでは error shape の current truth だけを固定する。

HTTP response-side failure の current truth は次の 2 段で読む。

- base failure boundary:
  missing terminator / invalid status line
- strict header failure boundary:
  malformed header / duplicate header

- `diagnostic_key`
- `kind`
- `message`
- `HttpError.cause` の最小 shape

`net.audit.missing_metadata` warning path はまだここへ入れない。
