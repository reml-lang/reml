# G6 token input judgment

現在の対応範囲は仕様・API 参照資料を優先します。

判定日: 2026-08-29

判定: `pass`

## 根拠

- textとtokensが一つのcanonical evaluator、budget、callback、checkpoint規則を共有する。
- token kind/lexeme/span primitiveと`run_tokens`が公開Reml sourceからMIR/native AOTまで接続された。
- token位置と診断が元source UTF-8 byte offsetへ戻る。
- input kind mismatchはexecution開始前にstable diagnosticで拒否される。
- direct text/token expression fixtureのmandatory engine差分がゼロである。
- native lexeme ownershipは内容oracle付きABI testを通る。

## 制限

- `bytes`はinput kindだけを予約し、実行primitiveはG10までunsupportedである。
- typed lexer builder、公開`Token`値、streaming token feederは未実装である。
- structured multi-error recoveryはG7の判定対象である。

上記は後続gateへ明示的に残し、G6の実装済み範囲としてavailabilityを過大表示しない。
