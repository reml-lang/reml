# libaccessibilitybridge

C17ライブラリ。自前描画のUIが持つ要素と操作を支援技術へ公開します。公開ヘッダーは `accessibilitybridge/accessibilitybridge.h`、共通コアの静的CMakeターゲットは `accessibilitybridge::accessibilitybridge` です。

## ツリー、通知、操作

- `ab_replace` はUTF-8の名前とノードをコピーし、ツリー全体を検証してから一括で置き換えます。IDの0は親なし・フォーカスなしを表します。削除したIDは同じ接続では再利用できません。子の順序は入力順です。
- 座標はホストビュー内の左上原点の論理点です。`ab_hit` はその座標から表示中の要素を返します。無効項目は取得やヒット判定の対象になり、操作要求は拒否します。非表示の親の子孫も非表示になります。チェック付きメニュー項目ではチェックの有無にかかわらず `AB_CHECKABLE` を指定します。
- `ab_request` は現在のID、可視性、状態、対応操作を照合してからコマンドを渡します。コマンドからツリーを更新できます。通知の受け手は更新済みの状態を参照できます。通知中の変更要求は拒否します。記録用バックエンドとネイティブ接続は1接続につき1個を選びます。
- 呼び出しは所有スレッドで直列化します。macOS接続ではメインスレッドで扱います。ネイティブアダプターはビューを保持し、OSから届く操作をメインキューに積みます。操作の配送時にIDと接続を再確認します。ウィンドウを破棄する前に `ab_macos_detach` で外し、最後にコアを破棄します。

```c
#include <accessibilitybridge/accessibilitybridge.h>

static bool command(void *context, ab_id id, ab_action action)
{
    bool *pressed = context;
    if (id != 2 || action != AB_PRESS) return false;
    *pressed = true;
    return true;
}

int main(void)
{
    bool pressed = false;
    const ab_node nodes[] = {
        {1, 0, "Workspace", AB_GROUP, {0, 0, 300, 200}, 0, 0},
        {2, 1, "Apply", AB_BUTTON, {12, 12, 100, 30}, 0, AB_PRESS}
    };
    ab_bridge *bridge = ab_create(command, &pressed);
    if (!bridge) return 1;
    if (ab_replace(bridge, nodes, 2, 1, 0) == AB_OK)
        ab_request(bridge, 2, AB_PRESS);
    ab_destroy(bridge);
    return pressed ? 0 : 1;
}
```

## ビルドとデモ

CMake 3.24以上が必要です。既定の構成は外部依存なしの共通コアと記録用バックエンドです。

```sh
cmake -S . -B "$BUILD_DIR/core"
cmake --build "$BUILD_DIR/core"
ctest --test-dir "$BUILD_DIR/core" --output-on-failure
```

macOS版は `libcocoa`（MIT）のコミット `2d02fe0c78bd881b0e81a8b42f4c78439860a56d` とAccessKit C 0.23.0（Apache-2.0またはMIT）で確認しました。公式ZIPのSHA-256は `dd2f84f51bea0bcf01270a7505b2b85a7945d40d703b6f479d64963accb4b95d` です。CMakeは展開したヘッダーとmacOS用静的アーカイブを個別のハッシュで検証します。再配布ではパッケージに含まれる `LICENSE-APACHE`、`LICENSE-MIT`、`LICENSE.chromium` を参照してください。次のコマンドでは `LIBCOCOA_PREFIX` にインストール先、`ACCESSKIT_PREFIX` に展開先を指定します。 [公式配布物](https://github.com/AccessKit/accesskit-c/releases/tag/0.23.0) · [ハッシュ](cmake/accesskit-pin.cmake)

```sh
cmake -S . -B "$BUILD_DIR/macos" -DACCESSIBILITYBRIDGE_MACOS=ON \
  -DACCESSIBILITYBRIDGE_BUILD_DEMO=ON -DCMAKE_PREFIX_PATH="$LIBCOCOA_PREFIX;$ACCESSKIT_PREFIX"
cmake --build "$BUILD_DIR/macos"
ctest --test-dir "$BUILD_DIR/macos" --output-on-failure
open "$BUILD_DIR/macos/accessibilitybridge_demo.app"
```

「Open Row Menu」またはTree上のEnterでメニューを開き、Sort optionsを実行すると子メニューが表示されます。EscでSort options、さらにEscで元の行に戻ります。Treeでは左右キーで展開・折りたたみを切り替えられます。

インストール後は `find_package(accessibilitybridge CONFIG REQUIRED)` でコアを使えます。macOS版では `COMPONENTS macos` を追加し `accessibilitybridge::macos` にリンクします。[Cのみの利用プロジェクト](tests/consumer/CMakeLists.txt) で同様に確認できます。macOS版の確認では `-DUSE_MACOS=ON` を指定します。

macOS 15.8.3 arm64で共通コア、記録用バックエンド、macOS接続、移設した両パッケージをCTestで確認しました。外部AXではTree、操作不能な項目、チェック変更、子メニュー、遅延操作の破棄とEsc後のフォーカスを照合しました。VoiceOverを稼働させて外部AXで子メニューを開くと、字幕がサブメニューを認識し、Esc後に親項目とTreeへ戻りました。VoiceOverのキー操作だけで無効項目に移動し、子メニューを開く操作は未確認です。

Macアダプターは、フォーカス先を含む階層のメニュー開閉と項目選択を `libcocoa` 経由でAppKitへ通知します。閉鎖はネイティブ要素の更新前に内側から、開く通知は更新後に外側から送ります。外部AXで親・子メニューを開いた順、2段階の閉鎖、親項目とTreeの行へのフォーカス復帰を確認しました。

`ab_macos_attach_canvas` を使うと `libcocoa` のキャンバスにネイティブのツリーを接続できます。外部AXで `AXDisclosing` の設定による展開・折りたたみ、再表示した子行の要素ID、親行・子メニューの `AXShowMenu`、無効項目の操作拒否、チェックマーク、Esc後のフォーカス復帰を確認しました。この接続がmacOSデモの既定です。

従来の `ab_macos_attach` はAccessKit接続を使い続けます。同じデモを `open -n "$BUILD_DIR/macos/accessibilitybridge_demo.app" --args --accesskit` で起動すると比較できます。AccessKit C 0.23.0では行の `AXShowMenu` を公開せず、`AXDisclosing` は書き込み可能な属性に含まれません。

### Win32のUI Automation

`ACCESSIBILITYBRIDGE_WIN32=ON` を指定し、AccessKit C 0.23.0の展開先を `CMAKE_PREFIX_PATH` に含めます。パッケージ利用側では `find_package(accessibilitybridge CONFIG REQUIRED COMPONENTS win32)` と `accessibilitybridge::win32` を使います。AccessKitの配布アーカイブをヘッダーとプラットフォームごとのハッシュで照合します。

ウィンドウを所有するスレッドで `ab_win32_attach` を呼び、接続が終わったら `ab_win32_detach` を呼びます。アダプターが `WM_GETOBJECT` に応じ、論理矩形を対象ウィンドウのDPIで変換します。UI Automationから別スレッドで届く操作はウィンドウのメッセージで所有スレッドへ戻し、IDと操作可否を再検証します。アダプター内の座標変換を利用するため、呼び出し元はウィンドウ内の論理点を渡します。

`accessibilitybridge_win32_test` は実ウィンドウを開き、別プロセスのUI Automationから役割、無効状態、DPIを反映した矩形、チェックの実行と更新後の状態を照合します。LLVM-MinGWでのx64ビルドをWindows 11 ARM64（ビルド26100.1742）のx64エミュレーションで実行し、96 DPIで照合しました。

### LinuxのAT-SPI

`ACCESSIBILITYBRIDGE_LINUX=ON` を指定し、AccessKit C 0.23.2の展開先を `CMAKE_PREFIX_PATH` に含めます。Linuxでは無効状態の修正を含むこの版の公式x86／x64アーカイブを固定します。インストール後は `find_package(accessibilitybridge CONFIG REQUIRED COMPONENTS linux)` と `accessibilitybridge::linux` を使います。 [公式配布物](https://github.com/AccessKit/accesskit-c/releases/tag/0.23.2) · [AT-SPIの無効状態の修正](https://github.com/AccessKit/accesskit/pull/788)

`ab_linux_attach` で接続し、ホストのイベントループで `ab_linux_event_fd` の読み取り可能状態を監視して `ab_linux_dispatch` を所有スレッドから呼びます。AccessKitの別スレッドのコールバックへ初回のツリーを渡し、操作は所有スレッドへの配送後にIDと状態を再検証します。Waylandではウィンドウ内の論理座標を渡します。切断・破棄の前にイベントループから監視対象を外します。

`ACCESSIBILITYBRIDGE_LINUX_EXTERNAL_TEST=ON` はlibatspiを使う別プロセスから、行の役割・矩形、無効項目、チェック変更、子メニューと終了後のフォーカスを取得します。試験にはlibatspiとGIOの開発ファイル、`dbus-run-session`、AT-SPIの利用者向けバスサービスが必要です。移設したパッケージの試験では `tests/consumer` に `-DUSE_LINUX=ON` を指定します。

## ライセンス

自作部分には [MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) を選べます。第三者の提供物にはそれぞれの条件が適用されます。[適用範囲](LICENSE)
