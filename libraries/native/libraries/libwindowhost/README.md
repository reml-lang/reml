# libwindowhost

macOS のビルドには `libcocoa::libcocoa` が必要です。単体で構成するときは、インストール済みの libcocoa を `CMAKE_PREFIX_PATH` から指定します。

`windowhost` は主窓と親付き補助窓を扱う C17 の静的ライブラリです。作成と表示、閉鎖の保留と決定、フォーカス要求、内容領域のサイズと表示倍率を公開 C API で扱います。

公開ヘッダーの [windowhost.h](include/windowhost/windowhost.h) は C と C++ から使えます。Objective-C と Objective-C++ では [macos.h](include/windowhost/macos.h) から AppKit の型付きハンドルも借用できます。`src/window_host.c` が状態と寿命を管理し、`src/platform.h` を介してOSの実装に接続します。

Win32バックエンドでは、アプリがDPI認識を設定し、GUIスレッドから `wh_win32_initialize` を呼び出してメッセージループを実行します。`wh_win32_window` はそのスレッドで閉鎖まで有効な `HWND` を返します。親窓と所有パネルの表示・最小化・復元、クライアント寸法、閉鎖は共通APIへ通知します。Windows 10以降を対象とします。Windows 11 ARM64（ビルド26100.1742）でARM64ネイティブとx64エミュレーションを実行し、所有パネル、寸法変更、最小化・復元、閉鎖取消しと子から親への閉鎖順を確認しました。 [Win32ヘッダー](include/windowhost/win32.h)

## macOS でのビルドとインストール

CMake 3.24 以上と macOS SDK（Xcode または Command Line Tools）が必要です。以下は macOS 14 以降のログインセッションで、リポジトリのルートから実行する例です。実窓試験は WindowServer に接続できるセッションで実行してください。

```sh
build="$PWD/build"
prefix="$build/prefix"
cmake -S . -B "$build" -DCMAKE_BUILD_TYPE=Release -DCMAKE_OSX_DEPLOYMENT_TARGET=14.0
cmake --build "$build"
ctest --test-dir "$build" --output-on-failure --no-tests=error
cmake --install "$build" --prefix "$prefix"
```

| CTest | 確認する範囲 |
| --- | --- |
| `window_host_lifecycle` | テスト用バックエンドを使う純 C 試験。親の表示・最小化への追従、フォーカス要求と通知の区別、倍率変更、閉鎖要求の重複・取消し・再要求、古い ID の拒否、子から親への閉鎖順を確認します。 |
| `window_host_macos_smoke` | `libcocoa` 経由で透明な実窓を作り、親子関係、内容サイズと倍率、閉じる操作から C コールバックへの配送、借用窓の閉鎖を確認します。 |
| `window_host_installed_package` | インストール先を移設し、C のみを有効にした独立プロジェクトを構成・リンク・実行します。二窓を表示する試験では、ホスト所有のビューを借用した内容ビューに取り付け、閉鎖の承認前に取り外します。子から親への閉鎖通知と借用ハンドルの失効も確認します。 |

## 別の CMake プロジェクトから使う

利用側で次のようにターゲットをリンクします。`windowhost::windowhost` がヘッダーの検索パスとリンクに必要な macOS フレームワークを伝えます。

```cmake
find_package(windowhost CONFIG REQUIRED)
target_link_libraries(my_app PRIVATE windowhost::windowhost)
```

純 C の最小プロジェクトは [tests/installed-consumer](tests/installed-consumer)、`libcocoa` で実窓を開く C サンプルは [tests/installed-native-consumer](tests/installed-native-consumer) にあります。インストールした接頭辞を利用側の構成時に渡します。実窓のサンプルはログインセッションで実行してください。

```sh
consumer="$(mktemp -d)"
for project in installed-consumer installed-native-consumer; do
    cp -R "tests/$project" "$consumer/$project"
    cmake -S "$consumer/$project" -B "$consumer/$project-build" -DCMAKE_PREFIX_PATH="$prefix"
    cmake --build "$consumer/$project-build"
    ctest --test-dir "$consumer/$project-build" --output-on-failure --no-tests=error
done
```

## ホストアプリと API の契約

- **UI スレッドとイベントループ**。macOS ではホストアプリがメインスレッドで `NSApplication` を初期化してイベントループを運転します。C API と借用ハンドルは同じメインスレッドで使います。ホストが確認シートの表示、文言、応答を担当します。
- **表示とフォーカス**。作成直後の窓は非表示です。補助窓の表示要求は保持され、親が非表示または最小化されると補助窓も隠れ、親の復帰時に再表示されます。`wh_window_request_focus` はキーウィンドウ化を AppKit に要求します。実際の状態は AppKit の通知を反映する `wh_state.focused` で確認します。
- **内容サイズ**。`wh_metrics` はタイトルバーを除く内容領域の論理サイズ、バッキング領域のピクセルサイズ、表示倍率を返します。変更は `WH_METRICS_CHANGED` で通知します。
- **閉鎖要求とコールバック**。閉鎖要求は `WH_CLOSE_REQUESTED` を同期配送します。応答まで同じ要求 ID が使われ、重複した要求ではイベントを再配送しません。取消し後の再要求には新しい ID が割り当てられます。決定済みの ID は `WH_STALE_CLOSE_REQUEST` になります。ハンドラーを登録していない窓は要求を即時承認します。
- **コールバック中の操作**。イベントの内容はコールバックの間だけ有効です。状態・サイズ・生存中のネイティブハンドルを参照でき、保留済みの ID も取得できます。`WH_CLOSE_REQUESTED` の処理中は、配送中の要求をその場で承認・取消しできます。これによって `WH_CLOSED` や `WH_STATE_CHANGED` が同期的に入れ子で届く場合があります。同じコンテキストの他の変更、窓の作成・破棄、確認シートの表示はイベントループに戻してから行います。
- **閉鎖と破棄**。親を承認または明示破棄すると、子孫の保留中の要求も終了し、子から親の順に閉じて `WH_CLOSED` を通知します。`wh_window_destroy` は開いている窓を確認なしで閉じ、その窓の C ハンドルを解放します。子を含む全ハンドルをそれぞれ一度ずつ破棄してから `wh_context_destroy` を呼びます。`userdata` は対応するハンドルの破棄が戻るまでホストが保持します。
- **借用ハンドルと内容の切り離し**。`wh_macos_window` と `wh_macos_content_view` は窓が生存している間だけ利用できます。閉鎖処理が始まると `nil` を返すため、保存したポインターの利用もその時点で終えます。ホストは内容ビューにサブビューを追加でき、ライブラリが窓、内容ビュー、デリゲートを管理します。ホスト所有の描画ビューや入力欄を後で再利用する場合は、閉鎖の承認または明示破棄の前に、対象の子孫も含めてビューを切り離し、編集や描画を停止します。シートを出している場合は応答処理を済ませてから閉鎖を承認します。閉鎖は `wh_window_request_close` と `wh_window_resolve_close` で管理し、破棄した C ハンドルには再アクセスしません。
- **既存の AppKit 親窓**。`wh_macos_palette_create` は、ホストが所有する `NSWindow` にボーダーレスのパレットを追加します。`wh_window_options.owner` には `NULL` を渡し、親窓は引数で指定します。親窓のデリゲートはホストが管理します。最小化ではパレットを一時的に隠し、復元すると直前の表示要求を反映します。親窓を閉じると子が閉じ、`WH_CLOSED` の後に `wh_window_destroy` でハンドルを回収します。ホストは親窓を解放する前に AppKit の閉鎖処理を行います。`wh_macos_set_content_origin` の座標は、主画面の左下を原点とする AppKit の画面ポイントです。閉鎖通知やキー状態の通知中に別の変更を行う場合は、イベントループへ戻してから実行します。
- **ホストが組み立てた子窓**。`wh_macos_attach_child` は、ホストが生成した非表示の子窓を親窓に関連づけます。先に子窓の `releasedWhenClosed` を `NO` にします。ホストは既存のビューとデリゲートを保持し、ライブラリは表示・前面化・親の閉鎖を扱います。AppKit側で子を閉じた場合も `WH_CLOSED` が届き、Cハンドルは呼び出し元が破棄します。

## Linux の Wayland

`-DWINDOWHOST_WAYLAND=ON` で構成します。C17、wayland-client 1.18 以降、wayland-protocols、wayland-scanner、libxkbcommon、linux/input-event-codes.h と pkg-config が必要です。API は [wayland.h](include/windowhost/wayland.h) を参照してください。

1. UI スレッドから `wh_wayland_initialize` を呼び、コンテキストと窓を作ります。`wh_window_set_shown` で表示を要求し、`wh_wayland_configured` が真になるまでホストが `wh_wayland_dispatch` を呼びます。
2. `wh_wayland_surface` と `wh_wayland_shm` を借りて描きます。出力先の倍率が変わったら共通のメトリクスで描き直します。フォーカスはコンポジターの通知で確定します。明示的なアクティブ化要求と小数倍率は未対応です。
3. 待機はミリ秒単位で、0 はポーリング、-1 は無期限です。別スレッドから `wh_wayland_wake` を使えます。外部の通知も待つ場合は `wh_wayland_dispatch_watching` に有効なファイル記述子を渡し、復帰後に `readable` を確認して呼び出し側で読み取ります。通知処理中も含め、復帰するまで記述子を閉じないでください。終了前に起床元を停止し、描画先を切り離してから窓とコンテキストを破棄し、`wh_wayland_shutdown` を呼びます。

共通入力は `windowhost::input` をリンクし、窓ごとに `wh_input_create` で登録し、窓を閉じる前に `wh_input_destroy` します。全窓で最初の `wl_seat`（第3版以降）を共有し、押下・解放、修飾キー、編集コマンド、ドラッグ、スクロールを通知します。`wh_input_take_focus` はキーボードのフォーカスが届くまで `WH_INVALID_STATE` を返します。独自のキー反復と領域別カーソルは未対応です。文字入力の確定は IME 側で扱います。単体試験には XKB の配列データも必要です。

`wh_wayland_text_input` は同じ座席とレジストリ、`zwp_text_input_manager_v3` の名前と版、対象の描画面を返します。いずれも借用です。キーボードの座席や入力サービスがない場合は `WH_INVALID_STATE` を返します。座席・サービスの消失と入力破棄の前に通知するため、通知中に IME の接続を解放してください。サービスの復帰後は改めて取得します。

## 自前描画ホストの入力（Windows）

`windowhost::input` をリンクし、GUI スレッドで `wh_input_create` に窓を渡します。借用 HWND に入力用サブクラスを1つだけ取り付けます。閉鎖前に `wh_input_destroy` で外します。ポインターは DPI から論理座標に変換し、ドラッグ中は捕捉します。ホイールの単位は行です。

編集コマンドがキーより先に通知されます。ゲームでキーを優先するときは `wh_input_set_key_priority` を真にし、`wh_input_set_key_release` で解放も登録します。反復は初期状態では OS の設定に従い、`wh_input_set_key_repeat` で開始までの時間と間隔を指定するとライブラリが反復します（IME が受け取るキーは OS の反復のままです）。キーの文字は補助情報で、本文の確定と変換は IME が担当します。`window_host_win32_input` が優先順、反復、解放、ドラッグ、ホイール、登録解除を試験します。

## 自前描画ホストの入力（macOS）

エディタのように内容を自分で描くアプリは、`windowhost::input` をリンクして [input.h](include/windowhost/input.h) を使います。`wh_input_create` は内容領域の最前面に透明な入力ビューを置き、キー、編集コマンド（`wh_command` と選択拡張の有無）、ポインター、ホイール、フォーカスを C のコールバックで通知します。1窓につき1つ作り、窓を閉じる前に `wh_input_destroy` します。

文字入力と変換中の文字列は IME 側が扱います。[macos_input.h](include/windowhost/macos_input.h) の `wh_macos_input_view` に IME ブリッジを束縛し、得たテキスト入力クライアントを `wh_macos_input_set_text_client` に渡すと、キーとマウスのイベントを先にクライアントへ送ります。このライブラリは特定の IME ライブラリに依存しません。

CTest の `window_host_macos_input` は、AppKit のセレクターから `wh_command` への対応を確認します。実キー入力と日本語変換はこの試験の範囲外です。現在 `find_package(windowhost)` の導入先利用試験は、`input` コンポーネントを対象にしていません。

## 二窓デモ

```sh
open "$build/Window Host Demo.app"
```

1. **Show panel** と **Hide panel** で補助窓の表示を切り替えます。**Focus panel** と補助窓の **Focus main window** でキーウィンドウを切り替え、主窓の最小化・復元に補助窓が追従することを確認します。
2. **Resize main window** または窓枠のドラッグで主窓をリサイズし、論理サイズ、ピクセルサイズ、倍率の表示を確認します。倍率の異なる画面がある場合は、窓を画面間で移動します。
3. 主窓の入力欄に文字を入れ、赤い閉じるボタンまたは **Request close** を押します。確認シートで **Keep Open** を選ぶと入力欄へ戻ります。再度閉鎖を要求して **Close** を選ぶと、補助窓と主窓が閉じ、デモが終了します。補助窓の赤い閉じるボタンはパネルを非表示にします。

## 初期実装の検証結果

macOS 15.8.3（arm64）で、クリーンな Release ビルド、CTest 全 3 件、インストールが成功しました。ログインセッションでの AppKit 実窓試験では 560 × 320 pt、1120 × 640 px、2.0 倍を確認しました。インストール先を移設した後も、別ディレクトリの C と C++ のプロジェクトから構成・リンク・実行できました。

macOSデモの GUI で、補助窓と主窓のフォーカス切り替え、確認シートでの取消し、入力内容とフォーカスの復帰、再要求を承認した際の終了を確認しました。主窓には 500 × 340 pt、1000 × 680 px、2.00 倍と表示されました。

インストール済みパッケージに対する外部 AppKit サンプルも、同じ macOS のログインセッションで合格しました。移設したパッケージを使う CTest は Unix Makefiles と Ninja Multi-Config の両方で通過しました。

## ライセンス

自作部分には [MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) を選べます。第三者の提供物にはそれぞれの条件が適用されます。[適用範囲](LICENSE)
