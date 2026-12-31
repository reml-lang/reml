# `base.builtin`

`base.builtin` は、リテラル、演算子、`for`、`try` などの構文が必要とする型と、その基本操作を置くライブラリです。[層](../../std/layers.md)は `base` で、`std` に依存しません。

型 `Option`、`Result`、`List`、`Map`、`Buffer`、`Slot`、`Iter`、`Box` は `use` なしで使えます。操作はモジュールを導入して呼びます。

```reml
use base.builtin.list as List
use std.collections.list as StdList

fn main() = {
  let xs = List.push_back([3, 1], 2)
  let sorted = StdList.sort_by(xs, (left, right) => left - right)
  println("{List.len(sorted)}")
}
```

## モジュール

| モジュール | 操作 | 契約 |
| --- | --- | --- |
| `base.builtin.option` | `and_then`、`map`、`none`、`ok_or`、`some` | [`Option` と `Result`](../../std/errors/reference.md#22-基本操作) |
| `base.builtin.result` | `and_then`、`err`、`is_err`、`is_ok`、`map`、`map_error`、`ok`、`unwrap_or` | 同上 |
| `base.builtin.iter` | 生成（`empty`、`once`、`range`、`unfold` など）、変換（`map`、`filter`、`take` など）、終端（`fold`、`find`、`collect`、`collect_list`、`collect_map`、`collect_buffer` など） | [`Iter`](../../std/collections/reference.md#2-itert-の性質) |
| `base.builtin.list` | 作成、長さ、取得、追加、削除、変換、探索 | [`List`](../../std/collections/reference.md#12-basebuiltinlist) |
| `base.builtin.map` | 作成、長さ、取得、追加、更新、削除、併合、キーと値の一覧 | [`Map`](../../std/collections/reference.md#14-basebuiltinmap) |
| `base.builtin.buffer`、`base.builtin.slot`、`base.builtin.read_view` | 可変な列、1つの値の格納、読み取り専用のビュー | [`Slot` と `Buffer`](../../std/collections/reference.md#20-slot-と-buffer-の借用更新) |
| `base.builtin.array` | `map` | [固定長配列の変換](../../std/collections/reference.md#22-固定長配列の変換) |

各操作の型と効果は[標準ライブラリの索引](../../../docs/reference/stdlib-api/README.md)で調べられます。

## `std.collections` との境目

並べ替え、分割、集計と、`std` の型を作る収集は `std.collections` にあります。同じ型の操作でも、導入するモジュールが違います。

| 操作 | モジュール |
| --- | --- |
| `sort_by` | `std.collections.list` |
| `chunks`、`windows`、`max_with_key` | `std.collections.iter` |
| `collect_set`、`collect_table` | `std.collections.iter` |
| `max_by_key` | `std.collections.buffer` |
| `Set`、`Table`、`Queue` の操作 | `std.collections.set`、`std.collections.table`、`std.collections.queue` |

`Diagnostic` を組み立てて表示する操作と `ensure` は [`std.errors`](../../std/errors/reference.md) にあります。
