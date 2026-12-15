# RPPETH-G5 CST public MIR evidence

判定日時: `2026-08-25 21:43 JST`

## 通常MIR route

`std.parse.cst.run_with_cst`を通常MIRへ追加した。成功時は通常`ParseResult`のvalueを`CstOutput { ast, cst }`へ包み、CSTは所有されたsource slice、span、root kind、children/trivia欄、`retention_level=source-slice-lossless`を保持する。

同じMIR sliceで`std.text.pretty.cst_printer`、`cst_doc`、`render`を接続した。source-slice-lossless CSTのrenderは消費済みsource sliceをbyte-for-byte返す。これはruntimeのtoken/trivia treeと同じ内部構造を装うものではなく、通常MIR向けの明示した保持levelである。

## 公開semantic oracle

| fixture | result |
| --- | --- |
| `tests/examples/practical/std_parse/cst_lossless.reml` | check 0 / MIR run 0 |
| `tests/examples/runtime_smoke/std-canonical-parse-run-with-cst-smoke.reml` | check 0 / MIR run 0、rendered sourceをstdoutへ出力 |
| `docs/books/programming/examples/V12/probes/cst_roundtrip.reml` | AST `42`、保持level、`"42 \n"`のbyte-for-byte renderを検査してexit 0 |
| `docs/books/programming/examples/V12/probes/cst_recovery_roundtrip.reml` | insert Recovery後もrecovered、AST fallback、消費slice`"x;"`のrenderを検査してexit 0 |

runtime ABIの`std_parse_run_with_cst_abi_repro` 2件は通常runとの差とAST/CST二fieldを引き続き固定する。fixed generated routeのclose candidateは再開せず、通常MIRとは別stageで保持する。

## ownership監査

- 通常MIRのCSTは`MirValue::Record`に所有され、外部handle、stale handle、double disposeを持たない。
- runtime FFIはCST nodeをprocess-global handle mapへ格納し、pretty bridgeがcloneして読む。
- 現行canonical APIにはCST handle release/disposeがなく、mapからremoveする公開lifecycleがない。
- `run_with_cst_shared`を通常MIRへ接続しても文字列は既にMIR所有値であり、shared buffer lifetimeの意味を証明できない。

従ってregular `run_with_cst`だけをsupportedへ昇格し、shared routeとFFI handle disposalはownership API、generation/stale検出、idempotent releaseが設計されるまでdeferする。

