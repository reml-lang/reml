# dev/examples

## 現状
- 例題スイートの実行と補助生成を行うスクリプト群
- `run_examples.sh` / `run_language_impl_samples.mjs` / `run_phase4_suite.py` / `update_phase4_resolution.py` / `gen_ws5_large_input.py` を配置

## 用途
- `examples/` 配下の検証スイートを一括実行し、出力や差分を確認する
- 仕様検証や負荷試験用の入力データを生成する

## reml_frontend 出力の正規化
[規則ごとの適合例](../../tests/conformance/matrix.md)の保存と比較では、[試験データのパス変換](fixture-paths.mjs)で作業コピーや Cargo 出力先の違いを取り除く。リポジトリのルートで、入力を生成したときと同じ `CARGO_TARGET_DIR` を使う。配布用の配置から実行した場合は、実行ファイルの絶対パスを `REML_FRONTEND` に指定する。標準出力に保存するのは JSON のみとする。

```sh
node dev/examples/fixture-paths.mjs --stdin < "$actual" > "$portable"
```

`actual` は今回の出力ファイル、`portable` は別の保存先とする。保存前に差分を確認し、診断の内容や位置が変わっていないことを確かめる。診断と監査の一括更新では `run_examples.sh` が同じ変換を行う。追加予定のファイルはステージ後に `cargo xtask check-local-info` で検査する。

比較時に変動する `run_id` と時刻もそろえるには次の手順を使う。

```sh
work=$(mktemp -d)
python3 dev/examples/normalize_frontend_output.py \
  --input compiler/frontend/tests/golden/language/source/matrix/S1-1-B3-E01-stmt-terminator.stdout \
  --output "$work/expected.json"
python3 dev/examples/normalize_frontend_output.py --input "$portable" --output "$work/actual.json"
diff -u "$work/expected.json" "$work/actual.json"
```

## 言語処理系評価サンプル

`language_impl_samples` は専用manifestを検証し、AOTを先に実行してから必要なengineへ進む。

```bash
dev/examples/run_examples.sh --suite language_impl_samples
node dev/examples/run_language_impl_samples.mjs --sample pipeline_operator_demo --differential
node dev/examples/run_language_impl_samples.mjs --wave W0 --engine aot
```

全件suiteは未実動化サンプルが残る間は非0で終了する。調査用に結果を保存しながら終了0にする場合だけ `--allow-failures` を専用runnerへ明示する。`--update-golden` は `--sample` を必須とし、expectedを直接変更せずartifact directoryへreview候補を生成する。CI環境では使用できない。

## 関連ドキュメント
- `tools/README.md`
