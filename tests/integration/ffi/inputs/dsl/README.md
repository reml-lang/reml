# FFI DSL サンプル

`std.interop.c` を使って `unsafe` 直呼びと `ffi.wrap` の差分を比較する。

## 構成
- `unsafe_direct_interop.reml`: `std.interop.c` による正準の低レベル呼び出し例
- `wrapped_safe_interop.reml`: `std.interop.c` と `ffi.wrap` による正準の安全化例

## ねらい
- `unsafe` 境界をラッパー側へ集中させる
- `ffi.wrap` の監査メタデータと診断キーを明確にする
- 同じ C 関数を直接呼ぶ場合と wrapper 経由で呼ぶ場合の監査差分を比較する
