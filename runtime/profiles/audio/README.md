# 音声ランタイム

[機械可読の契約](reml-profile-audio.json)が、公開操作と C シンボル、起動情報、提供元、上限を定める。[セッションとミキサーの制御](src/mod.rs)は `reml_runtime::profile_audio` として[既存のランタイム](../../src/lib.rs)に組み込む。公開型、署名、効果は[音声の宣言](../../../libraries/std/audio/README.md)に置く。

`offline` は機器を開かずに [libaudiomix](../../../libraries/native/libraries/libaudiomix/README.md) で PCM を計算する。実機の出力には `audio.output`、入力には `audio.input` の許可が必要になる。仮想入出力を使う場合は `conformance` を明示する。詳しくは[プロファイルの利用契約](reference.md)を参照。

## 機器を使わない実行試験

[miniaudio 0.11.26 の取得条件](../../../libraries/native/tests/audio/README.md)に従い、`miniaudio.h` と `LICENSE` のあるディレクトリの絶対パスを `REML_AUDIO_MINIAUDIO_DIR` に設定する。ビルド時に [CMake](../../../libraries/native/audio/CMakeLists.txt) が両ファイルの SHA-256 を検査する。リポジトリのルートで実行する。

```sh
: "${REML_AUDIO_MINIAUDIO_DIR:?固定版の miniaudio を指定してください}"
cargo test --locked --manifest-path runtime/Cargo.toml --lib -- \
  profile_audio::tests:: profile_audio::graph::tests:: profile_audio::processor::check::tests::
```

セッションの分離と WAV の往復、音の合成と仮想出力、処理関数の制約を検査する。現在は計 10 件。`wav_pair_round_trips_without_device_or_files` で 63 フレーム目と 127 フレーム目の左右の値、他のフレームの無音を照合する。SDK の指定を省くと音声機能自体が組み込まれないため、試験件数を確認する。

公開シンボルを変更するときは `cargo xtask stdlib-contract check` で実装一覧とシンボル一覧を検査する。[音声のローカル検査](../../../dev/ci/README.md)は `bash dev/ci/check-local.sh audio` で登録と実行を確認する。
