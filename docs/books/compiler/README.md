# Reml コンパイラ・ソースコード完全解説

RemlのRust実装をソースから実行系まで追う18巻の原稿です。[合本](book.md)は生成物であり、編集するのは以下の巻別原稿だけです。

この移行の入力は2026-08-29のStatic Traits v1版以後に更新された巻別原稿です。旧機能の説明を履歴として残す追補も含みます。現行実装との完全な同期はこの移行で保証しません。刊行版と証拠は元の改稿計画に保持しています。

## 巻別原稿

- [V01 — source to shared mir](volumes/V01-source-to-shared-mir.md)
- [V02 — repository crates contracts build](volumes/V02-repository-crates-contracts-build.md)
- [V03 — source span token lexer](volumes/V03-source-span-token-lexer.md)
- [V04 — parser ast recovery](volumes/V04-parser-ast-recovery.md)
- [V05 — diagnostic output lsp](volumes/V05-diagnostic-output-lsp.md)
- [V06 — type representation constraint inference](volumes/V06-type-representation-constraint-inference.md)
- [V07 — trait effect capability stage typed semantics](volumes/V07-trait-effect-capability-stage-typed-semantics.md)
- [V08 — typed semantics mir lowering wire contract](volumes/V08-typed-semantics-mir-lowering-wire-contract.md)
- [V09 — mir interpreter resource debug state](volumes/V09-mir-interpreter-resource-debug-state.md)
- [V10 — execution orchestration cache aot orc wasm wasi](volumes/V10-execution-orchestration-cache-aot-orc-wasm-wasi.md)
- [V11 — llvm integration type control verification link](volumes/V11-llvm-integration-type-control-verification-link.md)
- [V12 — runtime core embedding capability audit config plugin platform](volumes/V12-runtime-core-embedding-capability-audit-config-plugin-platform.md)
- [V13 — runtime stdlib collections data schema prelude iteration collectors](volumes/V13-runtime-stdlib-collections-data-schema-prelude-iteration-collectors.md)
- [V14 — runtime stdlib text unicode format regex documentation](volumes/V14-runtime-stdlib-text-unicode-format-regex-documentation.md)
- [V15 — runtime stdlib io path time](volumes/V15-runtime-stdlib-io-path-time.md)
- [V16 — runtime stdlib numeric statistics finance](volumes/V16-runtime-stdlib-numeric-statistics-finance.md)
- [V17 — runtime stdlib parse embedded operator plugin ffi](volumes/V17-runtime-stdlib-parse-embedded-operator-plugin-ffi.md)
- [V18 — runtime dsl embedded lsp test dsl](volumes/V18-runtime-dsl-embedded-lsp-test-dsl.md)

## 編集後の確認

```bash
node dev/books/build.mjs compiler --write
node dev/books/check.mjs
```

PDFは `node dev/books/pdf.mjs compiler --output /tmp/reml-compiler.pdf` で一時生成できます。分冊は `--volume V01` のように指定します。
