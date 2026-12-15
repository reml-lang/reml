# 音声の型、操作と効果

[宣言](catalog.rs)は `reml_contracts` の[プロファイル登録](../../../runtime/profiles/gpu-gui/api/catalog.rs)から読み込む。公開名は `profile.audio`。アプリが `reml-profile-audio` を解決すると有効になる。楽譜や演奏は公式パッケージ [reml-sound](../../packages/reml-sound/README.md)、機器の許可と実行処理は[音声ランタイム](../../../runtime/profiles/audio/README.md)が受け持つ。

[公開契約](../../../runtime/profiles/audio/reference.md)を変える場合は、型と操作、引数と戻り値の所有権、効果を確認する。ファイルを扱う操作は `audio` に加えて `io` と `io.blocking`、窓の待機を解除する操作は `audio` と `gui` を持つ。機器へのアクセスは実行時に別途許可する。

## 機器も音声 SDK も使わない確認

リポジトリのルートで、25 型と 36 操作を[機械可読の契約](../../../runtime/profiles/audio/reml-profile-audio.json)と照合する。各操作の効果、C シンボル、起動情報の有無も検査する。

```sh
cargo test --locked --manifest-path compiler/contracts/Cargo.toml --lib audio_catalog_covers_every_operation
```

[フロントエンドを用意](../../../compiler/README.md)して、音声と GUI の有効・無効を組み合わせた 4 構成で、公開パッケージの解決と診断を確認する。

```sh
export REML_FRONTEND="$PWD/compiler/frontend/target/debug/reml_frontend"
cargo test --locked --manifest-path tools/reml/Cargo.toml --example gui_build -- --ignored sound_gui_profile_matrix
```

各コマンドで 1 件ずつの成功を確認する。機器を開かずに実際の PCM と WAV を照合する手順は[ランタイムの試験](../../../runtime/profiles/audio/README.md#機器を使わない実行試験)を参照。
