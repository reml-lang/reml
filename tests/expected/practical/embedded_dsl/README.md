# Embedded DSL 期待値 index

[現行の期待値](current/README.md)には、実装で再現できる `dsl.graph.*`、`dsl.parent_id`、`summary.dsl_embeddings[*].has_lsp` を収録する。言語サーバーへの追加の委譲、親子グラフの拡張、実行計画との連携は、再現手順と試験がそろってから期待値に加える。

2026-03-29 時点では、Phase A direct metadata、Phase B parent-linked metadata、Phase C graph + LSP route registration までは `current/` に属する。`markdown_reml_error.reml` 自体は frontend success sample のままであり、failure metadata の正本は runtime unit test である。
