# RIECH-D003 grant・capture・Component・promotion scope

現在の対応範囲は仕様・API 参照資料を優先します。

判定日時: `2026-08-26 14:02 JST`  
判定: `accepted`

## 1. effective grant

WASIの正準式を`actual imports ⊆ declared capabilities ⊆ effective grants`とする。effective grantはcapability IDだけでなく、preopen guest path、environment key allowlist、stdio direction、clock/random policy、resource ceilingを持つversioned profileである。

digestはkey順序、path separator、重複除去を正規化したJSON bytesからSHA-256で計算する。host path、生environment value、secretをdigest inputへ入れない。

## 2. output capture

- native AOT/JITの既定はstdout/stderr各1 MiB。
- limit到達後もpipeをdrainし、childを出力blockで停止させない。
- 初回policyは`truncate-and-report`とし、program終了状態をoutput limitだけで書き換えない。
- outcomeはstreamごとに`limit_bytes`、`captured_bytes`、`discarded_bytes`、`complete`を持つ。
- exact outputが必須のtestは`complete=true`をassertする。

## 3. Component next slice

G6では新しい任意WIT generatorやresource own/borrowを実装しない。既存aggregate laneをfresh public evidenceへ接続し、実装と教材の証拠差を先に閉じる。source-level resource lifecycleはG6後のseparate reopen候補としてdeferする。

## 4. promotion verifier

G7はlocal read-only verifierを実装する。対象はartifact/profile/evidence digest照合、必須gate集約、`unknown`停止、`not_applicable`理由、waiver範囲/期限である。sign、publish、deploy、activate、rollbackの外部操作は行わない。
