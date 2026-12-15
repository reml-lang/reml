#!/usr/bin/env bash
set -euo pipefail

reml_bin="${1:-tools/reml/target/debug/reml}"
if [[ ! -x "${reml_bin}" ]]; then
  echo "public reml binary is not executable: ${reml_bin}" >&2
  exit 1
fi

fixture_root="$(mktemp -d /tmp/reml-current-guide.XXXXXX)"
trap 'rm -rf "${fixture_root}"' EXIT

"${reml_bin}" --help >/dev/null
"${reml_bin}" --version >/dev/null
"${reml_bin}" commands inspect --output json >/dev/null
"${reml_bin}" completion bash >/dev/null
"${reml_bin}" engine inspect --output json >/dev/null
"${reml_bin}" run --engine mir -c 'fn main() -> Int { 0 }' >/dev/null
"${reml_bin}" new "${fixture_root}/demo" --template minimal --dry-run --output json >/dev/null
"${reml_bin}" target validate tests/examples/schema/target-profile.json --output json >/dev/null
"${reml_bin}" architecture check \
  --policy tests/examples/spec-gap-closure/program-design/positive/architecture-policy.json \
  --output json \
  tests/examples/spec-gap-closure/program-design/positive >/dev/null
"${reml_bin}" measure \
  --scenario current-guide-smoke \
  --warmup 0 \
  --samples 1 \
  --expect-exit 0 \
  -- --engine mir docs/books/programming/examples/V15/runnable/profile_decision.reml >/dev/null
"${reml_bin}" release verify \
  tests/examples/schema/promotion-positive.json \
  --now-epoch-seconds 100 \
  --output json >/dev/null

echo "public reml current guide smoke: 11 passed, 0 failed"
