# libuisurface

C17ライブラリ。レンダラーがCPUで作った画素を保持し、必要な範囲を既存のビューへ提示します。公開ヘッダーは `uisurface/uisurface.h`、静的CMakeターゲットは `uisurface::uisurface` です。

## 画素と描画先

- 左上原点の論理寸法と倍率を `uisurface_resize` に渡します。`uisurface_project` は左上端を切り下げ、右下端を切り上げ、結果をバッファ内にクリップします。
- `uisurface_update` に上から下へ並ぶsRGB・乗算済みRGBA8を渡します。部分更新の入力はクリップ後の矩形の左上から始まります。`NULL` の矩形で全面を更新できます。行の間のパディングは指定できます。入力は呼び出し中にコピーされます。
- 寸法または倍率が変わると世代が進みます。更新には描画を始めたときの世代を渡します。借用中の保持画像へのポインターは更新、リサイズ、破棄まで有効です。`uisurface_repaint` は保持画素からの再表示を要求します。
- メモリー描画先は呼び出しを直列化すれば任意のスレッドで利用できます。macOSでは `uisurface/macos.h` から借用した親ビューに取り付けます。子ビューの寿命はライブラリが管理し、マウス入力は従来のホストに届きます。操作と描画コールバックはメインスレッドで実行し、親ビューを破棄する前に `uisurface_detach` または `uisurface_destroy` を呼びます。描画コールバックでは新しい寸法に合わせて同期的に更新できます。コールバックが戻るまで接続と寸法を維持してください。

## ビルドとデモ

CMake 3.24以上が必要です。共通コアはOS SDK依存なしで構成できます。

```sh
cmake -S . -B "$BUILD_DIR/core"
cmake --build "$BUILD_DIR/core"
ctest --test-dir "$BUILD_DIR/core" --output-on-failure
```

macOS版は `libcocoa`（MIT）のコミット `5afc0bc2daed68620230f702a90c052d1b30e088` で確認しました。次のコマンドでは、そのインストール先を `LIBCOCOA_PREFIX` に設定します。

```sh
cmake -S . -B "$BUILD_DIR/macos" -DUISURFACE_MACOS=ON -DUISURFACE_BUILD_DEMO=ON \
  -DCMAKE_PREFIX_PATH="$LIBCOCOA_PREFIX"
cmake --build "$BUILD_DIR/macos"
ctest --test-dir "$BUILD_DIR/macos" --output-on-failure
open "$BUILD_DIR/macos/uisurface_demo.app"
```

「Patch」で56 × 36 ptを更新し、「Repaint」で全体を保持画素から再表示します。デモの表示は実ピクセル寸法、倍率、提示回数、最後に提示した矩形です。リサイズすると新しい寸法で描き直します。

インストール後は `find_package(uisurface CONFIG REQUIRED)` で同じターゲットを使います。検証用の [Cのみの利用プロジェクト](tests/consumer/CMakeLists.txt) には、パッケージのインストール先を `CMAKE_PREFIX_PATH` に指定します。macOS版では `libcocoa` のインストール先も指定し、`-DUSE_MACOS=ON` を追加します。

macOS 15.8.3 arm64で共通コア、macOS接続、移設した両パッケージをCTestで確認しました。メモリー描画先で1×／1.25×／2×、実窓で同一画面の1×／2×、矩形更新、再表示、リサイズ、閉鎖を確認しました。

Win32接続は `-DUISURFACE_WIN32=ON` で構成します。専用の描画用 `HWND` に取り付けると、GDIで `WM_PAINT` の無効矩形へ保持画素を提示します。ウィンドウの所有スレッドから操作し、DPI認識の設定とメッセージループはホストが担当します。Windows 10以降が対象です。Windows x64／ARM64向けのコンパイル・リンクと、ARM64向けの移設パッケージのリンクを確認しました。Windows 11 ARM64（ビルド26100.1742）でARM64ネイティブとx64エミュレーションを実行し、96 DPIの部分更新、再表示、合成、リサイズ・着脱を照合しました。 [Win32ヘッダー](include/uisurface/win32.h)
## Waylandの提示

Linuxでは `UISURFACE_WAYLAND=ON` を指定します。`uisurface/wayland.h` の `uisurface_wayland_attach` に `wl_shm` と、バッファ座標の無効化に対応する `wl_surface` を渡します。サーフェスのロール、configureへの応答、倍率とviewport、フレームのスケジュールはホスト側が管理します。ホストが非整数の倍率で提示するときは `wp_viewport` で論理寸法を指定できます。

`uisurface_wayland_present` は保持済みのRGBA8を `wl_shm` のARGB8888へ変換し、`wl_surface.damage_buffer` に更新矩形を渡します。共有メモリーバッファは2枚で、コンポジターから `wl_buffer.release` が届いたものを再使用します。2枚とも使用中のときはイベントを配送してから再試行できます。まだ描画されていない世代は `UISURFACE_STALE` を返します。描画先を破棄する前に `uisurface_detach` を呼びます。

`surface.wayland` は実際のWaylandクライアント・サーバー間で、1.25×の部分更新、解放待ちと再試行、周囲の画素保持、リサイズを照合します。試験のビルドには `wayland-server` も必要です。移設したパッケージの試験では `tests/consumer` に `-DUSE_WAYLAND=ON` を指定します。

## ライセンス

自作部分には [MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) を選べます。第三者の提供物にはそれぞれの条件が適用されます。[適用範囲](LICENSE)
