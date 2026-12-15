# libcocoa

libcocoa は、AppKit など、主に Objective-C や Swift での利用を前提に提供されている macOS の公開 API を、C のアプリケーションから使えるようにするライブラリです。

## 実装方針

- **C で実装できる機能は C でバインドします。** Objective-C の公開メソッドは、原則として `objc_msgSend` などのランタイム API で呼び出し、バインディングを C のソースだけで実装します。
- **ネイティブの寿命や呼び出し規約を扱う接続には、必要な範囲で Objective-C または Swift を使います。** ブロック、弱参照、デリゲート、入力プロトコルとの接続はライブラリ内部に置き、利用側には C API を提供します。
- **macOS 固有の C API も、利用側が必要とする分をバインドします。** CoreGraphics の描画や Darwin のファイル操作は C で接続します。

## 現在の対応範囲と計画

AppKitの起動・ウィンドウ・ビュー・コントロール、ペーストボード、非同期Open／Saveシート、テキスト入力とレイアウト、描画とアクセシビリティ、Darwinのファイル操作を提供します。新しいCの利用側では用途別のヘッダーから不透明ハンドルとCコールバックを使えます。

| 用途 | ヘッダー |
| --- | --- |
| 起動と終了の制御、保存確認、ウィンドウ・ビュー・コントロール | `interface.h`、`windows.h`、`views.h` |
| スタックの方向・間隔・子ビューの追加 | `appkit/stack_view.h` |
| ラベルと入力欄のグリッド配置 | `grid_view.h` |
| ビューの表示・不透明度・アクセシビリティ名と識別子 | `views.h` |
| 通常の入力欄のテキスト取得・設定、編集・確定通知、読み取り専用、入力例、全選択 | `entry.h` |
| 二つのビューの分割配置と区切り位置の復元 | `split_view.h` |
| ウィンドウの復元・対応ファイル・未保存状態・外観・副題、UTF-8 の設定保存 | `windows.h`、`preferences.h` |
| タブ表示、スクロール領域、ポップオーバー | `tab_view.h`、`scroll_view.h`、`popover.h` |
| 見出し付きの文字列一覧、行へのスクロールと複数行選択、ダブルクリック通知 | `table_view.h` |
| 検索欄・チェックボックス・ポップアップ・色見本 | `search_field.h`、`interface.h`、`popup_button.h`、`color_well.h` |
| スライダー・進捗バー・スピナー・容量の警告表示 | `slider.h`、`progress_indicator.h`、`level_indicator.h` |
| ステッパー・セグメント選択・日時ピッカー | `stepper.h`、`segmented_control.h`、`date_picker.h` |
| ファイル選択・クリップボード | `panels.h`、`pasteboard.h` |
| 画像のプレビュー・ファイルのドロップ・パスの階層表示 | `image_view.h`、`file_drop.h`、`path_control.h` |
| アプリの最近使ったファイルとファイル情報 | `recent_documents.h`、`file_info.h` |
| タイトル付きの枠・右クリックメニュー | `box.h`、`context_menu.h` |
| マスク入力・プレーンテキストの編集履歴 | `secure_entry.h`、`text_editor.h` |
| プレーンテキストの検索・選択・置換、UTF-8 ファイル入出力、表示設定と変更通知 | `text_editor.h` |
| URL の既定アプリを調べる・指定アプリで開く・ファイルを Finder で選択する | `workspace.h` |
| カスタム編集欄・IME入力 | `editor_view.h`、`text_input.h`、`text_layout.h` |
| 描画・アクセシビリティ | `canvas.h`、`drawing.h`、`raster_view.h` |
| ファイル記述子と排他的リネーム | `darwin_files.h` |

今後は、対象となる macOS API を棚卸しし、C アプリケーションでの用途と C からの呼び出し可否を確認したうえで、優先度の高いものから実装します。候補と実装順は [API の棚卸しとロードマップ](docs/api-roadmap.md) を参照してください。

候補の補充、調査、実装、検証を繰り返す手順と初回の作業範囲は、[C バインディングの継続開発計画](docs/binding-development-plan.md) にまとめています。

## システム要件

- macOS と macOS SDK
- CMake 3.16 以降
- C99 対応コンパイラ

## ビルド方法

```bash
cmake -S . -B build
cmake --build build
```

Apple Silicon と Intel の両方を含むユニバーサルバイナリを作るには、構成時に `-DCMAKE_OSX_ARCHITECTURES='arm64;x86_64'` を指定します。

## 使用方法

```c
#include <libcocoa/libcocoa.h>

int main(void) {
    id pool = NSAutoreleasePool_new();
    
    id app = NSApplication_sharedApplication();
    NSApplication_setActivationPolicy(app, NSApplicationActivationPolicyRegular);
    
    id mainMenu = NSMenu_createApplicationMenu("My App");
    NSApplication_setMainMenu(app, mainMenu);
    ObjC_release(mainMenu);
    NSApplication_finishLaunching(app);
    
    CGRect rect = CGRectMake(300, 300, 400, 200);
    id window = NSWindow_alloc();
    window = NSWindow_initWithContentRect(window, rect, 
        NSWindowStyleMaskTitled | NSWindowStyleMaskClosable, 
        NSBackingStoreBuffered, NO);
    
    NSWindow_setTitle(window, NSString_stringWithUTF8String("Hello libcocoa"));
    NSWindow_makeKeyAndOrderFront(window, nil);
    NSApplication_activateIgnoringOtherApps(app, YES);
    
    NSApplication_run(app);
    
    NSAutoreleasePool_drain(pool);
    return 0;
}
```

AppKit の操作はメインスレッドで行います。`alloc` と `init` で生成したオブジェクトは呼び出し側が所有します。たとえばアプリケーションにメニューを設定した後は、上の例のように `ObjC_release` で呼び出し側の所有分を解放できます。`NSWindow` は既定で閉じたときに AppKit が解放します。ボタンのターゲットは、ボタンがアクションを送る間は呼び出し側で保持します。

`NSAlert_runModal` は選択されたボタンに対応する `NSModalResponse` を返します。最初に追加したボタンの応答は `NSAlertFirstButtonReturn` です。`NSAlert_release` でアラートを解放できます。

起動完了の通知は `NSApplication_setDidFinishLaunchingCallback` で `NSApplication_finishLaunching` や `NSApplication_run` より前に登録します。ウィンドウが閉じる直前の通知は `NSWindow_setWillCloseCallback` で登録できます。コールバックと一緒に渡すコンテキストは登録中有効に保ち、解除する場合はコールバック引数に `NULL` を渡します。別のデリゲートが設定されているアプリやウィンドウへの登録は `NO` を返します。

通常の終了が確定したときの通知は、独自のアプリデリゲートと併用できる `NSApplication_addWillTerminateObserver` で購読します。メインスレッドで登録と解除を行い、購読中はコンテキストを有効に保ちます。解除には、返されたトークンを `NSApplication_removeWillTerminateObserver` に渡します。コールバック内でも解除できます。

### 別の CMake プロジェクトから利用する

```bash
cmake --install build --prefix "$PWD/install"
```

利用側の CMake 構成時に `CMAKE_PREFIX_PATH` へインストール先を指定し、対象の実行ファイルを `libcocoa::libcocoa` にリンクします。

```cmake
find_package(libcocoa CONFIG REQUIRED)
target_link_libraries(my_app PRIVATE libcocoa::libcocoa)
```

AppKitを使わずDarwin固有のファイル操作だけを使う場合は、`libcocoa::darwin_files` にリンクし、`<libcocoa/darwin_files.h>` をインクルードします。どちらのターゲットも `add_subdirectory` から同じ名前で使えます。サブプロジェクトのデモとテストは `LIBCOCOA_BUILD_EXAMPLES` と `LIBCOCOA_BUILD_TESTS` で設定します。

`raster_view.h` は既存ビューの背面に、不透明で入力を透過する描画ビューを追加します。コールバックは左上原点の論理寸法、バッキング倍率、無効矩形をメインスレッドで受け取ります。コールバックのコンテキストと親ビューが有効な間に描画ビューを取り外してください。`libcocoa_drawing_rgba8` は上から下へ並ぶsRGB・乗算済みRGBA8を呼び出し中にコピーし、指定した矩形へ提示します。

## プロジェクト構造

```text
libcocoa/
├── include/libcocoa/     # パブリックヘッダー
│   ├── common/          # 共通型とユーティリティ
│   └── appkit/          # AppKitラッパー
├── src/                 # 実装ファイル
├── examples/            # サンプルアプリケーション
├── docs/                # API の棚卸しと継続開発計画
├── standalone/          # 単独でビルドできるウィンドウの例
├── reference/           # Objective-C ランタイムの参考実装
└── tests/               # 基本動作のテスト
```

## サンプル

リポジトリのルートからサンプルを実行できます。

```bash
./build/examples/minimal_window
./build/examples/simple_window
./build/examples/button_example
./build/examples/button_options
./build/examples/label_options
./build/examples/stack_layout
./build/examples/layout_priorities
./build/examples/checkbox_options
./build/examples/window_details
./build/examples/window_zoom
./build/examples/grid_form
./build/examples/packing_slip
./build/examples/grid_layout
./build/examples/popup_choices
./build/examples/progress_meter
./build/examples/spinner_status
./build/examples/capacity_level
./build/examples/date_choice
./build/examples/path_components PATH
./build/examples/slider_progress
./build/examples/stepper_quantity
./build/examples/quantity_settings [PREFERENCES_DOMAIN]
./build/examples/segment_units
./build/examples/color_sample
./build/examples/image_preview IMAGE_PATH
./build/examples/system_symbol
./build/examples/image_zoom IMAGE_PATH
./build/examples/recent_preview.app/Contents/MacOS/recent_preview [IMAGE_PATH]
./build/examples/file_icon PATH
./build/examples/file_details PATH
./build/examples/drop_image
./build/examples/text_input
./build/examples/masked_entry
./build/examples/window_appearance
./build/examples/edit_history
./build/examples/text_selection
./build/examples/text_file PATH
./build/examples/editor_options
./build/examples/table_rows
./build/examples/table_style
./build/examples/search_rows
./build/examples/split_details
./build/examples/tabbed_views
./build/examples/scroll_landmarks
./build/examples/scroll_catalog
./build/examples/inset_view
./build/examples/pasteboard_text
./build/examples/pasteboard_files PATH [PATH ...]
./build/examples/open_location 'file:///Applications'
./build/examples/open_in_app APP_PATH ABSOLUTE_URL [ABSOLUTE_URL ...]
./build/examples/open_file
./build/examples/choose_save_path
./build/examples/file_sheets.app/Contents/MacOS/file_sheets
```

`minimal_window` は、アプリの起動完了時とウィンドウのクローズ時に端末へメッセージを出力します。ウィンドウを閉じた後は、アプリケーションメニューの Quit で終了できます。

`simple_window` は、Quit で終了すると、独自のアプリデリゲートと C の購読コールバックの両方から端末へメッセージを出力します。

`table_rows` は macOS 10.12 以降で C の UTF-8 文字列を Fruit の見出しが付いた1列の一覧に表示します。見出しをクリックすると、C コールバックが昇順と降順を切り替えます。Command を押しながらクリックすると離れた行を選べます。Print Selection は選択した複数行の文字列をまとめて取得し、行番号順に端末へ出力します。ダブルクリックではその行の文字列を出力します。Replace Rows は一覧を切り替えて選択を解除し、現在の総行数を表示します。Last Row は選択を保ったまま末尾へ移動し、表示中の行番号の範囲を示します。 Type to Select がオンなら、項目名の先頭を入力して行を選べます。

`table_style` は惑星一覧の行の高さ、交互の背景色、行間の区切り線を切り替えます。 Row Gaps で行の間に6ポイントの間隔を設けます。 Highlight Selection で選択行の強調表示を切り替えます。現在の選択はテキストでも確認できます。 macOS 11 以降では Inset Rows で行の左右に余白を設けます。 Row Separators と Tint Separators を併用して区切り線を着色します。 Require Selection を選ぶと、一覧に行がある間は選択を空にできません。 Alternate Row Colors を外して Tint Rows を選ぶとテーブルの背景を着色できます。

`search_rows` は検索欄に入力した文字列で一覧を絞り込みます。Search on Return をオンにすると、Return キーで検索を確定できます。 Recent Searches で、検索アイコンから確定済みの検索を選べます。 Keep Last Two は最近の検索を2件に制限します。

`masked_entry` は入力をマスクし、Check Entry で入力の有無を確認して欄を空に戻します。 Use Backup Code で入力欄の案内を切り替えます。

`label_options` は Selectable Reference で、ラベルの参照番号を選択できるようにします。Narrow Explanation は説明の希望幅を 350 pt と 220 pt の間で切り替え、Auto Layout が折り返しに必要な高さを更新します。Print Measured Heights は表示中の配置を保ったまま、同じ2つの幅で説明に必要な高さを標準出力へ出します。Limit to Two Lines は説明を最大2行に制限し、Last-Line Ellipsis は収まらない説明の最終行に省略記号を表示します。Highlight Reference は参照番号の色を変更します。Omit Start、Omit Middle、Omit End は、収まらない参照ラベルの先頭・中央・末尾のどこを省略するかを切り替えます。Wrap by Character は空白のない参照ラベルを表示幅に合わせて文字単位で折り返します。 Tint Explanation は説明ラベルの背景を着色します。 Center Explanation で説明を中央揃えにします。 Large Text はフォントの特性を保って説明の文字を大きくします。

`stack_layout` の Space After Heading は、見出し直後の間隔を 8 pt と 26 pt の間で切り替えます。Center Rows は幅の異なる行の中心を揃えます。 Heading Last は同じ見出しを末尾へ移動し、解除すると先頭へ戻します。 Show Pickup Window は集荷時間の行を表示・削除し、再び選択すると同じ行を戻します。 Read Row Order は現在の行数と、先頭にある項目を表示します。 Pad Rows は行の周囲に 16 pt の内側余白を付けます。 Equal Heights は行の高さを揃えて、ウィンドウ内の空間に配分します。 Align Text Baselines は文字サイズの異なる現在順序の表示とその見出しのベースラインを揃えます。

`layout_priorities` は Expand Reference で、2つのラベルのどちらに余った幅を割り当てるかを切り替えます。 ウィンドウを狭くしたとき、Keep Reference Visible で参照番号が収まる幅を優先できます。

`window_appearance` は対象ウィンドウの外観を System・Light・Dark の間で切り替えます。 現在の外観をウィンドウのタイトルにも表示します。 Window Shadow でウィンドウの影を切り替えます。 Tint Background で背景を着色します。 Hide Title でタイトル表示を切り替えます。 Drag Background を選ぶと背景の空き領域をつかんで移動できます。 Pin Window でドラッグを止めた状態でも Move Right から位置を変更できます。 macOS 11 以降では Title Bar Line がタイトルバーと本文の間に罫線を指定します。 Transparent Title Bar はタイトルバーの背景を透明にします。 Extend Content を選ぶとコンテンツビューがタイトルバーの下まで広がります。

`edit_history` は Undo・Redo とネイティブの検索バーを備えたプレーンテキストエディタです。Replace Selection は選択箇所を Replacement Text で置き換えます。

`text_selection` は選択が変わるたびに位置と長さを UTF-16 単位で表示します。Start of Text はカーソルを文頭へ移動します。 Show End は選択を保持したまま文末を表示します。 Preview Selection は選択中の文字列を別のラベルに表示します。

`window_zoom` は Toggle Zoom でウィンドウを AppKit の標準サイズに広げ、もう一度押すと元のサイズと位置に戻します。

`grid_form` は macOS 10.12 以降で、起動時にメール欄へフォーカスを合わせます。Preview Email は値を表示し、Selection Only では選択部分を表示します。Select Email と Select Domain は全文とドメインを選択し、Use Example Domain はドメインを置き換えます。Clear Form は値を消去します。Right Align、Review Only、Work Address では配置、編集可否、入力例を切り替えます。 Email Only は名前欄を一時的に折りたたみます。 Space Above Email でメール欄の上に余白を追加します。 Right Align Labels はラベル列だけを右揃えにします。

`text_file` は UTF-8 ファイルを編集します。Save で保存し、Reload で読み直せます。未保存の変更があるときは、ウィンドウを閉じる場合とアプリを終了する場合に、保存・破棄・キャンセルを選べます。

`editor_options` は折り返し・閲覧モードを切り替え、Text Size の矢印でフォントサイズを調整します。 Check Spelling で入力中のスペルチェックを切り替えます。 Correct Spelling は自動修正を独立に設定します。 Smart Punctuation は引用符とダッシュの自動置換を切り替えます。 Roomy Text で本文の左右と上下に余白を設けます。 Proportional Font は現在の文字サイズのまま Helvetica と等幅書体を切り替えます。 Colored Text で本文の文字色を切り替えます。 Check Grammar で文法チェックの設定を切り替えます。 Text Replacement でユーザー辞書による置換の設定を切り替えます。 Smart Spacing で編集時の空白調整の設定を切り替えます。 Automatic Completion で自動補完の設定を切り替えます。 Color Caret でキャレットに色を設定します。 Warm Background で本文の背景に色を設定します。 Center Text は本文全体を中央に配置します。 Search While Typing で入力中の検索の設定を切り替えます。 Find で検索バーを開きます。

`split_details` は一覧と選択行の詳細を左右に並べます。Center Divider は区切りを中央に戻し、Read Divider は現在位置を割合で表示します。Wide Divider で太い区切りに切り替えられます。Stack Panes で上下に並べ替えます。区切り位置とウィンドウの位置・大きさは次回起動時に復元されます。 English Names は選択を保って一部の行名を英語に切り替えます。 Keep List Size はウィンドウのリサイズ時に一覧ペインの寸法を優先して保ちます。 Hide List と Read Pane Status は一覧ペインを折りたたみ、現在の状態を表示します。 Set Divider to 96 pt は分割の位置をポイントで指定します。 Read Divider Range は分割位置の可動範囲を現在のウィンドウ寸法で表示します。

`tabbed_views` は一覧とノートをタブで切り替え、現在のタブを画面に示します。Long Tab Titles で表示中のタブを選び直さずに、タイトルを切り替えられます。 Tabs Below でタブを下部に移します。 Add Preview で既存の選択を保ったまま Preview タブを追加できます。 Close Preview で追加したタブを閉じます。 Shorten Tab Labels は長いタブ見出しの省略表示を許可します。 Compact Tabs でタブ見出しを小型表示に切り替えます。

`packing_slip` は macOS 10.12 以降で、Use Alternate Station を選ぶと梱包票の作業場所を別の表示に差し替えます。 Align Quantity to End は数量のセルだけを列の末尾に揃えます。 Show Shipping Method は梱包票の途中に配送方法の行を追加・削除します。 Shipping First は配送方法を先頭に移します。 Show Item Code は品目コードの列を途中に挿入し、解除すると取り除きます。 Code After Item はコードの列を品目名の後ろに移します。 Packing Summary の見出しは2列分のセルを結合して中央に表示します。 Center Values は個別に配置を指定したセルを保ち、それ以外の値を中央に配置します。 Align Quantity Baselines は数量のラベルと数値のベースラインを揃えます。

`grid_layout` は macOS 10.12 以降でフォームを表示します。Hide Labels でラベル列を折りたたみ、入力値を保持したまま表示を戻せます。 Space Around Fields は入力欄の列に余白を加えます。 Wide Label Column はラベル列を固定幅にします。 Tall Email Row はメール欄の行を高くします。 Tall Email Row と Center Email Vertically を併用すると、高くした行の中央にメール欄を移動できます。 Roomy Layout でフォーム全体の行間と列間を広げます。

`scroll_landmarks` は Show Start と Show End で長いビューの先頭や末尾に移動し、文書座標で表示位置と寸法を示します。Horizontal Bar と Vertical Bar ではスクロールバーを個別に切り替えます。 Show Border で枠線を切り替えます。 Auto Hide Bars は文書が収まる方向の従来型スクロールバーを隠します。 Fill Background でスクロール領域の背景を切り替えます。 Show Middle は文書座標で指定した位置に移動します。 Overlay Bars でスクロールバーを文書に重ねます。 Inset Bars でスクロールバーの上下に余白を追加します。 Inset Content はスクロール内容全体の縁に余白を設けます。 Larger Line Steps は矢印キーによるスクロールの移動量を変更します。 Keep Page Context はページ送りで直前の内容を一部残します。 Warm Paper はスクロール領域の背景を着色します。 Overlay Bars と Light Knobs を併用すると、つまみの色が明るくなります。

`button_options` は Show Action Icon で Apply Filters ボタンにシステムシンボルを付け外しします。シンボルの表示には macOS 11 以降を使用します。 Icon After Title はアイコンをタイトルの前後に配置します。 Tint Action Border は対応する外観で操作ボタンの枠を着色します。 Hide Action Border はボタンの枠を隠します。 Toolbar Style はツールバー向けと標準の押しボタンの枠を切り替えます。 Hide Action Border と Tint Borderless Action を併用すると、文字とテンプレート画像を着色します。 Keep Icon with Title は幅広い操作ボタンでアイコンを文字のすぐ隣に置きます。 Include Archived は一部・全件・なしの3状態を表示します。 Start Preview と Stop Preview は1つのトグルボタンのオン・オフを切り替えます。 プレビューのトグルボタンには、開始と停止で別のアイコンを表示します。

`checkbox_options` は Show Details で詳細ラベルの表示を切り替え、Dim Details でラベルを半透明にします。Reset Options または Return で初期状態に戻します。 Compact Controls でチェックボックスとリセットボタンを小型表示にします。 Heading Below でグループ見出しを下辺へ移動します。 Wide Margins でグループ内の余白を広げます。 Print Heading で見出しを印刷用に変更します。

`window_details` はポップオーバーにウィンドウのコンテンツサイズを表示します。Show Below で配置を Details ボタンの右側から下側へ切り替えます。Keep Details Open を選ぶと、Close Details で閉じるまで表示します。 Animate Details で開閉時などのアニメーションを指定できます。 Larger Details は開いているポップオーバーの幅と高さも切り替えます。 Anchor to Left Side は Details ボタンの左寄りを表示位置の基準にします。 Summary Only を選ぶと、次に Details を開いたときに概要用の内容を表示します。

`popup_choices` はポップアップで項目を選ぶと、番号とタイトルを表示します。同じタイトルの項目も番号で区別できます。Coffee Available で Coffee を選択できるかを切り替えます。 Long Coffee Title で Coffee のタイトルを切り替えます。 Add Tea で Herbal Tea を追加できます。 Remove Tea で追加した選択肢を削除します。 Insert Matcha は一覧の途中に同じ表記の選択肢を追加し、選択済みの項目を保持します。 Coffee Description は Coffee メニュー項目に補足を付けます。 Choose Matcha 102 は整理番号を使って同じ名前の項目を区別します。 Hide Coffee は一覧からコーヒーを隠し、同じ ID のまま元に戻します。 Prefer Right はメニューを開く位置の優先方向を右側にします。

`progress_meter` は Advance で進捗バーを25%ずつ進め、Reset で0%に戻します。 Working は処理中のアニメーションを表示し、解除すると直前の進捗に戻ります。

`spinner_status` は同じボタンでスピナーを開始・停止し、ボタンのタイトルが Start と Stop の間で切り替わります。Show When Stopped で停止中も表示するかを切り替えます。 Command–R でも開始・停止できます。 Small Spinner で動作中の表示サイズを小型にできます。

`capacity_level` は Apply Usage で使用量を反映します。Earlier Warnings は警告と危険のしきい値を70%・90%から55%・75%に下げます。 Show Scale で使用量に目盛りを添えます。 macOS 10.13 以降では Custom Colors で通常・警告・危険の色を切り替えます。

`date_choice` は起動時から7日間の範囲で日時を選べます。日時を確定すると、対応する UTC を表示します。Date Only で日付だけの編集に切り替え、Calendar でカレンダー表示に切り替えられます。 UTC Display でピッカーの表示を UTC に切り替えても、選択した日時と選択範囲は維持されます。 British Format で日付の書式を英国式に切り替えます。 Japanese Calendar で日時ピッカーの暦を和暦に切り替えます。 Flat Field で日時入力欄の枠を隠します。

`path_components` はファイルパスを階層ごとに表示します。任意の階層をクリックすると、その構成要素のパスを表示します。 Show Path を外すと URL を消去し、パス未選択の案内が表示されます。 Path Menu では同じ階層をポップアップで表示します。

`slider_progress` はスライダーの目盛りで 0・25・50・75・100 を選ぶと、進捗バーと割合が更新されます。 Limit to 50% をオンにすると、範囲が 0・25・50 に変わり、現在値が上限内に収まります。 表示中の目盛りは Ticks に一覧表示します。 Vertical Slider で同じ目盛りを縦向きに配置します。 Colored Track は対応する外観でスライダーの塗り色を切り替えます。 Ticks Above / Left で AppKit の目盛りの配置を指定します。

`stepper_quantity` は上下の矢印で数量を増減します。Wrap at Limits は範囲の端を越えたときの回り込みを、Repeat While Held は矢印の長押しによる連続増減を切り替えます。 Step by Two で次の操作から数量を2ずつ増減します。 Limit to Three は数量の上限を3にし、現在値が上限を超えていれば補正します。

`quantity_settings` は数量を変更するとウィンドウに未保存状態を表示し、Save で設定を保存するとその表示を解除します。

`segment_units` は cm と in で同じ長さを表示します。Metric Only をオンにすると cm が選ばれ、in を選べなくなります。macOS 10.13 以降ではポインターを各項目に重ねると単位の正式名が表示されます。 Adjust Length の − と + は押したときに長さを増減します。 Full Unit Names で単位名の表示を切り替えます。 Wide Units で単位セグメントを同じ幅に揃えます。 Equal Segments はmacOS 10.13 以降で自動寸法のセグメントを同じ幅にします。 Separate Units はセグメントを独立した枠線で表示します。 Tint Selected Unit は選択中の単位に色を指定します。 cm を長押しすると Reset Length で元の長さに戻せます。 Menu Arrow は cm にメニューの矢印を表示します。

`color_sample` は色見本からカラーパネルを開き、選んだ色の sRGB RGBA 成分をその場で表示します。 macOS 14 以降では Allow Opacity でカラーパネルに透明度の調整を表示するか選べます。

`image_preview` は指定したローカル画像を表示します。Fit はアスペクト比を保って表示枠に収め、Actual Size は画像本来のポイント寸法で表示します。画像の右クリックメニューでは現在の表示方法が無効になり、別の表示方法を選べます。Descriptive Menu でメニューの項目名を詳しくします。Photo Frame は画像の枠を切り替え、Align Top Left は画像を左上に寄せます。Animate GIF で GIF の自動再生を切り替えます。タイトルバーからパスを参照でき、Show in Finder でファイルを Finder で選択できます。 Show Thumbnail は読み込み済みの画像をコピーして別の小さいプレビューに表示します。 Shrink Only は小さい画像を等倍で表示し、枠からはみ出す画像だけを縦横比を保って縮小します。 Stretch は幅と高さを独立して伸縮し、画像を表示枠全体に広げます。

`system_symbol` は macOS 11 以降でシステムの星のシンボルを表示します。Filled Star で輪郭と塗りつぶしを切り替えます。 Gold Tint でシンボルの表示色を変更します。 Large Symbol で 44 pt と既定のシンボルサイズを切り替えます。

`image_zoom` はスクロール領域内の画像を Zoom In で最大4倍まで拡大し、Reset Zoom で元の倍率に戻します。Lock 4:3 Window は手動リサイズ時の比率を固定します。Limit Window Size を選ぶと、Enlarge Window で拡大する際もコンテンツ寸法が640×480ポイント以内に収まります。 16 pt Resize Steps は手動リサイズの刻みを16ポイントに設定します。 Zoom Near Left は表示中の左寄りの点を基準に拡大します。 Fit Center は文書中央の領域が収まる倍率へ変更します。 Pinch to Zoom のチェックを外しても拡大ボタンは使えます。 Free Pan を選ぶと斜め方向のスクロールを AppKit が一方向に絞りません。

`recent_preview` は開いた画像をアプリの履歴に登録します。引数なしで起動すると、履歴から画像を選んで Reopen で開けます。ローカルでビルドした未署名のアプリを Rosetta で検証する場合は、`codesign --force --sign - build/examples/recent_preview.app` でアドホック署名してから起動できます。

`scroll_catalog` は Show Dispatch Schedule で、同じスクロール枠に在庫一覧と発送予定を切り替えて表示します。 Zoom Catalog と Measure Viewport で、表示枠の大きさと拡大中に見える文書上の範囲を比較できます。 Document Top と Document Bottom は横の位置を保ったまま文書の上下に移動します。 Stop Vertical Bounce は縦方向で文書の端を超えて跳ね返る動作を無効にします。 Use Custom Margins は手動のコンテンツ余白に切り替え、解除すると AppKit の自動調整に戻します。 Show Scrollbars はオーバーレイ形式に切り替えてスクロールバーを一時表示します。 Estimate Frame は 320 × 180 pt の表示領域を確保するのに必要な、枠線と標準スクロールバー込みの寸法を表示します。

`file_icon` はファイルやフォルダに対応するシステムアイコンを表示します。

`file_details` はファイルの種類と、通常ファイルの場合はバイト数を表示します。macOS 11 以降ではタイトルバーの副題に表示し、それ以前はウィンドウ内に表示します。Refresh で変更を読み直せます。

`drop_image` は Finder などからプレビュー領域にドロップしたファイルのうち、最初に読み込めた画像を表示します。

`inset_view` は `libcocoa_view_attach_inset` で一覧をウィンドウの内側に配置します。ウィンドウをリサイズしても、上・右・下・左の余白はそれぞれ 24・32・40・16 ポイントです。関数自体は macOS 10.11 以降、一覧を使うサンプルは macOS 10.12 以降で実行できます。

`pasteboard_text` は引数なしで専用のペーストボードに日本語・絵文字・改行を含むテキストを書き、読み戻して端末に出力します。`pasteboard_text copy "文字列"` はシステムのクリップボードを置き換え、`pasteboard_text paste` は保存されたプレーンテキストをそのまま出力します。

`pasteboard_files` は指定したパスをファイル URL として専用のペーストボードに書き、同じ順序で読み戻します。

`open_location` は引数に指定した絶対 URL を既定のアプリで開きます。`libcocoa_workspace_open_url` に渡す URL は `libcocoa_url_from_string` または `libcocoa_url_from_path` で作成できます。サンプルの終了コードは成功時に 0、開けなかった場合に 1 です。`--handler` を付けると、起動せずに既定アプリのパスを出力します。

`open_in_app` は macOS 10.15 以降で、指定したアプリに一つ以上の URL を渡し、完了コールバックの結果を終了コードで返します。

`text_input` は編集欄と Print ボタンを横向きの `NSStackView` に並べます。ウィンドウの幅を変えると編集欄も伸縮し、Print ボタンを押すと入力値を端末に出力します。スタックの生成と子ビューの追加は macOS 10.11 以降、ラベルと編集欄の生成は macOS 10.12 以降で使えます。`NSControl_stringValue` が返す文字列と `NSString_UTF8String` が返す UTF-8 バイト列は借用値です。呼び出した範囲を超えてバイト列を保持する場合はコピーします。

`open_file` はファイルを一つ選び、選択したパスを端末へ出力します。最初の引数で開始フォルダを指定できます。`NSSavePanel_runModal` が `NSModalResponseOK` を返した場合に、`NSSavePanel_URL` から借用 URL を取得します。macOS 10.9 以降では `NSURL_getFileSystemRepresentation` でパスを呼び出し側のバッファへコピーできます。

`choose_save_path` は保存先を選び、確定したパスを端末へ出力します。第1引数に開始フォルダ、第2引数に初期ファイル名を指定できます。パネルが `NSModalResponseOK` を返すと、`NSSavePanel_URL` から保存先の借用 URL を取得できます。ファイルの書き込みは、その URL を受け取った利用側が行います。

`file_sheets` は C から親ウィンドウに Open／Save シートを非同期に表示します。Open はファイル、Choose Folder はフォルダを選択できます。Show Hidden Files で隠しファイルを一覧に含めます。引数で開始フォルダを指定できます。選択したパスまたはキャンセルを画面と端末に表示します。Save で受け取ったパスへの書き込みは利用側が行います。

`preference_text DOMAIN KEY VALUE` は指定した設定領域に文字列を保存します。`preference_text DOMAIN KEY` は読み出し、`preference_text --remove DOMAIN KEY` はその設定を削除します。

## テスト

テストを有効にしてビルドすると、メニュー、ウィンドウ、ボタンの生成、ボタンのアクション、アラートの戻り値をウィンドウを表示せずに確認できます。アプリとウィンドウのライフサイクルについては、コールバックへの通知、登録の入れ替えと解除、既存デリゲートの保持を確認します。

ファイルパネルの生成テストは、macOS のファイルダイアログ用サービスへ接続できるデスクトップセッションで実行します。

```bash
cmake -S . -B build -DLIBCOCOA_BUILD_TESTS=ON
cmake --build build
cd build
ctest --output-on-failure
```

## ライセンス

詳細は [LICENSE](LICENSE) ファイルを参照してください。
