# vendor.accesskit

[AccessKit](https://github.com/AccessKit/accesskit-c) は、画面の部品を OS の支援技術に伝える。`std.gui` の [libaccessibilitybridge](../../native/libraries/libaccessibilitybridge) が `accesskit.h` を取り込む。

| 項目 | 内容 |
| --- | --- |
| 版 | macOS と Windows は 0.23.0、Linux は 0.23.2 |
| 許諾 | MIT または Apache-2.0。Chromium から来た部分は BSD-3-Clause |
| 配布物 | [取得と照合](fetch.cmake)。ZIP の SHA-256 を確かめる |
| Linux arm64 の本体 | [ソースからの構築](linux-source.cmake) |
| 組み込みの検査 | [Linux](linux.cmake)、[Windows](windows.cmake) |

使い方は[ネイティブ部品の試験](../../native/tests/README.md)にある。ランタイムに組み込むときは、展開した SDK を `REML_GUI_ACCESSKIT_DIR` に指定する。指定しなければ、支援技術への公開は使えない。
