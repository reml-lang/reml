# vendor.xkbcommon

[libxkbcommon](https://xkbcommon.org/) は、Wayland から届くキーの番号を、利用者の配列に合わせた文字に変える。`std.gui` の [libwindowhost](../../native/libraries/libwindowhost) が `xkbcommon/xkbcommon.h` を取り込む。Linux だけで使う。

| 項目 | 内容 |
| --- | --- |
| 取得元と版 | Linux の配布版が持つもの。ソースもバイナリも取り込まない |
| 許諾 | MIT と、同じ条件の X11 の表示 |
| 照合 | `pkg-config` で見つけたものを使う |

開発用のパッケージと試験は[ネイティブ部品の試験](../../native/tests/README.md)にある。
