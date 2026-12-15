# 現在の状況

[English](status.md)

Reml の言語と API は開発中です。[はじめる](getting-started.ja.md)ではソースからビルドする方法を説明しています。以下は macOS arm64 で確認した `reml` 0.1.0 の情報です。 この開発版では Linux での動作は未検証です。

## 実行エンジン

| 方式 | 動作 | 必要なもの |
| --- | --- | --- |
| `mir` | 型付き中間表現を解釈して実行 | フロントエンドと CLI |
| `aot` | ネイティブコードに事前コンパイル | 上記に加え、両ランタイムと LLVM バックエンド |
| `llvm_jit` | 実行時にコンパイル | [ORC JIT 対応ビルド](../guides/tooling/macos-development-setup.md#5-ビルドと実行を確認する)と実行時の `--capability jit` |

使えるエンジンとコマンドは、インストールした版で確認できます。

```sh
reml engine inspect --output json
reml commands inspect --output json
```

## コマンドと制約

`run`、`lsp`、`engine inspect`、`commands inspect` は安定版です。`new`、`add`、`build`、`fmt`、`check`、`test` は実験段階にあり、使い方が変わることがあります。

- 効果操作の実行には `--experimental-effects` を指定します。
- `mir` は `async` と `await` に対応していません。

詳細は [CLI ガイド](../guides/tooling/reml-cli-current.ja.md)と[実行モード](../../compiler/execution/reference/execution-modes.md)を参照してください。

## ライセンス

Reml が提供する処理系、文書、書籍、作例、C ライブラリは [MIT](../../LICENSE-MIT) または [Apache-2.0](../../LICENSE-APACHE) のどちらかを選んで利用できます。[適用範囲](../../LICENSE)と[第三者の表示](../THIRD_PARTY_NOTICES.md)を確認してください。
