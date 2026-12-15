# libgamehost

ゲームの画面更新通知、ゲームパッド入力、効果音を OS の機能につなぐ。公開 API とスレッドの扱いは [gamehost.h](gamehost.h) を参照。窓の生成と描画は呼び出し側が担当する。

| 環境 | 利用する機能 |
| --- | --- |
| macOS | AppKit、GameController、QuartzCore |
| Windows | XInput、WinMM |
| Linux | Wayland クライアントとスレッド。ジョイスティックと OpenAL は開発ヘッダーの有無で切り替える |

CMake 3.24 以降で構築する。親からは `add_subdirectory` で追加し、`gamehost` にリンクする。

```sh
cmake -S . -B ../build-gamehost
cmake --build ../build-gamehost
ctest --test-dir ../build-gamehost --output-on-failure
```

[波形試験](tests/wave.c) は音声機器を使わず、PCM の読み取りと不正な長さの拒否を確認する。ゲームパッドの通知関数は待機解除だけを行い、イベントは `gh_next` から取り出す。窓や通知先を破棄する前に `gh_release` を呼ぶ。

## ライセンス

自作部分には [MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) を選べます。第三者の提供物にはそれぞれの条件が適用されます。[適用範囲](LICENSE)
