# `conductor` から型付き実行計画への移行ガイド

`conductor` 宣言は廃止されました。既存ソースを移行するには、各段を通常の関数にし、`std.concurrency.plan` で `ExecutionGraph<I, O>` を構築します。グラフを使う理由と設計の考え方は[Remlプログラミング V13](../../books/programming/volumes/V13-dsl-extension.md)で学べます。

## 1. 最小の逐次グラフ

```reml
fn source() -> int = 40
fn add_two(value: int) -> int = value + 2

@dsl_export(name: "pipeline")
pub fn pipeline() -> ExecutionGraph<(), int> =
  std.concurrency.plan.then_step(
    std.concurrency.plan.flow(source),
    add_two,
  )
```

小さな処理は通常の関数合成のままにし、実行順、検証、資源制約、cancel、監査が必要な境界だけを graph にします。`ExecutionPlan` は実行設定であり、graph 本体ではありません。

## 2. 動的 builder

```reml
fn graph() -> Result<ExecutionGraph<(), int>, ExecutionGraphDefinitionError> = {
  let (builder, _) = std.concurrency.plan.builder.create()
  let (builder, source_node, source_output) =
    try std.concurrency.plan.builder.add_source(builder, source)
  let (builder, sink_node, sink_input, sink_output) =
    try std.concurrency.plan.builder.add_step(builder, add_two)
  let builder =
    try std.concurrency.plan.builder.connect(builder, source_output, sink_input)
  let builder =
    try std.concurrency.plan.builder.order_before(builder, source_node, sink_node)
  std.concurrency.plan.builder.finish(builder, sink_output)
}
```

port と node handle は graph identity と generation を持ちます。foreign/stale handle、型・方向の不一致、未接続入力、fan-in/out、data/order 混合循環、不正 capacity は `finish` までに拒否されます。未検証 builder を executor へ渡すことはできません。

## 3. 実行設定と実行

```reml
fn options() -> PlanRunOptions = {
  execution: {
    strategy: ExecutionStrategy.Serial,
    error: ErrorPropagationPolicy.FailFast,
    scheduling: SchedulingPolicy.Auto,
    backpressure: BackpressurePolicy.Block,
  },
  resources: std.concurrency.resource.resource_limit_set.new(None, None),
}

fn main() -> int =
  match std.concurrency.plan.run(pipeline(), (), options()) with
  | Ok(value) -> value
  | Err(_) -> 1
```

現行の公開実行 engine は MIR interpreter の決定的逐次実行です。各 node は一回だけ評価され、失敗・cancel のいずれでも開始済み資源を逆トポロジカル順に解放します。未対応 engine は効果発生前に `execution.engine.unsupported` を返します。

## 4. DSL 公開と埋め込み

グラフをDSLの入口にする場合は、関数に `pub` と `@dsl_export` を付けます。`reml.toml` の `dsl.<name>.entry` と `exports` に入口を指定し、`reml check` で宣言とマニフェストを照合します。

旧 `with_embedded` を使っていた場合は、埋め込みの範囲とソース位置の対応を `embedded_dsl` 側で指定します。グラフを組み立てる処理からは、埋め込みの解析結果を通常の型付き値として受け取ります。 [DSLの公開条件と埋め込み](../../../spec/boundaries/dsl.md)

## 5. 旧要素の対応表

| 旧要素 | 現行の書き方 |
| --- | --- |
| `conductor name { ... }` | `fn name() -> ExecutionGraph<I, O>` |
| node 宣言 | `flow` / `builder.add_source` / `builder.add_step` |
| `channels` / `~>` | typed port と `builder.connect` |
| `depends_on` | `builder.order_before` |
| `with_capabilities` | callable の潜在効果 + `@dsl_export(requires_capabilities: ...)` |
| `with_execution_plan` | `PlanRunOptions.execution` |
| `with_resource_limits` | `PlanRunOptions.resources` |
| `execution` section | 通常の `std.concurrency.plan.run` 呼出し |
| `monitoring` section | `std.system.inspect` / audit を通常関数から明示呼出し |
| 暗黙 DSL export | `@dsl_export` + `pub` |

## 6. 移行診断

profile 2 の移行期間に提供した `reml_conductor_migrate` は、profile 3 への切替時に削除済みです。現行 compiler は旧宣言を `language.conductor.retired` で拒否し、initializer、専用 tail、execution/monitoring section、曖昧な root/output、fan-out、cycle、型不一致、未知 port、未解決 callable を含む入力を推測変換しません。診断位置と上表を使って通常関数へ手動移行してください。

formatter は移行を行いません。すべての profile は旧構文を `language.conductor.retired` で拒否し、暗黙に legacy profile へフォールバックしません。

## 7. 運用チェックリスト

- graph の入出力型と公開 entry を明示した。
- node callable の潜在効果と Capability requirement を確認した。
- resource limit と実行設定を `PlanRunOptions` に分離した。
- builder のすべての `Result` を処理し、`finish` 済み graph だけを実行した。
- failure / cancel / cleanup と、未対応 engine の先行拒否を試験した。
- `@dsl_export` writer、LSP、Graphviz、ABI が `reml.execution-graph/1` を使うことを確認した。

契約は[型付き実行グラフ](../../../libraries/std/language-api-context.md#b8-型付き実行グラフ) と [`std.concurrency`](../../../libraries/std/concurrency/reference.md) を参照してください。 [実行例](../../../tests/examples/runtime_smoke/typed-execution-graph.reml) [builderの例](../../../tests/examples/runtime_smoke/typed-execution-graph-builder.reml)
