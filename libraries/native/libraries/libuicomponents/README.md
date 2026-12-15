# libuicomponents

C17 の保持型 UI コアと、その上で動くボタン、チェックボックス、ラジオグループの試作です。

| CMake ターゲット | 公開ヘッダー | 担当 |
| --- | --- | --- |
| `uicomponents::core` | `<uicomponents/core.h>` | ID、親子ツリー、寿命、入力配信、フォーカス、クリップ、描画順、ポップアップ階層 |
| `uicomponents::tree` | `<uicomponents/tree.h>` | ツリー表示のモデル（項目、開閉、見えている行の一覧）。描画と入力は利用側 |
| `uicomponents::widgets` | `<uicomponents/widgets.h>` | ボタンの実行、チェックの切替、ラジオの排他選択と変更通知、テーマ付き描画 |
| `uicomponents::classic` | `<uicomponents/classic.h>` | 通常のテキストボタン、二値チェックボックス、ラジオ選択肢のクラシック風描画 |

ヘッダーは C と C++ で使えます。3つのライブラリと純 C テストには AppKit、Clay、Reskia、libwindowhost の依存がありません。

## 配置と再構築

[layout.h](include/uicomponents/layout.h) の `uic_layout` は、所有者が用意した `UicLayout` の木を2回たどります。親の残り寸法を上限として、葉の希望寸法と子の計測結果を親へ戻します。次に行と列の主軸を割り当て、絶対座標の `bounds` と表示範囲の `clip` を決めます。座標は左上原点の論理単位です。子のない項目は `UIC_LEAF` にします。入力の配列を呼び出し後に保持しません。

- `padding` は四辺の内側の余白、`gap` は隣接する子の間隔です。行・列の交差軸と `UIC_STACK` の子は余白の内側を満たします。
- 空きは `grow` の比で分配し、不足は最小寸法までに縮められる量に比例して配分します。最小寸法も収まらない場合は表示範囲で切り取ります。
- `scroll` を指定すると主軸を縮めず、`offset` を0から `scroll_limit` までの範囲に収めます。表示範囲が空の部品は入力や支援技術の対象から外します。
- [core.h](include/uicomponents/core.h) の `uic_move_before` は同じ親の中で順序だけを変えます。押下中やフォーカス中の項目を識別する ID は保持します。削除には `uic_remove` を使います。

[配置試験](tests/layout.c) に、スクロール、重なり順、入力途中の並べ替えと削除の実行例があります。

## ビルドとインストール

CMake 3.21 以降と C17 コンパイラーを使います。外部プロジェクトの C++ 試験には C++ コンパイラーも必要です。

```sh
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --parallel
ctest --test-dir build --output-on-failure
cmake --install build --prefix "$PWD/install"
```

インストール先のヘッダー、ライブラリ、CMake 設定を `find_package(uicomponents CONFIG REQUIRED)` で読み込み、用途に応じてターゲットをリンクします。独立した利用例は [tests/consumer](tests/consumer) にあります。

```sh
cmake -S tests/consumer -B build-consumer -DCMAKE_PREFIX_PATH="$PWD/install"
cmake --build build-consumer --parallel
ctest --test-dir build-consumer --output-on-failure
```

## クラシック風のボタン

`uicomponents::classic` をリンクすると、`widgets` と `core` も利用できます。既存の `app` ターゲットに組み込む場合の CMake 設定です。

```cmake
find_package(uicomponents CONFIG REQUIRED)
target_link_libraries(app PRIVATE uicomponents::classic)
```

`uic_button` で作成したボタンの ID と、利用側の `UicPainter` を渡します。

```c
#include <uicomponents/classic.h>

static void paint_button(UicContext *ui, UicId button, const UicPainter *painter)
{
    UicWidgetInfo info;
    if (uic_widget_info(ui, button, &info))
        uic_classic_paint_button(&info, painter);
}
```

描画先は `UIC_FILL_RECT` と `UIC_TEXT` を受け取り、各命令の `clip` を適用します。`bounds` と `clip` は同じ論理座標系にあり、描画先で座標原点と倍率を変換します。ラベルは中央揃えで、`font_family = NULL` と `font_size = 11` が渡ります。Producer の比較では描画先で製品と同じ `caption` フォントを解決します。

## クラシック風のチェックボックス

`uic_checkbox` で作成した部品を `uic_classic_paint_checkbox` で描きます。`measure_caption` は描画先が用意する関数で、描画と同じ書体・サイズでラベルの幅を論理ポイント単位で返します。

```c
#include <uicomponents/classic.h>

float measure_caption(void *context, const char *label, float size);

static void paint_checkbox(UicContext *ui, UicId checkbox, const UicPainter *painter)
{
    UicWidgetInfo info;
    if (uic_widget_info(ui, checkbox, &info)) {
        const float size = 11;
        const float width = info.entry.label
            ? measure_caption(painter->data, info.entry.label, size) : 0;
        uic_classic_paint_checkbox(&info, size, width, painter);
    }
}
```

描画アダプターは `UIC_STROKE_POLYLINE` を処理し、`points` の `point_count` 点を `line_width` の一本の折れ線として描きます。端はバットキャップ、継ぎ目はマイター結合です。点列は描画コールバック中に読み取り、各命令に `clip` を適用します。Producer では `Painter::stroke` に点列を渡し、`Painter::textWidth` と `UIC_TEXT` の両方で `Font::caption` と同じ文字サイズを使います。

## クラシック風のラジオ選択肢

`uic_radio_group` と `uic_radio_option` で部品を作り、各選択肢を `uic_classic_paint_radio` で描きます。排他選択、フォーカス、矢印キーによる移動、変更通知は既存のラジオグループが担当します。フォームの確定・取消しはホスト側で扱います。

```c
#include <uicomponents/classic.h>

float measure_caption(void *context, const char *label, float size);

static void paint_radio(UicContext *ui, UicId option, const UicPainter *painter)
{
    UicWidgetInfo info;
    if (uic_widget_info(ui, option, &info)) {
        const float size = 11;
        const float width = info.entry.label
            ? measure_caption(painter->data, info.entry.label, size) : 0;
        uic_classic_paint_radio(&info, size, width, painter);
    }
}
```

描画アダプターは `UIC_FILL_ELLIPSE` で外円・内円・選択点を、`UIC_TEXT` でラベルを、`UIC_FILL_RECT` でフォーカスの点線を描きます。各命令に `clip` を適用します。ホストは描画と同じ書体・サイズでラベル幅を測ります。Producer の比較では `Font::caption` の 11 pt を使います。

## macOS デモ

```sh
cmake -S . -B build-macos -DUICOMPONENTS_BUILD_MACOS_DEMO=ON
cmake --build build-macos --target uicomponents_demo
open build-macos/uicomponents_demo.app
```

日本語表示を確認する場合は、`open -n build-macos/uicomponents_demo.app --args --ja` で起動します。

1. **マウス** — `Include details` をクリックしてチェックを切り替え、`Summary` または `Full report` を選びます。`Apply` を押すと現在の選択内容と適用回数が下部に出ます。`Archived` は無効です。`Apply` の上で押して枠外までドラッグして離すと適用回数は増えません。
2. **キーボード** — Tab／Shift+Tab で有効な部品に移動します。ラジオの各有効項目もフォーカスできます。Space／Return でフォーカス中の部品を実行します。ラジオにフォーカスがあるときは矢印キーで有効な項目を巡回して選択します。Esc で押下中の入力を取り消します。
3. **アクセシビリティ** — macOS のアクセシビリティツリーで、チェックボックス、ラジオグループとその子、ボタン、および選択値・有効状態を確認できます。有効な部品の押すアクションはマウスやキーと同じ操作を実行します。VoiceOver を使う場合はフォームを移動し、各部品の読み上げと VO+Space での実行を確認します。

## ホストへの接続

- 部品は `UicContext` が所有し、親を削除すると子も削除されます。同じコンテキストでは ID を再利用しません。ライブラリは単一の UI スレッドから使います。
- ホストが論理座標で部品を配置し、ポインターとキーの押下・解放を渡します。入力先を失ったときは `uic_cancel_input` で押下を解除します。アクセシビリティには `uic_widget_info` の表示範囲と状態を公開し、押すアクションを `uic_activate` につなぎます。
- チェックとラジオの値を外部から設定するときは `uic_checkbox_set` と `uic_radio_select` を使います。これらは通知なしで値を反映します。ユーザー操作による変更は値を確定したあと、その場で一度通知します。選択済みラジオの再実行では通知しません。通知から部品やその親を削除できます。コンテキストの破棄は通知から戻ったあとに行います。
- ホストは `uic_widgets_paint` に `UicTheme` と描画アダプターを渡します。アダプターは描画コマンドを受け取り、各コマンドのクリップ範囲内に描きます。AppKit デモも同じ描画 API を利用します。

## 親子ポップアップ

パネルを論理ビューポート内のルートに置き、行はパネルの子として追加します。通常の部品と異なるホスト窓を使う場合も、同じ原点と倍率に換算してから渡します。

```c
UicId panel = uic_add(ui, (UicNode){.bounds = {120, 40, 200, 100}, .clip_children = true});
if (panel) {
    uic_set_visible(ui, panel, false);
    if (uic_open_popup(ui, anchor, panel)) {
        /* uic_visit と uic_inspect で描画、入力、AX の配置を参照する。 */
    }
}
```

子パネルの `anchor` には最前面のパネル内で表示中の行を渡します。`uic_visit` は通常の部品を先に、その後に開いた順のパネルを返します。入力先は `uic_hit` で後ろのパネルも含めて判定します。パネルは `UicEntry.parent` に起点を公開します。`uic_pointer` の範囲外の押下が階層全体を、`uic_key` の Esc が最前面パネルを閉じます。起点の削除・非表示・無効化・クリップも対応するパネルを閉じます。ホストは `uic_popup_depth` で変化を確認し、実ウィンドウを閉じます。ノードは `uic_remove` するか同じコンテキストで再利用できます。

## ライセンス

自作部分には [MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) を選べます。第三者の提供物にはそれぞれの条件が適用されます。[適用範囲](LICENSE)
