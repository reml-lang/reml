# std.gpu の GPU 計算

デバイスの列挙、バッファの転送、計算の送信と待機を扱う。macOS arm64 の Metal を使う。

[利用者向けの契約](reference.md) · [宣言](api/values.rs) · [生成した契約](../../../compiler/contracts/data/stdlib/v3/families/gpu.json) · [権限と所有権](src/mod.rs) · [転送と計算](src/compute.rs) · [Metal](src/metal.rs) · [例](../../../docs/examples/numerics/gpu_affine/README.md)

まず、機器を使わずに型と権限、送信と解放の順序を確かめる。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test typeck_portable typeck_std_gpu::
cargo test --locked --manifest-path runtime/Cargo.toml --lib std_gpu::
```

Metal デバイスのある macOS arm64 では、実機の試験も動かす。

```sh
cargo test --locked --manifest-path runtime/Cargo.toml --lib std_gpu:: -- --ignored
cargo test --locked --manifest-path tools/reml/Cargo.toml --test std_gpu -- --ignored
```
