# Reml と軽量 IDE の共通 C ライブラリ

[登録情報](sources.toml) ・ [反映台帳](sync/README.md) ・ [回帰試験](tests/README.md)

`libraries/` の各ディレクトリは元のソース構成を保つ。[reml-lang/native](https://github.com/reml-lang/native) の14件と [libcocoa](libraries/libcocoa) のソースを同梱している。通常のビルドに取り込み元の作業コピーは不要。ビルド先は外部に置き、製品ごとに必要な CMake ターゲットだけを使う。[軽量 IDE](../../tools/ide/native/README.md#ビルドと起動) はこの場所を既定で参照する。コンパイラの固定版と Reskia の指定は独立している。

GUI の移設試験では14件に共通する [許諾](libraries/libimebridge/LICENSE) と両ライセンスの本文を `notices/native/` にまとめる。固定版を更新するときは各ライブラリの3ファイルが一致することを確認し、個別の表示が必要になった場合は収集手順も更新する。

## サウンドの構成

[libaudiomix](libraries/libaudiomix/README.md) は機器から独立したミキサー。機器なしで発音予約、メモリ出力、PCM 16 bit WAV の読み書きを行う。

[libaudiohost](libraries/libaudiohost/README.md) は出力と録音を扱う機器ホスト。[機器を開かずに比較する試験](tests/audio/README.md)と、明示的な実出力の確認を分ける。既存のゲーム用音声の切り替えは S4 で行う。

## 描画の構成

[libtextlayout](libraries/libtextlayout) と [libdraw](libraries/libdraw) は IDE と共有する文字配置と描画の実装。CPU は [libuisurface](libraries/libuisurface)、GPU は [libgpusurface](libraries/libgpusurface/README.md) に接続する。文字配置の C API には macOS の Core Text、Linux の Pango、Windows の [DirectWrite](libraries/libtextlayout/src/directwrite.cpp) を用意した。Windows SDK の COM アダプターは C++17 を使い、グリフの位置と UTF-8 オフセットを共通形式で返す。Windows では [C++20 の変換処理](libraries/libdraw/src/directwrite.cpp) を固定版の Reskia に追加し、DirectWrite のフォントを描画に使う。[試験手順](tests/README.md#windows-の-rust-ホスト) のうち Windows 上の最終リンク、描画と文字の照合は未確認。macOS での [C の統合試験](tests/README.md) は同じ命令で描いた画素と日本語の位置を比較する。

[ランタイムの CPU フレーム試験](../../runtime/profiles/gui/src/frame.rs) は、[環境設定](../../dev/storage/README.md) 後に次のように実行する。`RESKIA_BUILD_DIR` には CPU 版の `libreskia.dylib` があるディレクトリを指定する。通常の実行環境ではこれらの変数を設定する必要はない。Reml の公開 API は [現行の実行契約](../../runtime/profiles/gpu-gui/reference.md#profilegui) を参照。

```sh
REML_GUI_RESKIA_SOURCE_DIR="$PWD/../reskia/skia" \
REML_GUI_RESKIA_BUILD_DIR="$RESKIA_BUILD_DIR" \
DYLD_LIBRARY_PATH="$RESKIA_BUILD_DIR" \
cargo test --offline --locked --manifest-path runtime/Cargo.toml --lib profile_gui::
```

[GPU の実窓試験](../../runtime/tests/gui_frame_gpu.rs) は [C の試験手順](tests/README.md) で用意した Ganesh と GLES 対応の Reskia を使う。`b` はそのビルド先、`headers` は EGL と GLES3 のヘッダーがあるディレクトリ、`egl` は検証済みの EGL 動的ライブラリの絶対パス。いずれも macOS のデスクトップセッションで指定する。

```sh
REML_GUI_RESKIA_SOURCE_DIR="$PWD/../reskia/skia" \
REML_GUI_RESKIA_BUILD_DIR="$b" \
REML_GUI_ANGLE_INCLUDE_DIR="$headers" \
REML_GUI_EGL="$egl" DYLD_LIBRARY_PATH="$b" \
cargo test --offline --locked --manifest-path runtime/Cargo.toml --test gui_frame_gpu
```

`REML_GUI_EGL` が未指定のときは実窓試験を省略する。試験中に意図したパニックを捕捉するため、「試験用の中断」の後に「2窓の提示・中止・世代・復旧・閉鎖を確認」と出て終了コードが0であることを確認する。

[描画命令](../../runtime/profiles/gui/src/frame/commands.rs) は左上原点の論理座標で、色指定は乗算前の ARGB。画像の登録は通常の RGBA8 を受け付け、sRGB の乗算済み RGBA8 に一度だけ変換する。文字の位置は UTF-8 バイト位置で照合する。`FrameStats` が数えるのは `dr_execute` の呼び出し回数と Rust のバッファ容量の増分。C や GPU の内部割当量は含まない。

[GPU デバイス](../../runtime/profiles/gui/src/frame/gpu.rs) はメインスレッドで一つだけ開く。窓を破棄する前に描画先を外す。描画中に閉鎖や寸法の変更が届いた場合、ハンドラーは `Closed` または `Stale` を返して提示を取り消す。通常は非同期で提出し、資源変更と解放前に完了を待つ。喪失後は全窓の描画を停止する。復旧成功後に描画先の世代を再取得する。

## Linux の窓と描画

Linux では [CMake](CMakeLists.txt) の `reml_gui_cpu` が Wayland の窓・入力、共有メモリ、PangoFT2、Fontconfig 対応 Reskia、IME、部品を構築する。`reml_gui_gpu` では Ganesh と ANGLE の接続も構築する。Rust の [ビルド設定](../../runtime/build.rs) は `REML_GUI_RESKIA_BUILD_DIR` の `libreskia.so` と `REML_GUI_RESKIA_SOURCE_DIR` のヘッダーを使い、`REML_GUI_ANGLE_INCLUDE_DIR` がある場合に GPU 用のリンク指定を追加する。CPU だけを使う場合は ANGLE の変数を設定しない。

[実窓での検証](tests/README.md#wayland-の-angle-vulkan) は共通フレーム、部品、固定更新と画像・文字の再生を対象とする。Linux での公開 AOT、システムの支援技術、ゲームパッドと音声の統合は 対応表 を参照。

## 実窓での入力と部分更新

比較手順 で `REML_TEST_GUI_EVENTS=1` を指定し、`--test gui_events` を実行する。CPU の実窓は `libuisurface` に親ビューを渡し、更新範囲だけを転送する。実窓が重なっていると AppKit は描画を延期できるため、比較時は窓を離し、表示通知を待ってから転送範囲を読み取る。

Rust の `Window::configure_renderer` で窓ごとに初回の描画方式を設定する。既定は一般 GUI が CPU、ゲームが GPU。`Auto` の明示時だけ、同じ実窓で GPU が起動時に利用できなければ CPU を使い、`GpuUnavailable` を返す。運転中の故障では方式を変えない。GPU 試験は検証済みの EGL を `Application::install_egl` で指定する。Reml ソースから任意のライブラリパスを指定する入口は設けない。

## 基準版の確認

リポジトリ直下で [作業環境](../../dev/storage/README.md) を設定して実行する。

```sh
cargo xtask native-sources check
cargo xtask native-sources check ../upstream
```

1行目は [登録情報](sources.toml) と現在の HEAD の Git ツリー ID を照合し、コピー内の未コミット変更も検出する。2行目は取り込み元の作業コピーが揃っている場合に使う。例では `../upstream/` に [native](https://github.com/reml-lang/native)、[libcocoa](https://github.com/dolphilia/libcocoa)、[reskia](https://github.com/dolphilia/reskia) をそれぞれ同名でクローンしている。親ディレクトリには任意の場所を指定できる。どちらもネットワークから取得しない。

| 登録 | 親ディレクトリからの配置 | `tree` と照合する対象 |
| --- | --- | --- |
| 通常の全体取り込み | `<名前>/` | `<revision>^{tree}` |
| `path = "libraries/<名前>"` | `native/` | `<revision>:libraries/<名前>` |
| `subset_tree` あり | `<名前>/` | `<revision>^{tree}` と、下記の部分取り込みの確認 |

各作業コピーの `remote.origin.url` には登録した `origin` と同じ URL を使う。照合には作業中のブランチにかかわらず、登録したコミットのファイル名・内容・実行属性を使う。`path` は登録名と同じ `libraries/<名前>` に限り、`subset_tree` と併用できない。全体取り込みの本体側の配置はどちらも `libraries/native/libraries/<名前>`。

初回取り込みやディレクトリの移動時には、元で追跡済みの無視対象にも注意する。`libcocoa/.gitignore` は `reference/` を除外する。新しいパスが未登録の場合は `git add -f -- libraries/native/libraries/libcocoa/reference/msgsend_minimal.c` でそのファイルだけを含める。取り込み元のファイルや無視規則は変更しない。

[Reskia の部分取り込み](sync/reskia.md) は `libraries/native/overlays/reskia` に置く。登録情報の `tree` は元の全体、`subset_tree` は取り込み時の部分ツリーを示す。元の基準版に含まれない差分があるときだけ、変更後の部分ツリーを `local_tree` に記録する。元のリポジトリも指定すると、部分ツリー内の各ファイルが基準版と同じパス、内容、属性であることも調べる。取り込み時の Git オブジェクトが要るため、親を指定する検査は履歴を含むチェックアウトで行う。

## 変更を反映する

差分の基準には、対象のライブラリを取り込んだ **Reml 側のコミット** を使う。[反映台帳](sync/README.md)で取り込み時の基準を確認する。再取り込み後は、ライブラリごとにその版を取り込んだコミットに切り替える。`sources.toml` の `revision` は取り込み元のコミットなので、ここでは使わない。

汎用部分と試験をライブラリ単位でコミットし、変更後のツリー ID を登録情報の `local_tree` に記録する。全体取り込みでは `git rev-parse HEAD:libraries/native/libraries/<名前>`、Reskia では `git rev-parse HEAD:libraries/native/overlays/reskia` で取得する。`sync/<名前>.md` に変更番号、理由、試験、依存順、反映先と状態を記す。元の `tree`、`subset_tree`、`revision` は再取り込みまで固定する。

次は共通リポジトリへの切り替え時の3例。リポジトリ直下で実行する。基準コミット内のツリーが `tree`（部分取り込みでは `subset_tree`）と一致しない場合、コマンドは失敗する。

```sh
base=e6e40c2bbc6352beba48ca2345316a5652bc7933
out=$(mktemp -d "${REML_WORK_ROOT:?}/runs/native-patches.XXXXXXXX") &&
  cargo xtask native-sources patch libwindowhost "$base" > "$out/libwindowhost.patch" &&
  cargo xtask native-sources patch reskia "$base" > "$out/reskia.patch" &&
  cargo xtask native-sources patch libdraw "$base" > "$out/libdraw.patch" &&
  printf '%s\n' "$out"
```

正常終了すると、基準から HEAD までの差分がライブラリ直下からの相対パスで出力される。内容が同じならパッチは空になる。[反映台帳](sync/README.md)に残る旧履歴のコミット ID は当時の出典として扱う。

複数の変更がある場合は提出対象だけを分けて確認する。元の基準版を展開した独立した作業場所で `git apply --check`、適用、単体試験を行う。`path` がある場合だけ、確認と適用の両方に `--directory=<path>` を付ける。例えば `path = "libraries/libdraw"` なら、パッチに変更があれば `native` のルートで次を実行する。

```sh
git apply --check --directory=libraries/libdraw "$out/libdraw.patch" &&
  git apply --directory=libraries/libdraw "$out/libdraw.patch"
```

採用版を再取り込みし、対象の `revision` と `tree` を更新する。採用版と同一の状態で `local_tree` を外して基準コミットを残す。未採用の差分があれば別コミットで戻し、`local_tree` と台帳を更新する。新基準からのパッチに残差だけが含まれることを確かめ、IDE と Reml の回帰試験まで台帳に残す。

## デスクトップの部品と入力

上の CPU または GPU 構成で、[部品の配置と操作](../../runtime/profiles/gui/src/ui.rs)、文字配置、[1行入力](../../runtime/profiles/gui/src/edit.rs) を使える。入力の実窓試験は `REML_TEST_GUI_EVENTS=1 cargo test --offline --locked --manifest-path runtime/Cargo.toml --test gui_events`。テスト窓を前面に出すのでログイン済みのデスクトップで実行する。

macOS arm64 で独自の部品を支援技術に公開する場合は [AccessKit C 0.23.0](https://github.com/AccessKit/accesskit-c/releases/tag/0.23.0) の ZIP を [固定版の説明](libraries/libaccessibilitybridge/README.md) に沿って照合・展開し、`accesskit-config.cmake` があるディレクトリを `REML_GUI_ACCESSKIT_DIR` に指定する。ビルドと AOT 実行物のリンクの両方に同じ設定を使う。Rust の標準ライブラリの重複を避けるため、Rust 実行物は公式共有版をリンクする。開発用の検索先は SDK 内の `lib/macos/arm64/shared`。CLI 単体ではこの SDK を必要としない。

[Linux GNU arm64 の AT-SPI](tests/README.md#linux-gnu-arm64-の-at-spi) は AccessKit C 0.23.2 の検証用 SDK を同じ変数で指定する。部品の公開と操作を Wayland の待機処理に統合する。Linux x86_64 の公式 ZIP を使う場合も[共有版を照合](accesskit-linux.cmake)する。musl 用のライブラリは含めていない。

[Windows x86_64 MSVC の検証用構成](tests/README.md#windows-の-rust-ホスト) でも同じ変数で UI Automation を有効にできる。`lib/windows/x86_64/msvc/shared` の `accesskit.lib` と `accesskit.dll` を[照合](accesskit-windows.cmake)し、実行時はこのディレクトリを PATH に追加する。MinGW 版は C の接続試験にだけ使う。

実窓試験は `Window::publish` で名前、役割、表示矩形、状態、操作を公開し、AppKit の公開ツリーから「増やす」を検索する。操作はコールバック復帰後に `Window::accessibility_action` で取り出し、ポインターやキーと同じ `Ui::input` へ渡す。`Gui.accessibility` は既存の窓の照会を担当する。

## ゲームの入出力

[libgamehost](libraries/libgamehost/README.md) はゲームの入出力を扱う。Linux では [Wayland のフレーム通知](libraries/libgamehost/wayland.c) を使う。提示前に窓ごとに最大1件を予約し、通知を受けると解放する。窓を破棄するときは未処理の予約を取り消す。[音声](libraries/libgamehost/audio.c)と[ゲームパッド](libraries/libgamehost/joystick.c)の利用には対応する開発ヘッダーが必要になる。

macOS 14 以降で窓の表示更新通知を利用する。GameController の拡張パッドと NSSound を使い、UI スレッドで接続・破棄する。表示リンクにはアプリを再入させず、共通のイベント待機を起こす。パッドは接続ごとに番号を採番し、既に別のハンドラーがあるボタンを変更しない。[実窓試験](tests/README.md) と同じ CTest に仮想パッド試験を含める。[IDE の埋め込み](../../tools/ide/native/README.md#ゲームペインの試験) には CPU 描画と固定更新だけを組み込む。
