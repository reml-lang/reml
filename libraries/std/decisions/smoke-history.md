# 標準ライブラリの検証記録と入力の対応

過去の試験で使った入力と、当時の出力名を対応付ける。出力名はローカルの `reports/build-artifacts/stdlib-rebuild-pipeline/` を基準にした相対パスで、レポート自体は Git の管理外にある。結果の適用範囲は各節の参照資料に記した。現在の処理系で同じ結果が得られるかは、表の入力を使って個別に確認する。

## std.collections

[適用範囲と現在の契約](../collections/reference.md)

| 確認項目 | 入力または当時の対象 | 記録された出力名 |
| --- | --- | --- |
| 基本操作 | [canonical.reml](../../../tests/examples/practical/std_collections/first_gate/canonical.reml) | `std-collections-first-gate-smoke` |
| 拡張操作 | [canonical.reml](../../../tests/examples/practical/std_collections/extension_lane/canonical.reml) | `std-collections-extension-lane-smoke` |

## std.text

[適用範囲と現在の契約](../text/reference.md)

| 確認項目 | 入力または当時の対象 | 記録された出力名 |
| --- | --- | --- |
| 文字列 | [canonical.reml](../../../tests/examples/practical/std_text/base_text/canonical.reml) | `std-text-base-text-smoke` |
| 整形 | [layout_width_basic.reml](../../../tests/examples/practical/std_text/pretty/layout_width_basic.reml) | `std-text-pretty-smoke` |
| 正規表現 | [canonical.reml](../../../tests/examples/practical/std_text/regex/canonical.reml) | `std-text-regex-smoke` |
| テンプレート | [canonical.reml](../../../tests/examples/practical/std_text/template/canonical.reml) | `std-text-template-smoke` |

