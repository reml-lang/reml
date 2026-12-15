# Embedded DSL current oracle

このディレクトリには、2026-03-29 時点で current 実装から再現できる Embedded DSL oracle だけを置く。

- direct metadata:
  `dsl.id`, `dsl.graph.*`, `dsl.embedding.*`
- parent-linked metadata:
  `dsl.parent_id`, `dsl.graph.*`
- frontend summary:
  `summary.dsl_embeddings[*].parent_id`, `root_id`, `path`, `depth`, `edges`, `has_lsp`

`markdown_reml_error.reml` 自体は frontend success sample のままであり、failure metadata の正本は runtime unit test である。ここに置く `markdown_reml_error.diagnostic.json` は、その runtime oracle の shape を説明するための current snapshot として読む。
