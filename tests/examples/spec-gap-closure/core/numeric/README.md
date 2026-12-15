# std.math contract samples

このディレクトリは `std.math -> std.math` 移行に伴う数値 API 契約の差分を固定する historical/contract sample です。

- `sNN`: 旧 Numeric surface の成功系 contract 確認
- `fNN`: 既知失敗や contract violation の固定

運用ルール:

- `std.math` import は意図的残置であり、canonical sample への追随対象としては扱わない
- `spec` / `docs/guides` から新規に一般代表例として参照する場合は、`std.math` を使う canonical sample を優先する
- alias 縮退の判断では、deprecated alias fixture ではなく historical/contract sample として扱う
