# libdraw

Reskia の C API で矩形、線、画像、配置済みの文字を描く。公開 API は [draw.h](include/draw/draw.h) にある。座標は左上原点、色は乗算前の `0xAARRGGBB`。描画先には乗算済み RGBA8 のバッファまたは借用した Canvas を使う。

立体の描画は [scene.h](include/draw/scene.h) にある。GLES3 の関数表を受け取り、深度つきの専用の描画先に描いてから窓へ写す。Reskia には依存しない。

## 単独ビルド

CMake 3.24 以降と C17 を使う。隣に `libtextlayout` がない場合は `-DTEXTLAYOUT_SOURCE_DIR=...` で指定する。下の変数はそれぞれ Reskia の `capi/` があるディレクトリとビルド先を指す。

```sh
cmake -S . -B ../build-draw -DRESKIA_SOURCE_DIR="$RESKIA_SOURCE_DIR" -DRESKIA_BUILD_DIR="$RESKIA_BUILD_DIR"
cmake --build ../build-draw
ctest --test-dir ../build-draw --output-on-failure
```

[画素試験](tests/pixels.c) は窓を作らず、行幅と余白、色を確認する。Linux は Fontconfig 対応の Reskia、Windows は [DirectWrite 変換](src/directwrite.cpp) を組み込んだ Reskia とインポートライブラリが必要。実行時には共有ライブラリを検索できるようにする。

## 組み込み

親で `textlayout` と `reskia` ターゲットを用意し、`add_subdirectory` で追加して `draw` にリンクする。`gpusurface::gpusurface` と `ANGLE_INCLUDE_DIR` も用意すると [Ganesh 接続](include/draw/ganesh.h) の `draw_ganesh` を構築できる。

## ライセンス

自作部分には [MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) を選べます。第三者の提供物にはそれぞれの条件が適用されます。[適用範囲](LICENSE)
