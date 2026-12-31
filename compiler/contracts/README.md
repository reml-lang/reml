# compiler/contracts

処理系の複数の層が読み書きする形式と生成用のマニフェストを管理する Rust クレートです。[MIR のデータ型と検査](../mir/src/lib.rs)は `reml_mir` が提供します。

[契約の正本・生成方向と利用側](ownership.md)で、各定義の担当と維持する互換性を確認できます。共有する固定データは `data/`、公開モジュールは `src/lib.rs` から参照できます。契約のデータ型と検査は各公開モジュールで定義します。

標準 API を変更するときは[保守の手順](../../libraries/std/maintenance.md)と[宣言と生成物](../../libraries/std/README.ja.md#宣言と生成物)を確認します。旧証明属性の撤去後も構築・更新・デコード・FFI で値の条件を保つ理由は、[検査済みの型の設計判断](../../spec/values/decisions/rationale.md)と[属性の契約](../../spec/compile-time/attributes.md)を参照してください。

```bash
cargo test --manifest-path compiler/contracts/Cargo.toml
cargo clippy --manifest-path compiler/contracts/Cargo.toml --all-targets -- -D warnings
```
