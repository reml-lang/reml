# Reml テストガイド

第一級テストの発見、実行、失敗の再確認、スナップショット更新を公開CLIで行います。テストケースや診断を設計する方法は[Remlプログラミング V08](../../books/programming/volumes/V08-testing-diagnostics-tooling.md)で扱います。

## テストを見つけて実行する

リポジトリのルートから [第一級テストの例](../../../tests/examples/practical/testing/first_class_basic.reml)を確認します。

```sh
source_file=tests/examples/practical/testing/first_class_basic.reml
reml test --list --report json "$source_file"
reml test --report json "$source_file"
```

テストを1件再実行する場合は、一覧のIDを `reml test --id TEST_ID --report json "$source_file"` に渡します。直前に失敗したテストを再選択する場合は `reml test --failed "$source_file"` を使います。終了状態と再現条件はJSONレポートに記録されます。従来の `main` を試す場合は `--compat-main` を指定します。 [テストの選択と結果](../../../tools/reml/reference/package-manager-cli.md#テストの選択と結果)

## スナップショットを承認する

通常のテストでは保存済みの期待値と観測値を比較します。意図した変更を反映する場合は、対象のテストとスナップショットを1件ずつ指定します。

```sh
reml test --update-snapshots --id "$test_id" --snapshot-name "$snapshot_name" \
  --candidate "$candidate_file" "$source_file"
reml test --apply-snapshot "$candidate_file" --approve-digest "$approved_sha256"
```

1行目で更新候補をスナップショット保存領域の外に生成します。期待値との不一致があると、候補を作成しても終了コードは1です。保存先と差分を確認し、出力されたSHA-256を承認してから2行目を実行し、該当するテストを再実行します。 [候補と承認の契約](../../../tools/reml/reference/package-manager-cli.md#スナップショットの候補と承認)

診断JSONを比較するテストでは、診断コードと位置、正規化したファイルパスを基準にします。表示を検査する場合はテキストの期待値も置きます。 [CLI診断の出力と検証](diagnostic-format.md) [テストAPI](../../../libraries/std/tools/reference.md#53-snapshotとgoldencase)

処理系の旧E2E手順と開発初期のスナップショット運用はこのファイルのGit履歴から参照できます。現在の開発環境とツールは[コンパイラのREADME](../../../compiler/README.md)と[CIツールのREADME](../../../dev/ci/README.md)を参照してください。

<a name="1-目的"></a>
<a name="11-macos-リンカの注意点apple-ld-assertion-対策"></a>
<a name="12-run_effects_e2esh-の-exit-code-ルール"></a>
<a name="13-stdconcurrency-スケジューラ検証nativerust-両-runtime"></a>
<a name="14-stdconcurrency-回帰マトリクスspawnjoin--capture--scheduler"></a>
<a name="2-第一級テストの最小例"></a>
<a name="21-stdtoolstest互換api"></a>
<a name="3-dsl-test-kit-の最小例"></a>
<a name="31-atspec-と診断コードの最小セット"></a>
<a name="4-スナップショット更新ルール"></a>
<a name="5-ゴールデン運用と更新ポリシー"></a>
<a name="6-回帰への接続"></a>
<a name="7-どこまでが-spec-か"></a>
