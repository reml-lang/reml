# vendor.skia

[Skia](https://skia.org/) を C から呼べるようにした [Reskia](https://github.com/dolphilia/reskia) を使う。`std.gui` の描画を受け持つ [libdraw](../../native/libraries/libdraw) だけが、`capi/` と `handles/` のヘッダーを取り込む。

| 項目 | 内容 |
| --- | --- |
| 取得元と版 | [取り込み元の一覧](../../native/sources.toml)の `reskia` |
| 許諾 | [BSD-3-Clause](reskia/LICENSE) |
| 取り込んだファイル | [reskia/](reskia/)（元の版の8ファイルだけ） |
| 元の版との差分 | [同期の記録](sync.md) |

## 構築

全体のソースは取り込まず、別に用意した Reskia の作業コピーから共有ライブラリを作る。

| 対象 | 入力 |
| --- | --- |
| macOS arm64 | [CPU 版](build-reskia-macos.sh)、[GPU 版](build-reskia-macos-gpu.sh) |
| Linux GNU arm64 | [CMake の設定](reskia-linux.cmake) |
| Windows x86-64 | [CMake の設定](reskia-windows.cmake)、[依存の用意](reskia-windows-deps.cmake)、[公開する名前](reskia-windows.def.in) |

手順は[ネイティブ部品の試験](../../native/tests/README.md)にある。ランタイムに組み込むときは、共有ライブラリのあるディレクトリを `REML_GUI_RESKIA_BUILD_DIR`、ソースの `skia` を `REML_GUI_RESKIA_SOURCE_DIR` に指定する。
