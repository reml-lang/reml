# 標準 API 差分解消サンプル（計画用）

標準 API の仕様と実装の差を確認するための `.reml` サンプルを置きます。

- ルート: `tests/examples/spec-gap-closure/core/`
- モジュール別: `tests/examples/spec-gap-closure/core/<module>/`
- 命名規則:
  - 成功系: `<module>-sNN-<role>.reml`
  - 失敗系: `<module>-fNN-<role>.reml`

役割:

- `tests/examples/spec-gap-closure/core/` は canonical sample スイートです。
- `sNN` / `fNN` は成功系 / 失敗系の違いであり、互換 alias fixture ではありません。
- ただし `prelude/` 配下は `Prelude` から `Prelude` への移行契約を固定する historical/contract sample として扱い、旧 import path を意図的に残します。
- `numeric/` 配下も `std.math` から `std.math` への移行契約を固定する historical/contract sample として扱い、旧 import path を意図的に残します。
- `std.interop.c` / `std.interop.c.raw` の旧 import path fixture は deprecated alias suite へ移送済みであり、このディレクトリには置きません。
