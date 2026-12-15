# PH4 incremental CST / red facade judgment

現在の対応範囲は仕様・API 参照資料を優先します。

判定日時: 2026-08-30 12:16 JST

判定: `pass`

authoritative run: `PH4-CLOSE-20260830T121848+0900`

summary SHA-256: `df121618894a165210455245165b24be4134c6feaf2d7625b9440b90a560d261`

contract SHA-256: `2c4dbc39bb5cdb553e7809c71952df0fa10f7175fae3ef677e0ca57da7ff984d`

## 根拠

- incremental mandatory fixture 12 / 12、relative Green v2 fixture 8 / 8
- parse-plan 92 / 92、frontend 229 / 229（legacy 2 ignore）、両crate clippy pass
- arbitrary Unicode / CRLF / recoveryを含むcanonical editとseeded 10,000 editでfull oracle differential 0
- offset-independent relative identityと挿入・削除後のprefix / suffix subtree共有
- representative workload adoption 100%、unknown fallback 0
- p95 / p99 full parse比0.444839 / 0.468315
- 10,000 edit RSS 16,891,904 bytes、最終child strong count 1
- diagnostic / semantic-token / formatter cacheをtreeと同一generationへ原子的にpublish
- frontend LSPの明示opt-in `didChange`接続、invalid UTF-16 range非変更、full parser diagnostic oracle

## Capability判定

PH4のincremental tooling基盤とexperimental LSP routeはpassとする。ただし公開`std.parse.cst`の任意parser plan incremental ABIは未定義なので、public availabilityは`full-reparse-only`を維持する。これはPH4 gateのwaiverではなく、内部tooling capabilityと公開stdlib capabilityを分離した判定である。

P3 profileはPH5も必須であり、本判定だけでP3 passとはしない。

Linux検証、時間依存security closeout、external reviewer sign-offは本判定の入力ではない。
