# 標準ライブラリの API 索引と検査

ルートから Node.js 22、Python 3、Rust ツールチェーンを使う。保守用の[入力と更新規則](../../libraries/std/api/README.md)は本体に含めている。計画書、調査ノート、前回の実行結果を置かずに生成と検査を開始できる。

## 索引を確認する

[生成元と出力先](../../libraries/std/README.md)に従って契約を更新する。担当ファイルを移した場合は [移管表](owner-paths.json) に元のパスと現在のパスを記述する。末尾が `/` のキーはディレクトリ全体に適用し、ファイル単位の対応が優先する。公開索引の担当欄だけを置き換え、検証当時の台帳とハッシュを保つ。

```sh
python3 dev/stdlib_api/generate_p70_stdlib_reference.py --check
node dev/stdlib_api/generate.mjs --check
```

- 1 行目は公開用の [API リファレンス](../../docs/reference/stdlib-api/README.md) を独立に 2 回生成し、6 ファイルの内容を相互に、さらに公開原稿と照合する。更新時は `--check` を外し、追加・削除・変更された API と参照先を確認する。
- 2 行目は実装マニフェストと台帳、論理 API と物理 API の対応、検証記録を照合し、`reports/api-surface-traceability/20260722/` に対応表と集計を出力する。別の出力先には `--output-dir` を使う。個別の証跡を検証する場合は `--closure-dir` に対象ディレクトリを指定する。対応先や必要な実行証跡が欠けていれば失敗する。
- 凍結済みの API は元の台帳と対応表を必須とする。凍結した範囲外の正準 API は v3 契約、移行台帳、実装台帳の識別子と登録状態を照合し、`mappingSource` に `stdlib-contract/3` を記録する。この場合の `logicalApiId` には現行契約の正準キーを使う。値 API の実行検証には、そのキーに対応する完了証跡が別途必要になる。
- 公開用の索引、実装マニフェスト、凍結したリリース対象は集計範囲が異なる。各々を同じ入力から得た結果と比較する。

## 検査範囲を選ぶ

```sh
node dev/stdlib_api/run.mjs --self-test
node dev/stdlib_api/run.mjs --level family --family parse --dry-run
node dev/stdlib_api/run.mjs --level slice --slice-id P50-collections-portable-std-multi-layer-gap-001
node dev/stdlib_api/run.mjs --level family --family parse
node dev/stdlib_api/run.mjs --level full
```

`--self-test` は台帳、保守条件、入力のハッシュ、対象範囲を静的に検査する。`--dry-run` はさらに実行予定のコマンドを記録し、結果を `PLANNED` とする。通常実行は公開原稿、担当・証跡、製品ごとの契約、凍結基準、ポインタの所有権、シグネチャ内の型を順に照合し、Rust の契約検査と選択範囲の回帰試験に進む。最初の失敗で停止する。結果は `reports/build-artifacts/stdlib-rebuild-pipeline/stdlib-api-gates/` に出力する。

既定の `preflight` は整合性を検査する。個別の実装を完了とするには `--mode closure --evidence <ファイル>` を付け、[証跡の形式](evidence-schema.json)に従って API ID、担当、G0〜G11 の判定、入力と成果物のハッシュ、環境、実行コマンドと結果を提示する。集約型には内部の所有権も必要となる。既存の完了記録だけで新たな完了判定を行わない。
