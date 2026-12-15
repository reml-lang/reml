# 構文解析と IDE の索引

[English](README.md)

[解析の入口](src/analysis.rs)でソースを受け取り、[字句解析](src/lexer/mod.rs)と[構文解析](src/parser/mod.rs)を経て、[構文木](src/parser/ast.rs)と[診断](src/diagnostic/mod.rs)を返します。一括入力と[ストリーム入力](src/streaming/mod.rs)に同じ規則を適用します。[文字と位置の処理](../text-core/README.md)はランタイムと共通です。

IDE は[索引](src/index.rs)を使って、複数の文書から宣言名と位置を検索します。[索引の変換と比較試験](src/parser/index_adapter.rs)で構文木との対応を確認できます。編集中の文書や UTF-16 での位置は [LSP](../../tools/lsp/README.ja.md)、名前の解決と型の検査は[意味解析](../analysis/README.ja.md)が担当します。

## 試験

構文解析全体を試すには最初のコマンドを、索引に絞るには次のコマンドを使います。

```sh
cargo test --locked -p reml_syntax
cargo test --locked -p reml_syntax -- parser::index_adapter
cargo xtask structure-check
```

`structure-check` は通常の依存関係とビルド時の依存関係をたどります。ランタイム本体、インタプリタ、LLVM、意味解析、ツールに直接または間接に依存すると失敗します。
