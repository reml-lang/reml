# `std.net` failure current oracle

このディレクトリには、2026-03-29 時点で current 実装から再現できる `std.net` failure contract の oracle を置く。

- representative owner:
  `runtime/src/lib.rs` の `net_bridge_*` runtime test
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
  - `Http.send` connect refused
  - `Http.send` invalid response (missing terminator)
  - `Http.send` invalid response (invalid status line)
  - `Http.send` invalid response (malformed header)
  - `Http.send` invalid response (duplicate header)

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
