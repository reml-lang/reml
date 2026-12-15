# Cross-component tests and test data

[日本語](README.ja.md)

Keep tests that span implementations or execution modes here. Individual language rules have [specification examples](../spec/README.md#language-conformance-examples), and API-specific tests live with [each library](../libraries/README.md). To try Reml, start with the [user examples](../docs/examples/README.md).

| Topic | Starting points |
| --- | --- |
| Language rules | [Basic examples](conformance/core.md), [rule matrix](conformance/matrix.md), [examples extracted from documentation](conformance/documents/README.md) |
| Engine parity | [Comparison method](parity/README.md), [failure propagation criteria](parity/propagation.json), [expected results by area](../spec/README.md#language-conformance-examples) |
| Backward compatibility | [Legacy notation and syntax tests](compatibility/README.md) |
| Integration and distribution | [Integration tests](integration/README.md), [distribution tests](distribution/README.md), [test inputs](examples/README.md), [suite selection](examples/suites.json), [expected results catalog](expected/catalog.json) |
| Scenarios spanning features | [Scenarios](scenarios/), [runner](reml_e2e/), [external command checks](e2e/) |
| Performance | [Measurement guide](../docs/guides/tooling/benchmarks.md), [benchmarks](benchmarks/Cargo.toml) |
| Reproducing earlier observations | [Self-hosting test inputs](reliability/self-host/cases.json) |

## After changing an example in the documentation

From the repository root, check the examples against the manifest, expected results, and references.

```sh
node dev/scripts/examples_audit/docs_examples.mjs --check
node dev/scripts/examples_audit/audit.mjs --check
```

To update the manifest, rerun the first command without `--check` and review the diff. When several chapters share code, record the legacy ID and the source in the [shared example mapping](conformance/documents/shared.json).
