# コード例

[English](README.md)

各例にはソースコード、実行コマンド、期待する出力があります。[はじめる](../site/getting-started.ja.md)で `reml` を用意し、リポジトリのルートで実行してください。

最初の例には[テンプレートの差し込み](parsing/template_expansion/README.ja.md)がおすすめです。短いパーサーを組み合わせ、文中の名前を値に置き換えます。

音声は [reml-sound の実行手順](../../libraries/packages/reml-sound/README.md)から試せます。[星の音色](../../libraries/packages/reml-sound/examples/star_tone.reml)と[3対4のリズム](../../libraries/packages/reml-sound/examples/rhythm.reml)は、スピーカーを使わずに WAV を生成します。[星集め](../../libraries/packages/reml-sound/examples/stars.reml)は固定更新から効果音と BGM を制御します。

コンパイラの検証用の入力は、[検証用の作例](../../tests/examples/README.md)にあります。順を追って学ぶには、[Remlプログラミング](../books/programming/README.md)を参照してください。

## 基本

- [ビット演算とべき乗](basics/bit_operations/README.md) — 権限フラグの操作と `**` 演算子
- [インポートの別名とパイプ](basics/path_member_import_pipe/README.md) — `use` の別名指定と `|>` の組み合わせ

## GUI

`Gui.run` に、操作に応じて状態を更新する `update` と、状態から画面を組み立てる `view` を渡します。[GUI の準備](#gui-の準備)は3本とも共通です。

- [温度変換](gui/temperature/README.md) — 摂氏と華氏のどちらに入力しても、もう一方の値を更新する
- [電卓](gui/calculator/README.md) — 数字と演算子のボタンを並べ、四則演算の結果を表示する
- [ToDo リスト](gui/todo/README.md) — 予定を追加・完了・削除し、進み具合をバーで示す

## 2D ゲーム

`Game.run` に、入力を受け取ってゲームを進める `update` と、盤面を描く `draw` を渡します。実行には [GUI の準備](#gui-の準備)が必要です。

- [スネークゲーム](games/snake/README.md) — 一定の間隔でヘビを進め、リンゴを食べたときだけ体を伸ばす
- [リバーシ](games/reversi/README.md) — 8方向を調べて石を返し、次に打てる人を決める
- [マインスイーパー](games/minesweeper/README.md) — 周囲の地雷を数え、空白のつながりをたどってマスを開く

## コレクション

- [キュー](collections/queue/README.md) — 先入れ先出しの基本操作
- [連結リストを `for` で走査する](collections/linked_list/README.md) — 自作型に `IntoIter` を実装する
- [二分探索木](collections/binary_search_tree/README.md) — 値を作り直しながら挿入する版
- [二分探索木（その場で更新）](collections/binary_search_tree_in_place/README.md) — `&write` の借用で木を書き換える版
- [組み合わせの列挙](collections/combinations/README.md) — ビット列で部分集合を選ぶ
- [幅優先探索で最短経路](collections/shortest_path/README.md) — 隣接リストと `Queue` で経路を求める

## 並べ替え

- [固定長配列と Buffer の挿入ソート](sorting/arrays_and_buffers/README.md) — 同じ手順を二種類の列に適用する
- [任意の長さの固定長配列を並べ替える](sorting/fixed_slices/README.md) — `&write int[]` で長さを問わない関数を書く
- [データのシャッフル](sorting/shuffle/README.md) — 標準の `shuffle` と手書きの Fisher–Yates

## 数値計算

- [行列の累乗でフィボナッチ数](numerics/fibonacci_matrix/README.md) — 固定長の二次元配列と繰り返し二乗法
- [Miller–Rabin 素数判定](numerics/miller_rabin/README.md) — `u64` 全域の素数判定
- [積分画像](numerics/integral_image/README.md) — 長方形の合計を定数時間で求める
- [勾配降下法で直線を当てはめる](numerics/gradient_descent_line_fit/README.md) — 平均二乗誤差を小さくする傾きと切片
- [遺伝的アルゴリズムでビット列を探索する](numerics/genetic_algorithm/README.md) — 選択・交叉・突然変異で世代を更新する
- [マルコフ連鎖で天気をシミュレーションする](numerics/markov_chain/README.md) — 今日の状態と遷移確率から翌日の状態を選ぶ
- [隠れマルコフモデルで天気を推定する](numerics/hidden_markov_model/README.md) — 傘の観測からビタビ法で天気の並びを復元する
- [複素数の基本演算](numerics/complex_numbers/README.md) — 四則、共役、ゼロ除算の扱い
- [複素数のニュートン法](numerics/complex_newton/README.md) — z³ − 1 = 0 の三つの根を求める
- [離散フーリエ変換](numerics/discrete_fourier_transform/README.md) — 定義どおりの DFT
- [偏角の原理で零点を数える](numerics/argument_principle/README.md) — 円の中にある多項式の零点の個数
- [球の陰影を文字で描く](numerics/sphere_shading/README.md) — 法線と光の内積から明るさを決める
- [GPUでアフィン変換](numerics/gpu_affine/README.md) — Metalへ転送して計算し、CPUの参照値と照合する

## 並列処理

- [素数を数える](parallel/prime_count/README.md) — 試し割りを区間に分け、`Par.generate` で数える
- [マンデルブロ集合を描く](parallel/mandelbrot/README.md) — 行を並列に生成し、行番号順に表示する
- [ヒストグラムを集計する](parallel/histogram/README.md) — `Par.reduce_chunks` で頻度表を結合する
- [区間エラトステネスの篩](parallel/segmented_sieve/README.md) — `Par.reduce_range` と不変の素数リストを使う

## ファイル入出力

- [テキストファイルを書いて行ごとに読む](file_io/text_file/README.md) — 書き込み、追記、行の走査
- [二つのファイルを連結する](file_io/join_files/README.md) — 複数資源の `with` とストリームのコピー
- [成功したときだけ連結結果を保存する](file_io/join_files_atomically/README.md) — 失敗時に既存の出力を保つ

## ネットワーク

- [Web サーバーを作る](networking/web_server/README.md) — ルート一覧と JSON 応答を使う

## C 連携

- [C 互換の連結リスト](interop/c_linked_list/README.md) — C が確保したノードを Reml から更新する
- [結果を返すスレッドとロック](interop/worker_threads/README.md) — クロージャを OS のスレッドで動かし、アトミック操作でロックを作る
- [音声の出力から呼ばれるクロージャ](interop/audio_callback/README.md) — CoreAudio のコールバックで波形を作る

## 構文解析

- [設定ファイルを読む](parsing/settings_file/README.md) — コメントと三種類の値を持つ設定を読み取る
- [テンプレートの差し込み](parsing/template_expansion/README.ja.md) — `{{名前}}` を値に置き換える
- [解析エラーを伝える](parsing/error_messages/README.ja.md) — 失敗した行と理由を表示する
- [入れ子の配列を読む](parsing/nested_arrays/README.ja.md) — JSON の一部を再帰的に解析する
- [四則演算の電卓](parsing/calculator/README.md) — 標準入力の式をパーサコンビネータで計算する

## GUI の準備

GUI と 2D ゲームの例はデスクトップで実行します。ウィンドウを開かずに検証する場合も、同じライブラリを使います。

1. macOS arm64 で[開発環境の準備](../guides/runtime/gui.md#開発機で実行する)に従い、Reskia と AccessKit を用意します。
2. [GUI の実行手順](../../tests/examples/gui/README.md#実行)に従い、`REML_RUST_RUNTIME_PATH` に GUI 対応の静的ライブラリを指定します。
3. 同じ端末でリポジトリの最上位に移動し、ビルド用のコマンドを用意します。

```bash
cargo build --offline --locked --manifest-path tools/reml/Cargo.toml \
  --features orc-jit --example gui_build
```

各ページの「実行する」にあるコマンドで起動します。たとえば、[温度変換](gui/temperature/README.md)は次のように実行します。

```bash
python3 docs/examples/gui/run.py temperature
```

[起動スクリプト](gui/run.py)が必要なパッケージを解決し、一時ディレクトリに LLVM AOT でビルドして `gui` 権限で起動します。終了するにはウィンドウを閉じます。`gui_build` を別の場所にビルドした場合は、`REML_GUI_BUILD` にその絶対パスを指定します。

### ウィンドウを開かずに検証する

`--stdout` を付けると、起動スクリプトが `main.reml` の一時コピーに `check.reml` を組み込みます。GUI では `update` と `view` を呼び、ゲームでは `update` に決められた順で入力を渡します。各ページの「出力」で結果と検証用コードを確認できます。

macOS arm64 で `REML_GUI_RESKIA_BUILD_DIR` を設定すると、一覧の一括検査でもこの方法で出力を照合します。

### ビルドが時間切れになる場合

GUI やゲームのビルドで `backend stage timed out` が出る場合は、次のように最適化したバックエンドを指定してから、同じ端末で再実行してください。

```bash
cargo build --offline --locked --release \
  --manifest-path compiler/backend/llvm/Cargo.toml --bin reml_backend
export REML_BACKEND="$PWD/compiler/backend/llvm/target/release/reml_backend"
```


## 実行結果を確認する

```sh
node dev/scripts/examples_audit/site_examples.mjs --check
```

各例の標準出力を `expected.stdout` と照合します。ファイルを作る例は一時ディレクトリで実行し、内容を `expected-files/` と比べます。GUI、ゲーム、C 連携など、環境に依存する例は実行結果のスキップ一覧も確認してください。
