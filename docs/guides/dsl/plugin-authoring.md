# プラグイン開発ガイド

この手順では、リポジトリにある[開発用Wasmバンドル](../../../tests/examples/spec-gap-closure/plugin/extension-runtime-smoke/bundle.json)を使い、導入前の検証をローカルで試します。`reml plugin verify` と `reml plugin dry-run` は実験段階のコマンドです。

## プラグインとバンドルを用意する

1. プラグインのマニフェストに、識別子、版、要求するCapabilityとStage、対象となる成果物を書きます。呼び出しを公開する場合は、許可するエントリーポイントとABIも記録します。 [マニフェスト](../../../libraries/plugins/extension-plugin-runtime.md#プラグインマニフェスト)
2. マニフェストと実行成果物をバンドルに含め、対象のバイト列とハッシュを照合します。配布や `staging`・`prod` での利用に使うバンドルは、発行元署名と信頼設定も用意します。 [バンドルJSONと署名](../../../libraries/plugins/extension-plugin-runtime.md#バンドル-json-と署名)

## ローカル検証を実行する

リポジトリのルートから実行します。

```sh
bundle=tests/examples/spec-gap-closure/plugin/extension-runtime-smoke/bundle.json
reml plugin verify --bundle "$bundle" --stage dev --dev --policy strict --output json
reml plugin dry-run --bundle "$bundle" --stage dev --dev --policy strict --output json
```

- `verify` の結果では `decision: "allow"` と `integrity_result: "pass"` を確認します。この開発用バンドルは `signature_status: "unsigned_development"` になります。
- `dry-run` の結果では `would_install: true` を確認します。拒否された場合は `checks` と診断を読み、成果物と方針を照合します。
- どちらも導入キャッシュを書き換えません。 `--dev` で明示したローカル開発用バンドルに適用される条件は、配布や他のStageとは異なります。 [導入・検証・ドライラン](../../../libraries/plugins/extension-plugin-runtime.md#導入検証ドライラン)

導入まで試す場合は、上の作例ディレクトリを一時領域に複製してから、その中で実行します。ローカル開発用の `development.json` と通常の `installed.json` は導入先に依存するパスを含みます。これらと同名の `.lock` は生成物として扱い、プロジェクトの設定やバンドルの入力だけを共有します。

```sh
work=$(mktemp -d)
cp -R "$(dirname "$bundle")" "$work/demo"
(cd "$work/demo" && reml plugin install --bundle bundle.json --stage dev --dev --policy strict --output json)
```

<a name="24-manifest-と-dsl_export-の同期"></a>

## DSLの公開情報を確認する

RemlでDSLの入口を公開する場合は、ソースの `pub` と `@dsl_export`、`reml.toml` の `[dsl.<name>]` をそろえます。`reml check` にプロジェクトディレクトリを渡して一致を確認します。DSLの公開宣言の検査と、プラグインバンドルの検査は別の操作です。 [DSLの言語仕様](../../../spec/boundaries/dsl.md) [Parse Pluginの登録契約](../../../libraries/plugins/core-parse/reference.md)

<a name="32-safe-wasm-exportをremlから呼ぶ"></a>

## 呼び出しを確認する

Remlソースからは `std.system.runtime.plugin.invoke` に、導入済みのプラグインID、エントリーポイント名、バイト列を渡します。対応するエンジンとホスト機能、成果物の形式に応じた信頼条件を確認してから試します。 [呼び出しの契約](../../../libraries/plugins/extension-plugin-runtime.md#起動と呼び出し) [Wasmの呼び出し例](../../../tests/examples/spec-gap-closure/plugin/extension-runtime-smoke/plugin-invoke-smoke.reml)

DSLを設計し、プラグインの導入・利用時の失敗を整理する方法は[Remlプログラミング V13](../../books/programming/volumes/V13-dsl-extension.md)で扱います。旧本文はこのファイルのGit履歴から参照できます。

<a name="rust-実装対応状況"></a>
<a name="1-プロジェクト構成"></a>
<a name="2-capability-と-cfg"></a>
<a name="21-必須設定"></a>
<a name="22-監査診断"></a>
<a name="221-capability-情報の検証"></a>
<a name="23-stdio--stdpath-の活用"></a>
<a name="3-配布とintegrity確認"></a>
<a name="31-バンドル-json-形式cli-連携"></a>
<a name="33-remote-registryの再試行とcache"></a>
<a name="4-テスト戦略"></a>
<a name="5-ドキュメント化"></a>
<a name="6-stdparse-コンビネーターと-runconfig-共有phase-2-5-step6"></a>
<a name="7-stdparse-プラグイン連携チェックリストphase-11"></a>
