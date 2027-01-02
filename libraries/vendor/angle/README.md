# vendor.angle

[ANGLE](https://chromium.googlesource.com/angle/angle) は、EGL と OpenGL ES の呼び出しを Metal や Direct3D に変える。`std.gui` の GPU 描画を受け持つ [libgpusurface](../../native/libraries/libgpusurface) が `EGL/` と `GLES3/` のヘッダーを取り込む。本体はリンクせず、GPU を使うときに読み込む。

| 項目 | 内容 |
| --- | --- |
| 版 | `c5bf49e78850a5335a8fa2a7bfb53b559fbfc927` |
| 許諾 | BSD-3-Clause。同梱する zlib の一部は zlib License |
| ヘッダー | [取得と照合](headers.cmake)。ファイルごとに SHA-256 を確かめる |
| 本体 | [固定したソースからの構築](source/build.py)（macOS の Metal）、[Windows](source/windows.py)、[Wayland](source/wayland.py) |
| 構築した SDK の検査 | [SDK の試験](source/test_sdk.py) |

使い方は[ネイティブ部品の試験](../../native/tests/README.md)にある。ランタイムに組み込むときは、ヘッダーのディレクトリを `REML_GUI_ANGLE_INCLUDE_DIR`、EGL の共有ライブラリを `REML_GUI_EGL` に指定する。
