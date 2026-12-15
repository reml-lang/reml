# DSL パラダイム参照 DSL

`std.parse.embedded` パラダイムキットの最小利用例をまとめた参照 DSL 群です。Phase 4 の回帰・監査ログの足掛かりとして、最小構成で「どのキットを使うか」を明示します。

## 収録内容

- `mini_ruby/`: `std.parse.embedded.Object` + `std.parse.embedded.Gc` を使う OOP DSL の最小例。
- `mini_erlang/`: `std.parse.embedded.Actor` + `std.parse.embedded.Gc` を使うアクター DSL の最小例。
- `mini_vm/`: `std.parse.embedded.Vm` + `std.parse.embedded.Object` を使う VM DSL の最小例。

## 運用メモ

- `mini_ruby` / `mini_erlang` / `mini_vm` は canonical sample として扱い、`Prelude` のような旧 alias は残さない。
- `.reml` は最小記述を優先し、監査イベントや Stage 条件は `tests/scenarios/phase4-scenario-matrix.csv` に集約します。
- 出力スナップショットは `libraries/std/parse/tests/expected/dsl_paradigm/` に置き、対応表は `libraries/std/parse/tests/expected/dsl_paradigm/README.md` を参照してください。
