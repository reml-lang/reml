# 横断試験と検証データ

[English](README.md)

複数の実装や実行方式にまたがる試験をここに置きます。個別の言語規則は[仕様の適合例](../spec/README.ja.md#言語規則の適合例)、API 固有の試験は[各ライブラリ](../libraries/README.ja.md)で管理します。Reml を試すには[利用者向けの作例](../docs/examples/README.ja.md)をご覧ください。

| 確認すること | 入口 |
| --- | --- |
| 言語規則 | [基本例](conformance/core.md)、[規則別の一覧](conformance/matrix.md)、[本文から抽出した例](conformance/documents/README.md) |
| 実行方式の比較 | [比較方法](parity/README.md)、[失敗伝播の比較条件](parity/propagation.json)、[各分野の期待値](../spec/README.ja.md#言語規則の適合例) |
| 旧版との互換性 | [旧表記と構文の試験](compatibility/README.md) |
| 組み合わせと配布 | [結合試験](integration/README.md)、[配布物の試験](distribution/README.md)、[検証用の入力](examples/README.md)、[試験の選択](examples/suites.json)、[期待値の対応表](expected/catalog.json) |
| 複数の機能を組み合わせた操作 | [シナリオ](scenarios/)、[実行器](reml_e2e/)、[外部コマンドからの検査](e2e/) |
| 性能 | [計測の手順](../docs/guides/tooling/benchmarks.md)、[ベンチマーク](benchmarks/Cargo.toml) |
| 過去の観測を同じ入力で再現 | [セルフホスト調査の入力](reliability/self-host/cases.json) |

## 文書中の作例を変更したとき

リポジトリのルートで、作例と対応表の差分、期待値、参照先を確認します。

```sh
node dev/scripts/examples_audit/docs_examples.mjs --check
node dev/scripts/examples_audit/audit.mjs --check
```

対応表を更新するには、最初のコマンドから `--check` を外して実行し、差分を確認してください。複数の章で同じコードを参照するときは[共通作例の対応表](conformance/documents/shared.json)に旧 ID と参照先を記録します。
