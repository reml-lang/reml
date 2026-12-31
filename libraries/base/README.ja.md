# 土台のライブラリ

[English](README.md)

`base` は、標準ライブラリの三層のうち、一番下の層です。`std` を書くのに要るものを置き、使う C のライブラリは標準の C ライブラリだけです。層の規則は[標準ライブラリの層](../std/layers.md)にあります。

| モジュール | 内容 |
| --- | --- |
| [`base.builtin`](builtin/reference.md) | `Option`、`Result`、`List`、`Map`、`Iter`、`Buffer`、`Slot` の基本操作 |
| [`base.intrinsics`](intrinsics/reference.md) | C のポインタの読み書き、移動、アトミック操作、値を C に預ける操作、桁あふれの扱いを選ぶ整数演算、ビット操作、数値型の検査付き変換 |
| [`base.runtime`](runtime/reference.md) | コンパイラと標準ライブラリの実装だけが使う操作。利用者のプログラムからは導入できない |
