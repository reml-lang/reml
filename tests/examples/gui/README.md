# Reml のデスクトップ GUI と 2D ゲーム

[ビルドと起動](#実行) ・ [Linux の Wayland での検査](../../../libraries/native/tests/README.md#high-wayland) ・ 操作の比較と実測値

| やりたいこと | 高水準の例 | 使うライブラリ | 手動制御の例 |
| --- | --- | --- | --- |
| ボタンの有効状態と価格を更新する | [星の劇場](tickets_high.reml) | `Gui` | [窓と通知を直接扱う版](tickets.reml) |
| 編集中の内容をキーで追跡する | [メモ](notes.reml) | `Gui` | — |
| 画像と任意の描画を重ねる | [重ね描画](layers.reml) | `Gui` と `Draw` | — |
| 立体を描き、親子関係で動かす | [三角形](triangle.reml)、[輪](torus.reml)、[太陽系](solar.reml) | `Scene3d` と `Game` | — |
| 3D モデルのファイルを表示する | [glTF の家](model.reml) | `Scene3d` と `Game` | — |
| 押したときに見えていた位置で得点を計算する | [タイミング](timing_high.reml) | `Game` と `Draw` | [固定更新を直接扱う版](timing.reml) |

GUI の基本操作を一つずつ試すには、[カウンター](basics/counter/README.md)（ボタン）、[あいさつ](basics/greeting/README.md)（入力欄）、[海辺の風景](basics/landscape/README.md)（キャンバス）を参照してください。

ゲームの入力を個別に試すには、[五つの灯り](games/lanterns/README.md)（一押し）、[星を集めよう](games/star_catch/README.md)（長押し）、[夕日を撮ろう](games/sunset/README.md)（押したときの表示）を参照してください。

## 高水準版で共通の規則

- 固定位置の部品で `key` を省くと表示順の1から始まる番号を使う。明示した0も同じ意味になる。繰り返し生成する行にはデータに由来する一意の正のキーを指定する。固定行の自動番号と重ならない範囲を使う。重複すると表示前にエラーになる。
- 窓の既定値は `identifier: "dev.reml.gui"`、`renderer: GuiRenderer.Auto`、`can_close: model => true`。`can_close` は閉鎖要求のたびに現在のモデルを受け取る。偽なら閉鎖を取り消して待機に戻る。
- `Gui.run` は終了値を返す。`Gui.start` にすべての引数を渡すと `Result<(), GuiError>` を直接受け取れる。処理と解放の両方が失敗したときは先に発生したエラーを返す。すでにホストが待機を担当する IDE への埋め込みには低水準 API を使う。

低水準版の2例は [`reml-profile-gui` の公開 API](../../../runtime/profiles/gpu-gui/reference.md#profilegui) だけを使う。`GuiProfile` はパッケージの解決時に与える別名。`text`、`button`、`view`、`advance` などは例の中で定義した関数。

## [星の劇場](tickets.reml)

「増やす」を3回押すと、1枚800円から、2枚1,600円、3枚2,400円、4枚2,800円に変わる。4枚で「増やす」が無効になり、割引の行が現れる。「減らす」で3枚に戻すとその行が消える。

- `view` は表示する部品を組み立てる。リストの [`when`](../../../spec/values/expressions.md#list-items) で行を省略しても、他の部品のキーは変わらない。
- `update` は部品のキーから次の枚数を求める。操作は `Activated` でだけ数え、`Redraw` は表示だけを更新する。
- `Gui.receive(events, -1)` は通知を待つ。静止中に毎秒何十回も価格を計算する必要はない。

## [タイミング](timing.reml)

黄色い四角が緑の帯に完全に入ったときに空白キーを押す。得点が1増え、四角は左から再出発する。

- 横位置の判定には、描画と同じ `target()` と `block(x)` を使う。左端が136〜172なら成功する。
- `shown` は最後に提示を要求した位置。`x` は更新中の位置。`shown` を使うと、まだ描いていない位置で入力を判定せずに済む。実際にモニターに表示された時刻の測定は含まない。
- `frame.updates` は1/60秒刻みの更新回数。この例は等速なので、複数回分を加算と剰余でまとめて計算できる。衝突や加速度を扱うときは [星のゲーム](../../../tools/reml/tests/fixtures/graphics/system-game.reml) のように1回ずつ更新する。`frame.draw` が真のときだけ描く。

## [星の劇場の高水準版](tickets_high.reml)

[Reml ライブラリ](../../../libraries/packages/reml-gui/gui.reml) の `Gui.run` が窓の生成、待機、再描画と解放を受け持つ。アプリ側は `Column` で画面全体を一つの `View<Msg>` として返す。`Row` の二つのボタンの間に `Spacer()` を置き、窓幅に応じて間隔を伸縮させる。`Button` の `on_press` には `Msg` の値を渡す。`enabled` は省略すると真になる。最初の例と同じ計算と割引を使い、ボタンの番号をアプリで解釈する処理を省いた。

## [メモ](notes.reml) と [重ね描画](layers.reml)

メモでは `for` で生成した行を追加し、入力した後に並べ替えや絞り込みを試せる。`TextField` に行の識別子から作ったキーを指定し、`Scroll` 自体にも固定キーを渡す。`Edited` は確定本文が変わったときだけ届く。未確定文字と選択範囲は窓側で管理する。削除した行のキーは再利用しない。

重ね描画では `Image` と `CanvasView` に代替ラベルを付ける。`CanvasView` の関数は部品左上を原点とする `&write Canvas` を一時的に借り、[Draw](../../../libraries/packages/reml-draw/draw.reml) の命令を記録する。描画が失敗したフレームは提示しない。

## [タイミングの高水準版](timing_high.reml)

[Game.run](../../../libraries/packages/reml-game/game.reml) は既定で毎秒60回、1回の受信につき最大5回更新する。空白キーとパッドの決定を同じ `.Decide` に割り当てる。`Game.at_press` で最後に提示した表示を参照するため、計算上の位置がすでに帯を越えていても、押したときに帯の中なら成功する。同じ得点の表示からは一度だけ加点できる。

<a name="立体の作例"></a>

## [三角形](triangle.reml)、[輪](torus.reml)、[太陽系](solar.reml)、[glTF の家](model.reml)

[reml-3d](../../../libraries/packages/reml-3d/README.md) で場面の値を作り、`Game.run` の `draw` で描く。GPU で描ける macOS arm64 の窓が必要。

- 三角形は最小の例。輪は光と反射を確かめられる。
- 太陽系は、公転を親子関係だけで表す。小惑星の1,000個は同じ立方体で、`for` で並べたノードを描く側がまとめる。空白キーで表示を切り替える。
- glTF の家は、作業フォルダーの [model.gltf](model.gltf) を読む。空白キーを押している間、速く回る。ファイルを読む権限が要るので、ビルドに `--capability io.fs.read`、起動時の `REML_LAUNCH_CAPABILITIES` に `io.fs.read@stable` を加える。別のファイルに置き換えると、そのモデルを表示する。

## 実行

macOS arm64 のデスクトップで、[実窓の開発環境](../../../docs/guides/runtime/gui.md#開発機で実行する) と GUI を組み込んだランタイムを使う。`system` 提供元を選び、[公開 AOT 試験と同じパッケージ解決情報](../../../tools/reml/tests/profile_gpu_gui.rs) を用意する。[ビルド補助](../../../tools/reml/examples/gui_build.rs) を使うと解決ファイルを自動生成できる。リポジトリ直下で `REML_FRONTEND`、`REML_BACKEND`、`REML` をビルド済みコマンドの絶対パスに設定する。未指定なら各開発用の `target/debug` を使う。`W` は実窓の環境準備に使った作業先。出力ディレクトリには毎回新しい名前を指定する。

```sh
export REML_RUST_RUNTIME_PATH=$(python3 -c '
import json, sys
[lib] = [p for a in map(json.loads, open(sys.argv[1]))
         if a.get("target", {}).get("name") == "reml_runtime"
         for p in a.get("filenames", []) if p.endswith(".a")]
print(lib)' "$W/aot-check/runtime-artifacts.jsonl")
cargo run --offline --locked --manifest-path tools/reml/Cargo.toml \
  --features orc-jit --example gui_build -- \
  tests/examples/gui/tickets_high.reml "$W/high" libraries/packages/reml-gui/gui.reml
REML_LAUNCH_CAPABILITIES=gui@experimental "$W/high/build/reml/tickets_high/native/program"
```

立体の作例には `libraries/packages/reml-draw/draw.reml libraries/packages/reml-3d/scene3d.reml libraries/packages/reml-game/game.reml` をこの順で渡す。他の高水準版も同じ設定で実行する。`Events` の解決は補助コマンドが行う。次の例では各ウィンドウを閉じると次に進む。

```sh
for name in notes layers timing_high; do
  case "$name" in
    notes) set -- libraries/packages/reml-gui/gui.reml ;;
    layers) set -- libraries/packages/reml-draw/draw.reml libraries/packages/reml-gui/gui.reml ;;
    timing_high) set -- libraries/packages/reml-draw/draw.reml libraries/packages/reml-game/game.reml ;;
  esac
  cargo run --offline --locked --manifest-path tools/reml/Cargo.toml \
    --features orc-jit --example gui_build -- "tests/examples/gui/$name.reml" "$W/$name" "$@" || exit 1
  REML_LAUNCH_CAPABILITIES=gui@experimental "$W/$name/build/reml/$name/native/program" || exit 1
done
```

低水準版では最後の `libraries/packages/reml-gui/gui.reml` を省き、入力名と出力先を変更する。解決ファイルを自分で用意する場合は、次のように直接ビルドできる。`lock` は `GuiProfile` を登録した解決ファイル、`artifact` は対応するトレイト環境の JSON を指す。

```sh
name=tickets  # または timing
tools/reml/target/debug/reml build --engine aot --capability gui \
  --trait-lock "$lock" --trait-artifact "$artifact" "tests/examples/gui/$name.reml"
REML_LAUNCH_CAPABILITIES=gui@experimental "build/reml/$name/native/program"
```

起動時の GUI 権限がなければ終了値43、他の GUI エラーなら1、通常終了なら0。ゲームは `GuiRenderer.Auto` で GPU を優先し、利用できなければ CPU を使う。
