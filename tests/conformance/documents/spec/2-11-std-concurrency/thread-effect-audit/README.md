# std.concurrency Thread effect audit

`libraries/std/concurrency/reference.md` の `Thread` effect surface を固定パイプラインで確認する監査サンプル群です。

## Current truth

- サンプルの import は canonical な `std.*` 系として `use std.errors` を使います。
- 現行 parser の effect 宣言は単純識別子を要求するため、effect 名は `std.concurrency.Thread` ではなく `Thread` として宣言します。
- 正準 operation 名は `spawn` / `yield` / `join` です。`spawn_fiber` / `yield_fiber` / `join_fiber` は互換 witness として `fixed-pipeline-success/compat/` に残します。
- `Thread` は `Experimental` stage の effect として扱い、frontend 段では `--experimental-effects` を必須とします。

## Fixed pipeline success

- `thread_canonical_keyword_names.reml`: 正準 operation 名 `spawn` / `yield` / `join` が parser/frontend で受理されることを確認します。
- `thread_yield_handler_fixed.reml`: handler が `yield` を捕捉し、固定値で再開します。
- `thread_yield_runtime_fallback.reml`: handler なしの `perform Thread.yield(())` が runtime fallback へ到達するか確認します。
- `thread_spawn_join_runtime_fallback.reml`: handler なしの `spawn -> join` が runtime fiber scheduler で完走するか確認します。
- `thread_std_concurrency_alias_runtime_fallback.reml`: `perform std.concurrency.Thread.yield(())` が runtime fallback へ到達するか確認します。

## Runtime panic

- `thread_double_join_failure.reml`: `Fiber<T>` の single-consume 契約を確認します。
- `thread_tls_disabled_failure.reml`: `REML_FIBER_TLS_DISABLED=1` 時に `effects.contract.stage_mismatch` を報告し、runtime failure として停止します。

## Semantic follow-up

- `thread_spawn_join_handler_nested_current.reml`: handler で `spawn` / `join` を両方捕捉した場合、現在は `exit=127` で完走します。この戻り値意味論を正本化するか、別の dedicated diagnostic にするかは別フェーズで扱います。

## Compatibility witnesses

- `fixed-pipeline-success/compat/thread_yield_fiber_handler_fixed.reml`
- `fixed-pipeline-success/compat/thread_yield_fiber_runtime_fallback.reml`
- `fixed-pipeline-success/compat/thread_spawn_join_fiber_runtime_fallback.reml`

## Known gaps

- source-level handler で `spawn` と `join` を同時に捕捉する nested resume representative は固定値合成として完走しますが、この意味論はまだ仕様正本として固定していません。
