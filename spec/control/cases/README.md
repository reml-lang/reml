# Conformance examples for control flow, ownership, and effects

[日本語](README.ja.md)

The test runner passes each input to the frontend and checks whether it accepts, warns, or rejects the program. It also checks diagnostic codes and runs examples with an expected exit status through `reml`.

```sh
cargo xtask test spec/control
```

Use `cargo xtask test spec/effects` to focus on effect declarations, operations, handlers, and purity. The runner adds `--experimental-effects` for examples that use experimental effect syntax.

## Reading the results

- [Failure and cleanup](try/README.md) checks return values and execution order. In the example with two `defer` statements, the second runs first, giving an exit status of `2 × 10 + 1 = 21`.
- Both buffer examples pass type checking. The runtime detects conflicting updates.
- The checks ignore diagnostic wording and line numbers. See [running conformance tests](../../../tests/conformance/core.md) for comparisons with older inputs.

| Rule | Input | Expected result |
| --- | --- | --- |
| [Bindings and ownership](../bindings-and-ownership.md) | [buffer-generate-and-for](buffer/buffer-generate-and-for.reml) | Accept |
| [Bindings and ownership](../bindings-and-ownership.md) | [buffer-iteration-conflict](buffer/buffer-iteration-conflict.reml) | Accept |
| [Bindings and ownership](../bindings-and-ownership.md) | [bnf-valdecl-let-simple-ok](core/let_binding/bnf-valdecl-let-simple-ok.reml) | Accept |
| [Bindings and ownership](../bindings-and-ownership.md) | [S1-1-B4a-E04-var-reassign](matrix/S1-1-B4a-E04-var-reassign.reml) | Accept |
| [Bindings and ownership](../bindings-and-ownership.md) | [module-var-assign-ok](core/let_binding/module-var-assign-ok.reml) | Accept, exit 5 |
| [Effects and capabilities](../effects.md) | [S1-1-B5-E01-effect-decl-basic](matrix/S1-1-B5-E01-effect-decl-basic.reml) | Accept |
| [Effects and capabilities](../effects.md) | [bnf-handleexpr-missing-with](core/effect_handlers/bnf-handleexpr-missing-with.reml) | Reject with `effects.handler.missing_with` |
| [Effects and capabilities](../effects.md) | [handler-shared-state-ok](core/effect_handlers/handler-shared-state-ok.reml) | Accept, exit value 42 |
| [Effects and capabilities](../effects.md) | [bnf-attr-pure-perform-error](core/effects/bnf-attr-pure-perform-error.reml) | Reject with `effects.purity.violated` |
| [Effects and capabilities](../effects.md) | [effect-limit-ok](core/effects/effect-limit-ok.reml) | Accept, exit value 42 |
| [Effects and capabilities](../effects.md) | [effect-limit-exceeded-error](core/effects/effect-limit-exceeded-error.reml) | Reject with `effects.contract.mismatch` |
| [Failure and cleanup](../failure-and-cleanup.md) | [block-current](try/block-current.reml) | Warn with `migration.try_block.intermediate`, exit 11 |
| [Failure and cleanup](../failure-and-cleanup.md) | [block-expanded](try/block-expanded.reml) | Accept, exit 42 |
| [Failure and cleanup](../failure-and-cleanup.md) | [loop-result](try/loop-result.reml) | Accept, exit 42 |
| [Failure and cleanup](../failure-and-cleanup.md) | [related-check](try/related-check.reml) | Accept |
| [Failure and cleanup](../failure-and-cleanup.md) | [S1-1-C6-E04-block-defer-lifo](matrix/S1-1-C6-E04-block-defer-lifo.reml) | Accept, exit 21 |
| [Asynchronous code and generators](../suspended-computation.md) | [scope-ok](core/async/scope-ok.reml) | Accept, exit 7 |
| [Asynchronous code and generators](../suspended-computation.md) | [try-spawn-err](core/async/try-spawn-err.reml) | Accept, exit 1 |
| [Asynchronous code and generators](../suspended-computation.md) | [spawn-unjoined-ok](core/async/spawn-unjoined-ok.reml) | Accept, exit 0 |
| [Asynchronous code and generators](../suspended-computation.md) | [braceless-ok](core/async/braceless-ok.reml) | Accept, exit 42 |
| [Asynchronous code and generators](../suspended-computation.md) | [race-with-nested-error](core/async/race-with-nested-error.reml) | Reject `parser.syntax.expected_tokens` |
| [Asynchronous code and generators](../suspended-computation.md) | [S1-1-B8-E01-conductor-basic](matrix/S1-1-B8-E01-conductor-basic.reml) | Accept |

## Expected results

Use the [legacy ID mapping](../../../tests/conformance/cases.json) to find inputs by their former test names. The following file records the expected result for each input.

[Machine-readable expectations](expectations.json)
