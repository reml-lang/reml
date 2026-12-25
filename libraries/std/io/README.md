# std.io のストリーム入出力

バッファ、読み書き、テキスト変換はライブラリに置く。[ホスト実装](../../../runtime/hosts/io/src/)は権限確認、ファイル操作、監視とスコープ終了時の後始末を担当する。

[利用者向けの契約](reference.md) · [宣言](api/) · [生成した契約](../../../compiler/contracts/data/stdlib/v3/families/io.json) · [実装](src/) · [ABI](../../../runtime/src/stdlib/io/abi.rs) · [例](../../../tests/examples/practical/std_io/) · [型検査](../../../compiler/frontend/tests/typeck_p30_ordinary_io_forwarders.rs) · [適合例と期待値](tests/)

[生成と検査の手順](../README.md)に従い、必要な場合は次の試験を実行する。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test typeck_boundaries typeck_p30_ordinary_io_forwarders::
```
