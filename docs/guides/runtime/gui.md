# GUI と 2D ゲームを macOS で試す

[作例](../../../tests/examples/gui/README.md) ・ 検証時の記録

## 開発機で実行する

[作業領域の設定](../../../dev/storage/README.md) と [macOS の一括試験](../../../libraries/native/tests/README.md#macos-の一括試験) を先に済ませる。ソースから構築した Reskia を使う。実窓の確認はログイン済みデスクトップで行い、テスト用窓が前面に出る点に注意する。macOS 15.8.3 で検証。表示同期の API は macOS 14 以降で、実行できる OS は各ビルドの deployment target にも従う。

`REML_TEST_GUI_FULLSCREEN=1` を一括試験に追加すると、テスト窓が数秒間実際に全画面へ移行する。通常表示への復帰、別窓へのフォーカス移動、保持入力の解除を検証する。

```sh
W=$(mktemp -d "${REML_WORK_ROOT:?}/runs/gui.XXXXXXXX")
export PATH="/opt/homebrew/opt/llvm@19/bin:/opt/homebrew/opt/lld@21/bin:$PATH"
export LLVM_CONFIG=/opt/homebrew/opt/llvm@19/bin/llvm-config
export PCRE2_PREFIX=/opt/homebrew/opt/pcre2
sh libraries/native/tests/run-aot-macos.sh "$W/aot-check"
export REML_DESKTOP_EXAMPLES="$W/desktop-examples"
sh libraries/native/tests/run-aot-macos.sh "$W/aot-check" examples
REML_LAUNCH_CAPABILITIES=gui@experimental "$REML_DESKTOP_EXAMPLES/canvas"
REML_LAUNCH_CAPABILITIES=gui@experimental "$REML_DESKTOP_EXAMPLES/tickets"
REML_LAUNCH_CAPABILITIES=gui@experimental "$REML_DESKTOP_EXAMPLES/game"
```

[検証スクリプト](../../../libraries/native/tests/run-aot-macos.sh) は Python 3 で Cargo の出力から Rust 静的ライブラリを特定する。現行版の `reml_frontend` と `reml_backend` を用意する。公開 CLI が `reml-profile-gui` の解決情報と `--capability gui` を使って生成する。`examples` は新しいディレクトリに手動用の実行物を保存する。各アプリは一つずつ終了してから次を試す。試験用 EGL の場所は構築時に固定される。任意のパスを Reml アプリから受け取る機能はない。

| 操作 | 期待する結果 |
| --- | --- |
| [矩形](../../../tools/reml/tests/fixtures/graphics/system-canvas.reml) をクリックし、サイズ変更、倍率の異なるモニターへ移動、最小化、復帰、閉鎖 | 赤い矩形の左位置は8と40を往復。倍率に合わせて再描画し、旧フレームの提示や二重解放がない |
| [チケット](../../../tools/reml/tests/fixtures/graphics/system-tickets.reml) で「増やす」をポインター、Tab と Enter、VoiceOver の VO と空白キーで各1回 | 初期800円、1,600円、2,400円、2,800円。ボタン名、役割、4枚での無効状態が読み上げられる。単なる再描画では変化しない |
| [IDE](../../../tools/ide/native/README.md) でテスト用の空文書に「にほんご」と入力し、候補選択中に再配置、取消、再入力、確定、Undo | 未確定文字と候補位置が追従し、確定は一度。Undo 一度で本文が戻る。Reml の2窓と未保存確認は `gui_events` で個別に確認する |
| [小さな星](../../../tools/reml/tests/fixtures/graphics/system-game.reml) で A・D またはパッドの左右を押し、空白キーかパッド A で休止と再開 | 休止中に位置と得点が変わらず、復帰時にその時間の更新を行わない。押したまま別窓へ移動、全画面の切替、切断と再接続を行い、古い押下が残らないことを確認する |
| `gui` の付与なしで各アプリを起動 | `Denied` で終了値43。権限拒否時に別提供元へ切り替えない |

`profile.target.unsupported` は対象 OS・CPU の組み合わせ、`profile.provider_missing` は組み込みと選択、`profile.gui.session_unavailable` はデスクトップセッションを確認する。`profile.gui.gpu_unavailable` ではビルド設定と指定した EGL が一致するかを調べる。利用不能時に CPU を許す場合だけ `Auto` を明示する。`profile.gui.context_lost` は運転中の故障。描画を中断し、復旧後に新しい世代を取得する。公開例からの復旧 API は未提供。
