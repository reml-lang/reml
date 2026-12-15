# C 互換の連結リスト

C 側で確保したノードに、Reml から新しい先頭を追加します。ポインタの `Option` で空のリンクを表し、両言語で走査した結果を照合します。

## コード

[main.reml](main.reml) · [c_linked_list.c](c_linked_list.c)

## 実行する

Apple Silicon の macOS で、リポジトリの最上位から実行します。ビルド済みの Reml コンパイラとランタイム、Python 3、Xcode Command Line Tools を使います。

```bash
python3 docs/examples/interop/c_linked_list/verify_c_linked_list.py --stdout
```

[検証スクリプト](verify_c_linked_list.py)は C コードをリンクし、LLVM AOT の実行結果と3ターゲットの LLVM IR を調べます。カスタムビルドのパスは `REML`、`REML_FRONTEND`、`REML_BACKEND`、`REML_RUNTIME_PATH`、`REML_RUST_RUNTIME_PATH` で指定できます。

## 出力

[expected.stdout](expected.stdout)

[C 連携の標準ライブラリ仕様](../../../../libraries/std/interop/reference.md)
