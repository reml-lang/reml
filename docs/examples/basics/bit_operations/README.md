# ビット演算とべき乗

権限フラグの操作と `**` 演算子。

## この例で分かること

- `u8` のビット演算子 `|`、`&`、`~`、`^`
- べき乗演算子 `**` を整数と浮動小数点数に使う
- `base.intrinsics.checked` のシフトで範囲外を `Err` として受け取る

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
reml run --engine mir docs/examples/basics/bit_operations/main.reml
```

## 出力

[expected.stdout](expected.stdout)

## 関連する文書

- [言語仕様: 式](../../../../spec/values/expressions.md)
- [標準ライブラリ: 数値計算](../../../../libraries/std/math/reference.md)
