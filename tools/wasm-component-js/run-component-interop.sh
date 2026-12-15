#!/usr/bin/env bash
set -u

script_dir=$(cd "$(dirname "$0")" && pwd)
repository_root=$(cd "$script_dir/../.." && pwd)
runner="$repository_root/tools/reml/target/debug/reml"
jco="$script_dir/node_modules/.bin/jco"
source="$repository_root/tests/examples/wasm/component_scalar_library.reml"
component_dir=$(mktemp -d /tmp/reml-component-interop.XXXXXX)
transpile_dir=$(mktemp -d /tmp/reml-component-js.XXXXXX)

cleanup() {
  rm -rf "$component_dir" "$transpile_dir"
}
trap cleanup EXIT

if [ ! -x "$runner" ]; then
  echo "execution.wasm.runner_unavailable: build tools/reml --bin reml first" >&2
  exit 2
fi
if [ ! -x "$jco" ]; then
  echo "execution.component.js_host_unavailable: run npm ci in tools/wasm-component-js" >&2
  exit 2
fi

"$runner" run --engine aot --target wasm32-wasip2 --entry reactor \
  --keep-artifacts "$component_dir" --outcome "$component_dir/outcome.json" "$source"
status=$?
if [ "$status" -ne 7 ]; then
  echo "execution.component.build_failed: expected status 7, found $status" >&2
  exit 1
fi

"$jco" transpile "$component_dir/module.component.wasm" \
  --name reml-component --out-dir "$transpile_dir" --quiet
node "$script_dir/run-interop.mjs" "$transpile_dir/reml-component.js"
