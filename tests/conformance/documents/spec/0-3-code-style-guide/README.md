# 0.3 コードスタイルガイドの検査用fixture

[コードスタイルガイド](../../../../../docs/reference/project/code-style-guide.md)の4つの宣言例を、moduleヘッダを持つ単一ソース単位として保存する。本文のコードブロックをそのまま含み、省略したmoduleの文脈を補う。

| fixture | 確認する内容 | 構文・型検査の期待結果 |
| --- | --- | --- |
| [array_literal.reml](array_literal.reml) | 多次元の配列リテラル、末尾カンマ | 診断0件 |
| [pipe_chain.reml](pipe_chain.reml) | 定義済み関数とパイプの第一引数への挿入 | 診断0件 |
| [match_layout.reml](match_layout.reml) | Bool、Optionの分解、ifとmatchの配置 | 診断0件 |
| [function_bodies.reml](function_bodies.reml) | 式本体、ブロック本体、再帰関数 | 診断0件 |

検査はリポジトリルートで、現在のソースから生成した開発用frontendを使う。

```bash
cargo run --manifest-path compiler/frontend/Cargo.toml --bin reml_frontend -- --output json tests/conformance/documents/spec/0-3-code-style-guide/pipe_chain.reml
```

他の3ファイルにも同じ検査を適用する。これらは宣言例の構文・型検査用であり、main関数を持つ実行例ではない。frontendの成功だけで、実行時の値・性能・全engineへの対応を検証したとは扱わない。実施記録は改稿計画の実行台帳を参照する。
