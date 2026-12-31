# `base.runtime`

`base.runtime` は、コンパイラが生成する呼び出しと、標準ライブラリの実装だけが使う操作の名前です。利用者のプログラムからは導入できません。`use base.runtime` は `language.module.item_unresolved` で拒否します。

| 名前 | 用途 | 実装 |
| --- | --- | --- |
| `base.runtime.async` | `async`、`spawn`、`std.concurrency.task` の土台。待機、時間切れ、取り消しトークン、タスクの範囲 | [`runtime/src/runtime`](../../../runtime/src/runtime/) |
| `base.runtime.generator` | `for` と生成器を `Iter` につなぐ | [`runtime/src/prelude`](../../../runtime/src/prelude/) |
| `base.runtime.testing` | 検査の失敗の報告 | [`runtime/src/testing.rs`](../../../runtime/src/testing.rs) |

次の処理は Reml の名前を持たず、生成したコードが C のシンボルを直接呼びます。実装は C と Rust です。

| 処理 | 宣言 |
| --- | --- |
| メモリの確保と解放、参照カウント、パニック、文字列と組み込みの型の処理 | [`reml_runtime.h`](../../../runtime/native/include/reml_runtime.h) |

値の内部表現と、所有権を渡す境界は[標準ライブラリの内部実装](../../std/internal.md)にあります。
