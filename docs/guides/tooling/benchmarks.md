# ベンチマーク運用ガイド

Reml のベンチマークを安定的に実行し、結果を比較・共有するための手順をまとめます。

## 対象ディレクトリ

- `tests/benchmarks/`: Criterion ベースのベンチマーク群
- `tests/benchmarks/text/`: テキスト処理ベンチマーク
- `tests/benchmarks/parse/`: パーサー計測ベンチマーク

## 実行手順

ベンチマークは `tests/benchmarks/Cargo.toml` を起点に実行します。

```bash
cargo bench --manifest-path tests/benchmarks/Cargo.toml
```

個別のベンチマークを指定する場合:

```bash
cargo bench --manifest-path tests/benchmarks/Cargo.toml --bench text_builder
```

Criterion のフィルタを使って対象を絞り込む場合:

```bash
cargo bench --manifest-path tests/benchmarks/Cargo.toml --bench text_builder -- text::builder/push_grapheme_finish
```

## 出力と成果物

- 計測結果: `tests/benchmarks/target/criterion/`
- 実行バイナリ: `tests/benchmarks/target/release/deps/`

## 運用上の注意

- 計測はリリースビルドで実行されます。ローカル環境の負荷や CPU 周波数の変動で結果が揺れるため、同一条件で比較してください。
- `tests/benchmarks/` は固有の依存設定を維持するため、ルートのワークスペースから独立しています。
- 失敗時は `tests/benchmarks/` 配下の対象ファイルを確認し、`--bench` 指定で原因を切り分けてください。

## パーサーと公開CLIの計測

macOSとLinuxでは、Remlソースと設定DSLのパーサー単体、および公開 `reml check` を同じ手順で計測できる。ソースは算術・条件分岐・局所束縛を持つ関数、設定DSLは名前と値の組を繰り返す入力を生成する。入力ごとにSHA-256を記録し、成功時の項目数と、不正な入力への診断を確認する。 [測定条件の仕様](../../reference/project/project-purpose.md#31-性能面での評価)

リポジトリのルートで次を実行する。ビルドの識別名は使用したコミットや作業ツリーに合わせて指定する。

```bash
export REML_WORK_ROOT="${REML_WORK_ROOT:-$PWD/build/work}"
mkdir -p "$REML_WORK_ROOT/runs" "$REML_WORK_ROOT/targets"
df -h "$REML_WORK_ROOT"
export CARGO_TARGET_DIR="$REML_WORK_ROOT/targets/n32-parser-performance"
reml_measure_run="$REML_WORK_ROOT/runs/parser-performance-$(date +%Y%m%d-%H%M%S)"
mkdir -p "$reml_measure_run/tmp"
export TMPDIR="$reml_measure_run/tmp"

cargo build --locked --release --manifest-path tools/reml/Cargo.toml --bin reml
cargo build --locked --release --manifest-path compiler/frontend/Cargo.toml \
  --bin reml_frontend --example parser_measure
python3 dev/benchmarks/parser-performance.py \
  --parser "$CARGO_TARGET_DIR/release/examples/parser_measure" \
  --reml "$CARGO_TARGET_DIR/release/reml" \
  --frontend "$CARGO_TARGET_DIR/release/reml_frontend" \
  --build "$(git rev-parse HEAD)" --output-dir "$reml_measure_run/baseline"
```

- パーサー単体は入力を確保してから計時する。Remlソースはフロントエンドの字句・構文解析と構文木・診断の生成を含む。設定DSLは構築済み文法で全入力を解析し、値と診断を生成する。解析前後の常駐メモリとOSの最大値を取得し、開始前の最大値と区別できない場合は追加ピークの下限・上限を記録する。上下限が入力サイズの2倍をまたぐ場合は判定を保留する。
- 公開CLIは入力ページがキャッシュにない初回と、同じ入力を読み直す再実行を測る。各起動前に `mincore` でページ状態を確認する。起動から終了までの実時間と、フロントエンドを含めてOSが報告するプロセスの最大RSSを記録する。キャッシュ条件は入力ファイルのページに適用する。
- 既定は16・64・256・1024項目を各9回。調整する場合は `--scales` と `--repeats` を指定する。中央値と昇順の `ceil(0.95 × 回数)` 番目を報告する。規模を広げて解析単体の伸び方を確認する場合は、`--reml` と `--frontend` の指定を外せる。
- 基準版の `report.json` を `--baseline` に渡すと、同一環境・測定条件・入力での差を `comparison.json` に出力する。報告には生の各回の値、入力と実行バイナリのSHA-256、OSと測定範囲を残す。

## Iter の遅延評価最適化メモ

`std.collections.iter` の最適化メモは仕様本文ではなく、このガイドで扱います。旧 `Core.Iter` 呼称は historical な説明としてのみ扱います。

- `Iter` チェーンは終端操作が呼ばれるまで評価されないため、比較時は必ず同じ終端 API を使う。
- `buffered` を使う場合は、先読み件数の違いがメモリ使用量と短絡位置に影響するため、capacity を固定して比較する。
- `collect_*` 系では事前容量確保の有無が再配置コストに影響するため、collector 側の `with_capacity` / `reserve` の有無を計測条件に含める。
- `try_fold` / `try_collect` のような短絡系は、成功ケースと失敗ケースを分けて測る。
