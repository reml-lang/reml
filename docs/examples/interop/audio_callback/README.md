# 音声の出力から呼ばれるクロージャ

440 Hz の波形を作るクロージャを CoreAudio に登録し、必要なときに呼び出してもらいます。装置を使わない汎用出力で求めるため、音は鳴りません。C のコードは使いません。

## コード

[main.reml](main.reml)

- クロージャは `hold` で番地に変え、コールバックと一緒に登録します。
- コールバックは何度も呼ばれるので、`read_held` で読んで呼びます。
- 出力を破棄してから、`take_held` で取り戻します。

出力は、作ったサンプルの数、期待と違ったサンプルの数、最大の音量に届いたかです。

## 実行する

Apple Silicon の macOS で、リポジトリの最上位から実行します。

```bash
reml run --engine aot --capability ffi --capability native docs/examples/interop/audio_callback/main.reml
```

## 出力

[expected.stdout](expected.stdout)

## 関連する資料

- [クロージャを C に渡す](../../../guides/ffi/ffi-build-integration-guide.md#クロージャを-c-に渡す)
- 音を鳴らすだけなら、[標準の音声機能](../../../guides/sound.md)を使えます。
