# libwindowhost への反映

**同期確認済み**　2026年12月15日、元のローカル `main` に `codex/wh9-wayland-watch` を早送りで統合し、[基準版](../sources.toml)を `6a28e78ee2f0ce29cf0d4cc7a35275d03be8af8b` に更新した。WH-001〜WH-009 の全9コミットが順に含まれ、全30ファイルが一致した。[統合時の検証](README.md#sync-20261215)を参照。

## WH-001　入力ヘッダーの自己完結性

2026年12月14日。元の `663aa53283179a591fb179d114392d7f2ea74706` を `b6576dcb` で取り込んだ。`windowhost/macos_input.h` を最初に読み込むと `input.h` の `size_t` が未定義になることを実窓試験で確認した。公開ヘッダーで `stddef.h` を読み込み、既存の入力試験でインクルード順を固定した。公開 API・ABI の変更なし。

Reml 側の変更は `d2506511ba3ce5c17dc3f5a719653e4c9546c50c`。macOS arm64 で libwindowhost の CTest 4件、実窓の GPU 試験1件に成功。元の構成で単体試験4件を再実行し、対象ツリーが `9009bd8f5d5e14ad42d57dcdb4e0b731a4df34ff` と一致することを確認した。

**提案時の記録**　元のローカルリポジトリの `codex/wh-input-stddef` に `416c4498a289712c1414428fc980bef0af31aff5` として反映済み。

## WH-002　キー解放の通知

2026年12月14日。[CO-001](libcocoa.md) の上で `wh_input_set_key_release` を追加。既存のコールバック構造体を変更せず、キー解放を任意で受け取れる。WH-001 の提案版に差分を適用し、ツリー `348ed14df13009ded7c55fa0b4e6d08703dc7088` が取り込み側と一致した。macOS arm64 の CTest 4件で解放の通知を含む実窓試験に成功。Rust の実窓試験でも「あ」の押下と解放の窓 ID、文字列、順を確認した。

**提案時の記録**　Reml 側は `4dba94cd`。元のローカルブランチ `codex/wh2-key-release` の `ec158ed9011b37a8a35bba2ec520fc8f8a59d232` とツリーが一致した。軽量 IDE の17試験と8画面の比較、Reml 実窓試験に成功。

## WH-003　Win32 の共通入力

2026年12月14日。WH-002 の提案版 `ec158ed9011b37a8a35bba2ec520fc8f8a59d232` に Windows の `windowhost::input` を追加。既存の公開構造体と ABI は維持。キー、解放、優先順、編集コマンド、DPI を考慮したポインター、捕捉、ホイール、フォーカス、カーソル領域を扱う。反復は OS 設定のみ。

元の提案版へ単独で適用したツリーは `89f365e1b17874be927074602f515d593e198100` と一致。macOS で CTest 4件、統合試験3件成功。Zig 0.14.1 の C17 で x86_64 と ARM64 の Windows 用に窓、共通入力、GDI、ANGLE D3D11 試験をリンクした。Windows での実行は未確認。

**提案時の記録**　Reml `97d0bf56` と元のローカルブランチ `codex/wh3-win32-input` の `9c8188c50f6ce3fbf6a916e8621f3cc8c65134f9` を照合。Windows での実行確認は引き続き保留。

## WH-004　Linux の Wayland と xdg-shell

2026年12月14日。WH-003 の提案版 `9c8188c50f6ce3fbf6a916e8621f3cc8c65134f9` に Linux 用の窓、整数倍率、待機と起床、描画先の借用を加えた。`WINDOWHOST_WAYLAND` を明示したときだけ使う。[導入手順](../libraries/libwindowhost/README.md#linux-の-wayland) と [結合試験](../tests/README.md#linux-の実窓試験) を参照。

単独適用後のツリー `de09786549756e9ebd7d54316af4b892bf1b762f` が一致。Linux ARM64 の Alpine 3.22、Weston 14.0.2 で CPU 4件、EGL の接続契約を含む6件に成功。Vulkan 実描画は未検証。macOS 側の CTest 4件、統合試験3件、IDE 17件と8画面比較に成功し、Windows 向けの入力・GDI・D3D11 の各試験を2つの CPU 向けにリンクした。

**提案時の記録**　Reml `d48d5d94` と元のローカルブランチ `codex/wh4-wayland` の `7bc2a2ef1fa8e88471a83188cc3bb5da97ec0f7f` のツリーを照合済み。

## WH-005　Wayland の共通入力

2026年12月14日。WH-004 の提案版 `7bc2a2ef1fa8e88471a83188cc3bb5da97ec0f7f` に `windowhost::input` を追加。XKB の配列、編集コマンド、キーの優先順と解放、ドラッグ、スクロール、フォーカスを扱う。最初のクリック後にキーボードのフォーカスが届いてもドラッグを保持する。公開構造体の変更なし。

単独適用後のツリー `a234a207abb35d1d7d22875c16cda1eb1e7262c4` が一致。macOS の CTest 4件、Alpine Linux ARM64 上で CPU 5件と試験用 EGL を含む7件に成功。Weston の実窓では入力を登録・解除し、物理入力のない環境でのイベント順は XKB 1.8.1 とコールバックで検証した。機器からの実入力、IME と Vulkan は別途確認する。

**提案時の記録**　Reml `82ab289e` と元のローカルブランチ `codex/wh5-wayland-input` の `936b6a5fe408a170490d041480aab01cd0615c87` を照合済み。macOS 側は結合試験3件、IDE 17件と8画面比較に成功。

## WH-006　Wayland の文字入力サービスの借用

2026年12月14日。WH-005 の提案版 `936b6a5fe408a170490d041480aab01cd0615c87` に [wh_wayland_text_input](../libraries/libwindowhost/include/windowhost/wayland.h) を追加。キーボードと同じ座席、レジストリ、text-input-v3 の公開情報と描画面を借りる。入力の破棄、座席やサービスの消失の前に利用側が接続を解放できる。共通の入力構造体と他 OS の API は変更しない。

元の提案版に単独適用したツリー `6dbe4decf850075d0ecbf597f5072bec4a6f5249` が一致。macOS では libcocoa の検索先を指定し直し CTest 4件成功。Linux ARM64 の `linux/vk/vk12.log` で CPU 11件、Ganesh 15件が成功。座席未提供、別の通知関数の登録拒否、サービス消失と再取得、入力破棄を模擬した。実機の IME は未検証。

**提案時の記録**　Reml `277afff8` と元のローカルブランチ `codex/wh6-wayland-text` の `03ab1e71744d1885cdb93d3e1fd5e74e66d931d3` を照合済み。

## WH-007　Wayland の全画面表示

2026年12月15日。WH-006 から [wh_wayland_set_fullscreen と wh_wayland_fullscreen](../libraries/libwindowhost/include/windowhost/wayland.h) を追加。既存の構造体、既存関数の ABI、他の OS に変更なし。要求とコンポジターによる確定を別に扱う。解除時に寸法が提示されない場合は元の論理寸法へ戻す。表示前と閉鎖後は要求を拒否する。

[専用 Weston の2窓試験](../tests/window_wayland.c) で片方の窓を全画面にした。確定前の状態、通常表示への復帰、他方の窓への影響、同じ描画先への再提示を確認。Ubuntu arm64 の CTest 15件と Rust の CPU・GPU での表示変更試験に成功。

**提案時の記録**　Reml `7fc1e443` のライブラリ差分だけを元の `03ab1e71744d1885cdb93d3e1fd5e74e66d931d3` に適用し、ローカルブランチ `codex/wh7-wayland-fullscreen` の `eb90bac64aef23e265e2bae6992f2d7f8dd441a4` として記録。ツリー `4b1eada9b05a80e0c6a956ea9756f5fb024bcd12` が一致。

## WH-008　Win32 のイベント待機と全画面表示

2026年12月15日。WH-007 の [Win32 専用ヘッダー](../libraries/libwindowhost/include/windowhost/win32.h) に UI スレッド判定、期限または別スレッドの通知で復帰する待機と、全画面の要求・照会を追加した。共通の窓ハンドルと他 OS の ABI は変更していない。待機の呼び出し1回で処理するメッセージは最大64件。WM_QUIT は終了値とともにホストへ返す。全画面表示の前に窓の位置とスタイルを保存する。

[Win32 の試験](../libraries/libwindowhost/tests/win32_smoke.c) に親子2窓での全画面化、元の位置への復帰、閉鎖後の拒否、別スレッドからの起床、終了通知の再掲を追加した。x86_64 と ARM64 でクロスリンク。Windows 対話セッションでの実行は未確認。

**提案時の記録**　Reml `659894ad` のライブラリ差分だけを元の `eb90bac64aef23e265e2bae6992f2d7f8dd441a4` に適用。ローカルブランチ `codex/wh8-win32-loop` の `3a0b81f9e5536dbfcd92308c1fc08e7e57dcb865` とツリー `e56e4a0c870d5925c1bfff2be47c28eff94a7e5f` が一致。

## WH-009　Wayland と外部通知の同時待機

2026年12月15日。[wh_wayland_dispatch_watching](../libraries/libwindowhost/include/windowhost/wayland.h) で Wayland 接続と起床通知に加え、借用した記述子の読み取りも待つ。既存の dispatch は追加0件として扱う。記述子を読む処理と閉じる処理は所有者に残す。[Weston での試験](../tests/window_wayland.c) で無効な引数、9件中の1件の通知、読取後の再待機を確認。Ubuntu arm64 の `linux/gnu/axwatch1.log` で CTest 15件成功。

**提案時の記録**　Reml `3b14bbcd` のライブラリ差分だけを元の `3a0b81f9e5536dbfcd92308c1fc08e7e57dcb865` に適用し、ローカルブランチ `codex/wh9-wayland-watch` の `6a28e78ee2f0ce29cf0d4cc7a35275d03be8af8b` として記録。ツリー `e588dc85729823fa7b925406593ef3369bdd6ae8` が一致。
