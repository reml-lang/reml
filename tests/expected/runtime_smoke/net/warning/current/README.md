# `std.net` warning current oracle

このディレクトリには、2026-03-29 時点で current 実装から再現できる
`net.audit.missing_metadata` warning の oracle を置く。

- owner:
  `runtime/src/lib.rs` の `net_bridge_*warning*` runtime test
- current scope:
  - HTTP request metadata 欠落
  - UDP send metadata 欠落

`null` は warning 条件ではなく、キー自体が存在しない場合だけ warning を返す。
