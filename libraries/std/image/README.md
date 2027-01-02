# std.image の画像の展開

PNG と JPEG を画素の並びに展開する。macOS arm64 の ImageIO を使う。

[利用者向けの契約](reference.md) · [宣言](api/values.rs) · [生成した契約](../../../compiler/contracts/data/stdlib/v3/families/image.json) · [形式、上限、値の受け渡し](src/mod.rs) · [終端と検査値](src/structure.rs) · [ImageIO](src/image_io.rs)

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test typeck_portable typeck_std_image::
cargo test --locked --manifest-path runtime/Cargo.toml --lib std_image::
cargo test --locked --manifest-path tools/reml/Cargo.toml --test std_image
```
