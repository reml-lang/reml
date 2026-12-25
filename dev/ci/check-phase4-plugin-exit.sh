#!/usr/bin/env bash
# CI とローカルでプラグインの契約を同じ単位で検査する。
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

bash dev/ci/check-plugin-policy.sh
bash dev/ci/check-plugin-error-codes.sh

# 配布・監査の共通規則と、利用側の公開契約を照合する。
rg -Fq 'plugin.install.bundle_rejected' libraries/plugins/extension-plugin-runtime.md
rg -Fq 'plugin.signature.policy_violation' libraries/plugins/core-parse/reference.md
rg -Fq 'reml plugin install' tools/reml/reference/package-manager-cli.md
rg -Fq 'runtime_artifacts[]' tools/reml/reference/registry-distribution.md

bash -n dev/ci/ci-validate-audit.sh
bash -n dev/ci/ci-detect-regression.sh
python3 -m py_compile dev/ci/verify-audit-metadata.py
bash dev/ci/ci-detect-regression.sh --help >/dev/null
rg -q 'plugin\.resolve\.source|plugin\.resolve\.legacy_format|plugin\.failure_class' \
  dev/ci/ci-validate-audit.sh dev/ci/verify-audit-metadata.py

# 配布経路別の検査は各テストターゲットに含まれる。失敗しても他の結果を残す。
status=0
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test command_line plugin_cli_contract:: || status=1
cargo test --locked --manifest-path runtime/Cargo.toml --no-fail-fast \
  --test plugin_action_contract --test plugin_loader --test plugin_manager --test audit_capability || status=1
cargo test --locked --manifest-path runtime/Cargo.toml --lib audit::tests::plugin_ || status=1
cargo test --locked --manifest-path runtime/Cargo.toml --features wasm_plugin_host --test plugin_wasm_bridge || status=1
cargo test --locked --manifest-path compiler/backend/llvm/Cargo.toml --test plugin_metadata_passthrough || status=1
exit "$status"
