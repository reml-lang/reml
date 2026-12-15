# libtextlayout

UTF-8 の文字列を1行ずつ配置し、グリフ、改行位置、カーソル位置、選択範囲を求める。公開 API は [textlayout.h](include/textlayout/textlayout.h) にある。位置の指定には UTF-8 のバイト数を使う。

macOS では Core Text、Windows では DirectWrite と C++17、Linux では pkg-config と PangoFT2 1.50 以降を使う。CMake 3.24 以降で構築する。

```sh
cmake -S . -B ../build-textlayout
cmake --build ../build-textlayout
ctest --test-dir ../build-textlayout --output-on-failure
```

親からは `add_subdirectory` で追加し、`textlayout` にリンクする。[カーソル移動の例と試験](tests/cursor.c) では、結合文字の途中で止まらないことを確認する。同じエンジンの操作は一つのスレッドで行い、行をすべて解放してからエンジンを破棄する。

## ライセンス

自作部分には [MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) を選べます。第三者の提供物にはそれぞれの条件が適用されます。[適用範囲](LICENSE)
