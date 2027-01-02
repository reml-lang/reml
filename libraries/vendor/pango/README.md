# vendor.pango

[Pango](https://www.gtk.org/docs/architecture/pango) は Linux で文字を配置する。`std.gui` の [libtextlayout](../../native/libraries/libtextlayout) が `pango/pangoft2.h` を取り込む。macOS は Core Text、Windows は DirectWrite を使うので、どちらも要らない。

リンクするのは `pangoft2-1.0`、`pango-1.0`、`gobject-2.0`、`glib-2.0`、`fontconfig` の5つ。

| 項目 | 内容 |
| --- | --- |
| 取得元と版 | Linux の配布版が持つ PangoFT2 1.50 以降と Fontconfig。ソースもバイナリも取り込まない |
| 許諾 | Pango、GObject、GLib は LGPL-2.1-or-later。Fontconfig は独自の寛容な許諾 |
| 照合 | `pkg-config` で版を確かめる |

開発用のパッケージと試験は[ネイティブ部品の試験](../../native/tests/README.md)にある。
