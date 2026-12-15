# libgpusurface

ANGLE の EGL で1アプリの描画コンテキストと窓ごとの描画先を管理する C17 ライブラリ。公開 API は [gpusurface.h](include/gpusurface.h) にある。macOS の Metal と Linux の Wayland 上の ANGLE Vulkan で実窓に提示した。Linux の Vulkan は Mesa のソフトウェア実装。Linux の物理 GPU と Windows の実窓は未検証。

## 所有と手順

1. OS の UI スレッドで `gp_open` に選定済みの EGL ライブラリの絶対パスを UTF-8 で渡す。Wayland では `gp_open_wayland` を使い、初期化から終了までホストが保持する `wl_display` を指定する。アプリ内でデバイスを共有し、EGL の初期化・終了を一か所で管理する。
2. `gp_attach` に窓ごとのネイティブな描画先（macOS では `CAMetalLayer`、Windows では借用した `HWND`、Wayland では初回 configure 後に作成した `wl_egl_window`）を渡す。ホストは取り外しまで描画先を生存させる。
3. `gp_begin` でコンテキストを現在のスレッドに設定し、物理寸法の一致を確認する。ゼロ寸法の `GP_SUSPENDED` と不一致の `GP_RESIZED` では描画を見送り、ホストから最新寸法を取得する。同じデバイスでは同時に一つのフレームだけを取得する。
4. 描画側は `gp_lookup` で GLES 関数を解決し、フレームバッファ0を使う。描画先変更時は外部の GL 操作によるキャッシュの不整合を避けるため、Ganesh の状態をリセットする。成功した取得1回につき `gp_finish` に提示または中止を一度指定する。コンテキスト喪失時は `GP_LOST` を返す。
5. 参照中の描画オブジェクトの解放後に `gp_detach`、全描画先を外したら `gp_close` を呼ぶ。`GP_BUSY` では子の利用を終えてからやり直す。解放中の EGL エラーは報告してハンドルを消費する。

macOS は [専用の接続関数](include/gpusurface_macos.h) で親ビューを借りる。`gp_metal_attach` で入力を遮らない子ビューを取り付け、`gp_metal_layer` に倍率と物理寸法を渡す。描画先を外してから `gp_metal_release` を呼ぶ。Ganesh が必要なときは別ライブラリ libdraw の `draw/ganesh.h` にある接続関数が `gp_begin` と `gp_finish` の対を管理する。`gp_bind` は終了時の提出完了を待つ場合にも使う。

## 単体試験

CMake 3.24 以降を使い、`ANGLE_INCLUDE_DIR` に `EGL/eglext_angle.h` があるディレクトリを指定する。親からは `add_subdirectory` で追加し、`gpusurface::gpusurface` にリンクする。

```sh
cmake -S . -B ../build-gpusurface -DANGLE_INCLUDE_DIR="$ANGLE_INCLUDE_DIR"
cmake --build ../build-gpusurface
ctest --test-dir ../build-gpusurface --output-on-failure
```

Unix 系向けの[ライフサイクル試験](tests/lifecycle.c)はテスト用 EGL を使うため GPU を必要としない。実窓への提示はホスト側で検証する。

## ライセンス

自作部分には [MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) を選べます。第三者の提供物にはそれぞれの条件が適用されます。[適用範囲](LICENSE)
