# constraint_graph サンプル

- `simple_chain.reml` は `sum_pair`/`triple_product` の算術チェーンで構成され、TypeChecker の `ConstraintGraph` が最小例として観測できる。
- テレメトリ生成手順:
  ```bash
  cargo run --manifest-path compiler/frontend/Cargo.toml \
    -- --emit-telemetry constraint_graph=libraries/std/diagnostics/tests/examples/output/simple_chain-constraint_graph.json \
    libraries/std/diagnostics/tests/examples/constraint_graph/simple_chain.reml
  ```
- DOT/SVG 変換手順:
  ```bash
  cargo run --manifest-path dev/telemetry/Cargo.toml -- \
    --dot-out libraries/std/diagnostics/tests/examples/output/simple_chain.dot \
    --svg-out libraries/std/diagnostics/tests/examples/output/simple_chain.svg \
    --graph-name SimpleChain \
    libraries/std/diagnostics/tests/examples/output/simple_chain-constraint_graph.json
  ```
- `libraries/std/diagnostics/tests/examples/output/` には上記手順で作成した `*.json`/`*.dot`/`*.svg` を保管し、`docs/spec/3-6-core-diagnostics-audit.md` や各ガイドの図版差し替え時に再利用する。
