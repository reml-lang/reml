# G4 Schema・Migration portable slice 証拠

記録日: `2026-08-25 JST`

正準型はADR-0001に従い`MigrationPlan<T>`とした。MIR engineには、現在公開されている最小sliceとして次を実装した。

- `Schema.schema(name, configure)`: 非空名のbuilderを作り、configure callbackが`Unit`を返すことを検証して`Schema`を返す。
- `Migration.validate_migration(old, new)`: schema名一致時に`MigrationPlan<Schema>`を返し、不一致時に`migration.schema.name_mismatch`を持つ構造化`MigrationError`を返す。

field builder操作や任意`T`のruntime migration実行は、この最小sliceに含めない。型表面のgeneric契約と、現在実行できる`Schema` planner sliceを区別する。

検証:

```console
cargo test --manifest-path compiler/interpreter/Cargo.toml rndpech_
cargo run --manifest-path tools/reml/Cargo.toml --bin reml -- run --engine mir docs/books/programming/examples/V11/check/schema_migration_surface.reml
```

公開CLI fixtureは成功した。
