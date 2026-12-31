# 型付き MIR

[データ型と検査](src/lib.rs)は `reml_mir` が提供します。形式は `frontend-mir/0.8` です。操作の識別子は [標準 API](../../compiler/contracts/ids/src/lib.rs)、効果などの意味情報は [解析の共有型](../analysis/model/src/lib.rs)から読みます。フロントエンド、インタプリタ、LLVM とランタイムを依存先に加えません。

[型付き構文木からの変換](../analysis/src/semantics/mir.rs)が生成した値を、[インタプリタ](../interpreter/src/)と [LLVM の読込み](../backend/llvm/src/integration.rs)が受け取ります。両者で受理条件を変えないよう、参照と型の組合せはこのクレートで検査します。対象の C 整数表現、コレクションのキー、ネイティブ入出力の記述はそれぞれ [c_scalar](src/c_scalar.rs)、[collection_key](src/collection_key.rs)、[native_io](src/native_io.rs) にあります。

```sh
cargo test --locked -p reml_mir
cargo test --locked --manifest-path compiler/interpreter/Cargo.toml --lib
cargo test --locked --manifest-path compiler/backend/llvm/Cargo.toml --lib integration::tests::reader
```

単独試験ではシリアライズの往復に加えて、参照先を欠く借用や要素型の異なる借用を拒否します。形式の版を変えるときは、生成側と読込み側の試験を同じ変更に含めます。
