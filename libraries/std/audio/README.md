# 標準の音声（`std.audio`）

[公開契約](reference.md)が、型、操作、権限、失敗を定める。[宣言](api/values.rs)は `reml_contracts` が読み込み、[実装](src/mod.rs)は `reml_runtime::std_audio` としてランタイムに組み込む。楽譜、音色、演奏を組み立てる高水準の API は、公式パッケージの [reml-sound](../../packages/reml-sound/README.md) が持つ。

機器の入出力とミキサーには、C で書いた [libaudiohost](../../native/libraries/libaudiohost/README.md) と [libaudiomix](../../native/libraries/libaudiomix/README.md) を通して [miniaudio](../../vendor/miniaudio/README.md) を使う。`std` が外部ライブラリを使うのは、音声を作り直すまでの[例外](../layers.md)である。

| 場所 | 内容 |
| --- | --- |
| [api/values.rs](api/values.rs) | 25型と36操作、引数と戻り値の所有権、効果、C シンボル |
| [src/](src/mod.rs) | セッション、ミキサーの制御、機器、曲、録音、音の合成 |
| [src/unavailable.rs](src/unavailable.rs) | miniaudio を組み込まないランタイム。どの操作も `Unavailable` を返す |
| [mir_audio.rs](../../../compiler/execution/src/engines/mir_audio.rs) | MIR の値との変換 |

宣言を変えるときは、型と操作、所有権、効果、上の2つの実装を揃え、[保守の手順](../maintenance.md)で契約を作り直す。ファイルを扱う操作は `audio` に加えて `io` と `io.blocking`、窓の待機を解除する操作は `audio` と `gui` の効果を持つ。

## 機器も音声 SDK も使わない確認

リポジトリのルートで、宣言、操作ごとの効果、C シンボル、起動時の権限を受け取るかを検査する。

```sh
cargo test --locked --manifest-path compiler/contracts/Cargo.toml --lib audio_catalog_covers_every_operation
```

[フロントエンドを用意](../../../compiler/README.md)して、音声と GUI のパッケージの有無を組み合わせた4構成で、パッケージの解決と型検査を確認する。

```sh
export REML_FRONTEND="$PWD/compiler/frontend/target/debug/reml_frontend"
cargo test --locked --manifest-path tools/reml/Cargo.toml --example gui_build -- --ignored sound_gui_package_matrix
```

各コマンドで1件ずつの成功を確認する。

## 機器を使わない実行試験

[miniaudio を用意](../../vendor/miniaudio/README.md)し、`miniaudio.h` と `LICENSE` のあるディレクトリの絶対パスを `REML_AUDIO_MINIAUDIO_DIR` に設定する。リポジトリのルートで実行する。

```sh
: "${REML_AUDIO_MINIAUDIO_DIR:?固定版の miniaudio を指定してください}"
cargo test --locked --manifest-path runtime/Cargo.toml --lib -- \
  std_audio::tests:: std_audio::graph::tests:: std_audio::processor::check::tests::
```

セッションの分離と WAV の往復、音の合成と仮想出力、処理関数の制約を検査する。今は計10件ある。`wav_pair_round_trips_without_device_or_files` で、63フレーム目と127フレーム目の左右の値と、ほかのフレームの無音を照合する。SDK の指定を省くと音声の機能が組み込まれないので、試験の件数を確認する。

[音声のローカル検査](../../../dev/ci/README.ja.md)の `bash dev/ci/check-local.sh audio` で、上の確認をまとめて実行できる。
