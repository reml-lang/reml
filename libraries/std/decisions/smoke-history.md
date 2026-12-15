# 標準ライブラリの検証記録と入力の対応

過去の試験で使った入力と、当時の出力名を対応付ける。出力名はローカルの `reports/build-artifacts/stdlib-rebuild-pipeline/` を基準にした相対パスで、レポート自体は Git の管理外にある。結果の適用範囲は各節の参照資料に記した。現在の処理系で同じ結果が得られるかは、表の入力を使って個別に確認する。

## std.collections

[適用範囲と現在の契約](../collections/reference.md)

| 確認項目 | 入力または当時の対象 | 記録された出力名 |
| --- | --- | --- |
| 基本操作 | [canonical.reml](../../../tests/examples/practical/std_collections/first_gate/canonical.reml) | `std-collections-first-gate-smoke` |
| 拡張操作 | [canonical.reml](../../../tests/examples/practical/std_collections/extension_lane/canonical.reml) | `std-collections-extension-lane-smoke` |

## std.db

[適用範囲と現在の契約](../db/reference.md)

| 確認項目 | 入力または当時の対象 | 記録された出力名 |
| --- | --- | --- |
| 変更なし | [std-canonical-db-migration-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-db-migration-smoke.reml) | `20260409-std-db-migration-smoke-summary-report.md` |
| フィールド追加 | [std-canonical-db-migration-added-field-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-db-migration-added-field-smoke.reml) | `20260409-std-db-migration-added-field-smoke-summary-report.md` |
| フィールド削除 | [std-canonical-db-migration-removed-field-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-db-migration-removed-field-smoke.reml) | `20260409-std-db-migration-removed-field-smoke-summary-report.md` |
| 型変更 | [std-canonical-db-migration-changed-field-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-db-migration-changed-field-smoke.reml) | `20260411-std-db-migration-changed-field-smoke-summary-report.md` |
| 移行結果の照合 | [std-canonical-db-migration-verify-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-db-migration-verify-smoke.reml)・[失敗例](../../../tests/examples/runtime_smoke/std-canonical-db-migration-verify-mismatch-smoke.reml) | `20260411-std-db-migration-verify-smoke-summary-report.md` |
| バックアップと復元 | [std-canonical-db-migration-backup-rollback-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-db-migration-backup-rollback-smoke.reml)・[失敗例](../../../tests/examples/runtime_smoke/std-canonical-db-migration-backup-invalid-smoke.reml) | `20260411-std-db-migration-backup-rollback-smoke-summary-report.md` |

## std.encode

[適用範囲と現在の契約](../encode/reference.md)

| 確認項目 | 入力または当時の対象 | 記録された出力名 |
| --- | --- | --- |
| スキーマ構築 | [std-canonical-encode-schema-build-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-encode-schema-build-smoke.reml) | `20260409-std-encode-schema-build-smoke-summary-report.md` |
| フィールド追加の計画 | [std-canonical-encode-schema-plan-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-encode-schema-plan-smoke.reml) | `20260409-std-encode-schema-plan-smoke-summary-report.md` |
| 記述変更の差分 | [std-canonical-encode-schema-diff-description-projection-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-encode-schema-diff-description-projection-smoke.reml) | `20260410-std-encode-schema-diff-changed-attribute-projection-smoke-summary-report.md` |
| 競合する記述変更の適用 | [std-canonical-encode-schema-apply-set-description-conflict-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-encode-schema-apply-set-description-conflict-smoke.reml) | `20260411-std-encode-schema-apply-set-description-conflict-smoke-summary-report.md` |

## std.text

[適用範囲と現在の契約](../text/reference.md)

| 確認項目 | 入力または当時の対象 | 記録された出力名 |
| --- | --- | --- |
| 文字列 | [canonical.reml](../../../tests/examples/practical/std_text/base_text/canonical.reml) | `std-text-base-text-smoke` |
| 整形 | [layout_width_basic.reml](../../../tests/examples/practical/std_text/pretty/layout_width_basic.reml) | `std-text-pretty-smoke` |
| 文書生成 | [basic_generate_ok.reml](../../../tests/examples/practical/std_text_doc/basic_generate_ok.reml) | `std-text-doc-smoke` |
| 正規表現 | [canonical.reml](../../../tests/examples/practical/std_text/regex/canonical.reml) | `std-text-regex-smoke` |
| テンプレート | [canonical.reml](../../../tests/examples/practical/std_text/template/canonical.reml) | `std-text-template-smoke` |

## std.tools

[適用範囲と現在の契約](../tools/reference.md)

| 確認項目 | 入力または当時の対象 | 記録された出力名 |
| --- | --- | --- |
| LSP 診断の符号化 | [std-canonical-tools-lsp-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-tools-lsp-smoke.reml) | `20260409-std-tools-lsp-smoke-summary-report.md` |
| ツール群の確認範囲 | `syntax`、`lsp`、`test` の確認範囲を[標準ライブラリ保守方針](../maintenance.md)と区別して扱う | `20260409-std-tools-cluster-closeout.md` |
