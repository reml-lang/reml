# 外部ライブラリ

`vendor` は、OS が標準で備えない外部ライブラリの取得元、版、構築手順を置く層である。取り込んだソースも、この下に置く。

| モジュール | ライブラリ | 使う場所 | 使い方 |
| --- | --- | --- | --- |
| [vendor.skia](skia/README.md) | Reskia（Skia の C API） | 描画 | リンク |
| [vendor.angle](angle/README.md) | ANGLE | GPU での描画 | 実行時に読み込む |
| [vendor.miniaudio](miniaudio/README.md) | miniaudio | 音声の入出力とミキサー | リンク |
| [vendor.accesskit](accesskit/README.md) | AccessKit | 支援技術への公開 | リンク |
| [vendor.pango](pango/README.md) | Pango、GObject、GLib、Fontconfig | Linux の文字の配置 | リンク |
| [vendor.xkbcommon](xkbcommon/README.md) | xkbcommon | Linux のキー入力 | リンク |

今は [`std.audio`](../std/audio/README.md) と [`std.gui`](../std/gui/README.md) だけが、C で書いた[自作のライブラリ](../native/README.md)を通して使う。Reml から直接呼ぶための宣言はまだない。既定のランタイムは、どれも組み込まない。

## 依存の向き

`std` は OS が標準で備えるものだけを使うので、`vendor` を使えない。この2つが上のライブラリを使うことは、作り直すまでの例外として[層の割り当て](../layers.toml)の `[exceptions.vendor]` に登録している。`cargo xtask structure-check` は、自作の C ライブラリが取り込むヘッダーから依存を調べ、例外にない参照と、使わなくなった例外を拒否する。

## ライブラリを加えるとき

1. `libraries/vendor/<名前>/README.md` に、取得元、版、許諾、照合の方法、構築手順を書く。
2. リンクする名前を[層の割り当て](../layers.toml)の `[external_libraries]` に、ヘッダーを `[external_headers]` に加える。
3. ソースを取り込むなら、[取り込み元の一覧](../native/sources.toml)に版とツリーを登録し、差分を同じディレクトリの `sync.md` に記録する。
4. 配布物に入れるなら、[表示の一覧](../../THIRD_PARTY_LICENSES.md)と[表示を集める手順](../native/notices/README.md)を直す。
