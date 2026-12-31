# compiler/pattern-table

`match` の正規表現パターンを、コンパイル時に状態遷移の表へ変換します。型検査は不正なパターンの診断に、LLVM・Cranelift・QBE は実行ファイルに置く定数に、MIR インタプリタは照合に、同じ変換を使います。

- [方言](src/dialect.rs) — [正規表現パターンの規則](../../spec/values/patterns.md#正規表現パターン)に合わせて `regex-syntax` の構文木を直します。
- [変換と表の形](src/lib.rs) — `regex-automata` で作った決定性オートマトンを、バイトの分類と16ビットの遷移に詰めます。

実行時に表を読む関数は、[ネイティブ](../../runtime/native/src/pattern_table.c)と [WebAssembly](../../runtime/wasm/portable_core.c) のランタイムにあります。表の形を変えるときは、この2つと `is_match` を一緒に直します。

`std.text.regex` は別の実装で、この表を使いません。

```bash
cargo test --locked -p reml_pattern_table
```
