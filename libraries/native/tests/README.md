# 共通 C ライブラリの実窓試験

固定ソースから自前の SDK を作る手順は macOS arm64 の Metal、Linux arm64 の Vulkan、Windows x86_64 の Direct3D 11 を参照。いずれも移設試験用で、外部配布の確認は残っている。

macOS で [作業領域の設定](../../../dev/storage/README.md) を済ませ、`S` に Reskia の `skia` ディレクトリ、`headers` に ANGLE ヘッダーのルート、`egl` に試験用 `libEGL.dylib` の絶対パスを指定する。Reskia の依存物を事前に用意する。EGL と同じ配布物の GLES が必要。以下はリポジトリ直下で実行する。

```sh
W="${REML_WORK_ROOT:?}/runs/reml-gui-platform-20261214"
b="$W/reskia-angle"
cmake -S "$S" -B "$b" -G Ninja -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_OSX_DEPLOYMENT_TARGET=15.0 -DRESKIA_DEPS_MODE=source \
  -DRESKIA_ENABLE_GPU_GANESH=ON -DRESKIA_ENABLE_GPU_GLES=ON -DRESKIA_BUILD_TESTS=ON \
  -DRESKIA_ANGLE_TEST_EGL_LIBRARY="$egl" -DRESKIA_ANGLE_TEST_INCLUDE_DIR="$headers"
cmake --build "$b" --target test_angle_metal_capi_smoke -j 4
"$b/test_angle_metal_capi_smoke" "$egl"
cmake -S libraries/native/tests -B "$W/window-gpu" -G Ninja -DCMAKE_BUILD_TYPE=Debug \
  -DCMAKE_OSX_DEPLOYMENT_TARGET=15.0 -DRESKIA_SOURCE_DIR="$S" -DRESKIA_BUILD_DIR="$b" \
  -DANGLE_INCLUDE_DIR="$headers" -DANGLE_EGL_LIBRARY="$egl"
cmake --build "$W/window-gpu"
ctest --test-dir "$W/window-gpu" --repeat until-fail:3 --output-on-failure
```

[実窓の試験](window_gpu.c) は `wh_window_create` で窓を所有し、描画ビューだけを追加する。入力は実際の入力ビューへ `moveRight:` を送り、コールバックを経由して矩形の位置を変える。画素を読むのは提示前の検証時のみ。最小化の許可されたデスクトップセッションを使う。倍率は同じ画面内で描画先を変更している。モニター移動や物理キー入力は別に確認する。

[失敗時の試験](../libraries/libgpusurface/tests/lifecycle.c) はテスト用 EGL を使い、初期化の各段階、描画先の生成、コンテキスト設定、寸法照会、提示とコンテキスト喪失で失敗させる。解放漏れ、二重解放、解放順の違反、取消後の提示を検出する。

[ゲームパッド試験](gamepad.m) は macOS 14 以降で GameController のスナップショットを使い、押下、解放、切断、再接続後の別番号、終了時の登録解除を検査する。実機の無線接続は別に確認する。実窓の画素比較には、親子の移動を重ねた画像の重なり順と日本語の得点の上下端も含める。

## 試験用 ANGLE のヘッダー

各 OS の結合試験で使う [固定したヘッダー](../../vendor/angle/headers.cmake) は次の手順で用意する。`work` は作業ディレクトリの絶対パス、`out` は未使用の場所を指定する。CMake 3.24 以上を使い、依存一覧2件、ANGLE のライセンスとヘッダー7件を照合する。

```sh
headers="$work/angle-pin"
cmake -Dout="$headers" -P libraries/vendor/angle/headers.cmake
```

既存のヘッダーと比べる場合は `-Dcompare="$existing"`、以前取得した10ファイルを通信なしで照合して使う場合は `-Darchive="$previous"` を `-P` の前に指定する。照合に成功した出力先の `sources.tsv` と `SHA256SUMS` を検証記録に残す。失敗したディレクトリは使わない。選んだ版と表示文書は 依存物台帳 を参照。バイナリは含まれない。

## macOS の一括試験

[ランタイムの設定](../README.md#描画の構成) と [AccessKit C](../README.md#デスクトップの部品と入力) を準備する。IDE は [ビルド手順](../../../tools/ide/native/README.md#ビルドと起動) に従い、変更前に構成しておく。コンパイラの版は変更前後で固定する。以下の変数を設定し、最初に一度だけ `sh tools/ide/native/snapshot_baseline.sh record "$REML_IDE_BUILD_DIR/reml-ide.app" "$REML_IDE_BASELINE"` で変更前の画像を保存する。変更後は同じ設定で一括試験を実行する。

```sh
export REML_GUI_RESKIA_SOURCE_DIR="$S" REML_GUI_RESKIA_BUILD_DIR="$b"
export REML_GUI_EGL="$egl" REML_GUI_ANGLE_INCLUDE_DIR="$headers"
export REML_GUI_ACCESSKIT_DIR="$W/ax-sdk/accesskit-c-0.23.0"
export REML_IDE_BUILD_DIR="$W/ide-shared" REML_IDE_BASELINE="$W/panes-before"
sh libraries/native/tests/run-macos.sh "$W/regression"
```

ターミナルから起動した Rust の入力試験が窓のフォーカスを取得できない場合は、次のように [macOS 用の起動スクリプト](macos-events-runner.sh) を指定する。入力試験の実行ファイルを一時アプリとして前面に出し、入力確認まで実行する。ほかの試験は通常どおり起動する。実窓試験の前に描画限定の設定を解除する。

```sh
unset REML_TEST_GUI_PAINT_ONLY
CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER="$PWD/libraries/native/tests/macos-events-runner.sh" \
  sh libraries/native/tests/run-macos.sh "$W/regression"
```

[一括試験](run-macos.sh) は9件の単体試験、仮想パッド、実窓、EGL 失敗試験、IDE、Rust とフロントエンドを順に実行する。`REML_GUI_MEASURE=1` を追加すると、実窓の初回提示要求、合成キー、静止2秒、ゲームの連続120フレームを計測する。GPU 版は表示同期を含み、画素の読み戻しを含まない。IME の AppKit 試験でキーウィンドウにならない場合は[試験窓を前面にする](../libraries/libimebridge/README.md)。描画の計測中はテスト窓を操作したり覆ったりしない。手動試験と移設は 対応表と手順 を参照。

macOS 用の試験は、Reskia と IDE のビルドを用意する前にも実行できる。未使用の絶対パスを `W` に指定し、CMake 3.26 以上、Ninja と Metal 用 SDK を使う。固定 ZIP があるときは `-Darchive="$zip"` を `-P` の前に置ける。

```sh
cmake -Dplatform=macos -Dout="$W/ax" -P libraries/vendor/accesskit/fetch.cmake
REML_GUI_ACCESSKIT_DIR="$W/ax/accesskit-c-0.23.0" REML_GUI_ANGLE_SDK="$W/angle/sdk" \
  sh libraries/native/tests/run-macos.sh "$W/libraries" ci
```

`ci` では9ライブラリ、SDK の照合、仮想パッド、模擬 EGL、IDE の processbridge と textbuffer を試験する。実際の Metal 描画、Reskia、IDE 全体の操作と基準画像、Rust の実窓は上の一括試験で確認する。CI 用の CMake 出力先と一括試験の出力先は別にする。

## Windows の実窓試験

Windows 10 以降の対話セッションで実行する。文字配置の試験にはシステムの `icu.dll` と C++17 に対応する Windows SDK または MinGW のビルド環境が必要。CPU 構成には ANGLE が不要。GDI の `WM_PRINTCLIENT` で青地と赤い矩形を読み、右キーと寸法変更後に移動先も照合する。[IMM32](ime_win32.c) は同じ HWND に接続し、DPI 換算、漢字、UTF-16 のサロゲートペア、フォーカスをまたぐ不完全なペアの破棄を試す。候補位置の入力には固定の論理矩形を用いる。

```powershell
cmake -S libraries/native/tests -B build/win-cpu
cmake --build build/win-cpu --config Release
ctest --test-dir build/win-cpu -C Release --output-on-failure --no-tests=error
```

[文字配置試験](text_directwrite.c) は空行、不正な UTF-8、結合文字、絵文字の ZWJ 列、英語・日本語・ヘブライ語の混在、カーソル、幅に応じた改行、選択範囲の容量を検査する。日本語フォントを入れた環境では、`$env:REML_TEST_JAPANESE_FONT="1"` を設定してもう一度実行し、混在行の「日本語」のグリフが欠落せず欧文用固定幅フォントとは異なるフォントが使われることも確認する。システムの ICU を利用できない環境では書記素単位での編集を保証できないため、非空の行作成を失敗させる。DirectWrite でのグリフ取得と Reskia での表示は別々に判定する。

[AccessKit の準備](../../vendor/accesskit/fetch.cmake) には `-Dplatform=windows` と `-Dout=<未使用の絶対パス>` を渡す。出力先の `accesskit-c-0.23.0` を `-Daccesskit_DIR=...` として、上の構成に `-DREML_TEST_ACCESSKIT=ON` とともに指定する。固定版に含まれる静的ライブラリは x86_64 では MSVC と MinGW、ARM64 では MSVC 用。共通の HWND に UI Automation を併設し、ボタンの位置更新と無効時の操作拒否を試す。別の `accessibilitybridge.win32` は専用の窓に対して別プロセスから行の種類・位置・チェック変更を照会する。

Direct3D 11 試験では `-DANGLE_EGL_LIBRARY=<libEGL.dll の絶対パス>` と `-DANGLE_INCLUDE_DIR=<ヘッダーの親>` を加え、別のビルド先を使う。同じ配布物の `libGLESv2.dll` を同じフォルダに置く。`window_win32_d3d11` は借用した HWND に描画し、実レンダラー名、提示前の色と向き、寸法変更、解放を調べる。これは ANGLE への接続試験であり、Reskia と DirectWrite の描画試験は別に必要。

Windows の通常構成では [PCM WAV の検査](game_audio.c) を実行する。既定の音声出力を使える端末で `-DREML_TEST_WINMM=ON` を指定すると、WinMM の非同期再生、2音源の独立した一時停止・再開、再生中の解放と再作成を無音で試す。実行機の音量設定は変更しない。

[XInput の試験](gamepad_win32.c) はボタンの重複、方向反転、切断、再接続、キューのあふれと監視終了を検査する。入力列には模擬状態を使う。パッドがなくても実行できる。

### Windows の Rust ホスト

Windows SDK がない環境でも、Rust の `x86_64-pc-windows-msvc` 用標準ライブラリと Python 3 があれば次の検査を実行できる。検査先は未使用の絶対パスとする。実装と各テストはリポジトリを直接参照する。Cargo の依存を固定し、ネイティブのビルドスクリプトを含まない作業用マニフェストで CPU と GPU それぞれで支援技術の有無を切り替え、4構成を型検査する。加えて GPU と UI Automation を使う構成で AOT 試験用の機能を有効にする。

```sh
sh libraries/native/tests/check-windows-rust.sh "$work/win-rust"
```

UI Automation を有効にする場合は、[公式 ZIP の準備](../../vendor/accesskit/fetch.cmake) で得たディレクトリを次のように設定し、下の Rust の実窓試験とリンク試験を繰り返す。無効の場合は環境変数と DLL の検索先を外す。

```powershell
$env:REML_GUI_ACCESSKIT_DIR = (Resolve-Path "$work/ax/accesskit-c-0.23.0").Path
$env:PATH = "$env:REML_GUI_ACCESSKIT_DIR/lib/windows/x86_64/msvc/shared;$env:PATH"
```

[実窓試験](../../../libraries/std/gui/src/win32.rs) は子プロセスの Windows PowerShell から、試験のプロセス ID と HWND が一致する窓だけを照会する。「枚数を増やす」の役割、状態、矩形を調べ、Invoke を1回実行する。最初の窓で1回、同じ名前のボタンがある別の窓で0回の操作を期待する。[リンク試験](../../../compiler/backend/llvm/tests/gui_windows_link.rs) は有効時に限り `accesskit.dll` への依存を確認し、実行物の隣に同じ DLL を置いて起動する。

Windows のツールチェーンで C と C++ のコンパイルだけを試す場合は、`cmake -S libraries/native -B "$work/win-archives" -DREML_WINDOWS_ARCHIVES_ONLY=ON -DRESKIA_SOURCE_DIR="$S"` を使い、`reml_gui_cpu` を構築する。`-DREML_GUI_GPU=ON -DANGLE_INCLUDE_DIR="$headers"` を加えると `reml_gui_gpu` も構築できる。これは Reskia の DLL を必要としない。クロスビルドでは Windows 用のツールチェーンを明示する。

### Windows の Reskia と画素試験

x86_64 MSVC の開発者用 PowerShell、Ninja、CMake 3.26.4 以上、Clang、DirectWrite と日本語フォントが使える Windows の対話セッションを用いる。`$root` は [固定した Reskia](../../vendor/skia/sync.md) の `579b026e0c95cffa439bdd646de0e97a41c50ddb` をサブモジュール込みで展開した絶対パス。`$work` は短い絶対パスの作業領域とする。出力先はすべて新規とする。Windows 上での MSVC の構築と起動は未検証。

固定版は Windows で `RESKIA_DEPS_MODE=source` を指定すると構成を中断する。[静的依存の構築](../../vendor/skia/reskia-windows-deps.cmake) で zlib、libpng、libjpeg-turbo、Expat、libwebp を先に構築し、`prebuilt` でその出力を指定する。`$work/deps/SHA256SUMS` は `prefix` 内のライブラリの記録。別の版の差分と混在させない。

```powershell
$S = Join-Path $root skia
$hook = (Resolve-Path libraries/vendor/skia/reskia-windows.cmake).Path
cmake "-Droot=$root" "-Dout=$work/deps" -P libraries/vendor/skia/reskia-windows-deps.cmake
if ($LASTEXITCODE) { exit $LASTEXITCODE }
```

次は `$gpu = 'OFF'` と `$gpu = 'ON'` で構築先を分ける。GPU 対応版では `$headers` に [試験用ヘッダー](../../vendor/angle/headers.cmake) の親を指定する。[追加設定](../../vendor/skia/reskia-windows.cmake) は skcms を同じソースから構築し、DLL 内で DirectWrite のフォントを変換する。GLES は ANGLE 経由なので Skia の D3D12 は対象から外す。DLL の公開範囲は [描画に必要な C 関数](../../vendor/skia/reskia-windows.def.in)、GPU 版の追加分と DirectWrite の変換関数に限定した。

```powershell
$b = "$work/rs-$gpu"
$check = "$work/pixels-$gpu"
cmake -S $S -B $b -G Ninja -DCMAKE_BUILD_TYPE=Release "-DCMAKE_PROJECT_INCLUDE=$hook" -DRESKIA_DEPS_MODE=prebuilt "-DRESKIA_THIRD_PARTY_PREFIX=$work/deps/prefix" -DRESKIA_BUILD_TESTS=OFF "-DRESKIA_ENABLE_GPU_GANESH=$gpu" "-DRESKIA_ENABLE_GPU_GLES=$gpu"
if ($LASTEXITCODE) { exit $LASTEXITCODE }
cmake --build $b --target reskia --parallel 4
if ($LASTEXITCODE) { exit $LASTEXITCODE }
cmake -S libraries/native -B $check -G Ninja -DCMAKE_BUILD_TYPE=Release -DREML_TEST_DRAW_MEMORY=ON "-DRESKIA_SOURCE_DIR=$S" "-DRESKIA_BUILD_DIR=$b" "-DREML_GUI_GPU=$gpu" "-DANGLE_INCLUDE_DIR=$headers"
if ($LASTEXITCODE) { exit $LASTEXITCODE }
cmake --build $check --target draw_memory
if ($LASTEXITCODE) { exit $LASTEXITCODE }
ctest --test-dir $check -R '^draw_memory$' --no-tests=error -V
if ($LASTEXITCODE) { exit $LASTEXITCODE }
$env:REML_GUI_RESKIA_SOURCE_DIR = $S
$env:REML_GUI_RESKIA_BUILD_DIR = $b
$env:PATH = "$b;$env:PATH"
```

[画素試験](draw_memory.c) は両方の DLL で日本語と数字を個別に整形し、欠落字形がなく、指定した背景色と文字の画素がメモリに書かれることを検査する。GPU 対応版もこの試験では EGL を使わない。クロスビルド時は試験を起動せず、実行物と同じ場所にコピーされた DLL のインポート・エクスポートを `llvm-readobj` で調べる。MinGW での確認結果 を参照。

### Windows の Rust 実行試験

MSVC 用の `libreskia.dll` と `libreskia.lib` を使う。CPU は ANGLE の設定を外す。GPU は `REML_GUI_ANGLE_INCLUDE_DIR` と `REML_GUI_EGL` にヘッダーの親と検証済みの `libEGL.dll` の絶対パスを指定する。各構成で次の試験を実行する。

```powershell
cargo test --locked --manifest-path runtime/Cargo.toml --lib std_gui::win32::tests::desktop_lifecycle -- --ignored --test-threads=1
```

GPU 構成では `cargo test --locked --manifest-path runtime/Cargo.toml --test gui_frame_gpu` も実行する。2窓で「得点 42」を描き、確定文字の Undo、別スレッドからの起床、全画面化、古い閉鎖応答の拒否を試す。GPU 試験では復旧後の再描画と一方の窓を閉じた後の提示も確認する。通常構成の公開 AOT は Windows GUI を対象に含めない。

静的ライブラリの組み込みは、両構成それぞれで `python libraries/native/tests/run-link-windows.py` を実行する。Python 3、`clang-cl`、`lld-link`、`llvm-readobj` を使う。同じ Cargo 実行の出力から C と Rust の静的ライブラリを取り出し、[LLVM のリンク試験](../../../compiler/backend/llvm/tests/gui_windows_link.rs) に渡す。実行物が Reskia を参照し、実行物と Reskia が EGL と GLES を直接リンクしないことを検査する。起動時には GUI 権限を要求せず、窓を作らない。

### Windows の GUI AOT 試験

Windows x86_64 MSVC の開発者用 PowerShell と対話セッションで、前節の `link` が成功した構成を使う。LLVM 19、構築済みのフロントエンドと LLVM バックエンドを指定する。必要な DLL を PATH に含める。以下の実機試験は未実行。

```powershell
$env:REML_FRONTEND = (Resolve-Path compiler/frontend/target/debug/reml_frontend.exe).Path
$env:REML_BACKEND = (Resolve-Path compiler/backend/llvm/target/debug/reml_backend.exe).Path
$env:REML_LLVM_MC = (Get-Command llvm-mc.exe).Source
python libraries/native/tests/run-link-windows.py aot
if ($LASTEXITCODE) { exit $LASTEXITCODE }
$env:REML_DESKTOP_EXAMPLES = "$work/手動 GUI"
python libraries/native/tests/run-link-windows.py examples
```

[起動スクリプト](run-link-windows.py) は試験用の `reml_contracts/windows-gui-probe` を CLI とリンク対象のランタイムの両方で有効にする。CLI 自体の構築時には GUI の環境変数を外す。検証対象は `std.gui` のみ。通常ビルド、GNU ABI、ARM64、GPU 計算、メディアの判定を変更しない。実行物のメタデータには `not_audited` を要求する。

`aot` は [共通の3例](../../../tools/reml/tests/std_gui.rs) を各1回ビルドし、起動権限ありは0、なしは43で終了することを確認する。各起動は30秒で打ち切る。`examples` は未使用の絶対パスに `canvas.exe`、`tickets.exe`、`game.exe` を保存する。手動版では `REML_DESKTOP_SMOKE` を外す。CPU または GPU の自動試験版を作る場合はそれぞれ `Cpu` または `Gpu` を指定する。描画方式の期待値を検査するのは矩形例。ANGLE D3D11 自体は先に実窓の GPU 試験で確認する。

### Windows の計測

前節の CPU と試験用 GPU それぞれで、対話セッションの倍率とリフレッシュレート、機種、OS、電源条件を記録し、`python libraries/native/tests/run-link-windows.py measure` を実行する。3回分のログを残す。フォーカスが必要なため、計測中は窓を操作しない。仮想の入力はキーボードやマウスを使用しない。

[共通の計測処理](../../../runtime/tests/gui_events/desktop.rs) は論理寸法192×128の窓を作り、初回提示要求、静止2秒間の通知数、合成した起床から提示要求の復帰まで120回、ゲーム描画の最初の8回を除く120回を測る。[Win32 の計測](../../../runtime/tests/gui_events/windows_metrics.rs) でクライアント領域と DPI を照合し、プロセスの最大ワーキングセットを KiB 単位で記録する。起床数はアプリが受信した通知に限る。実機での値と性能目標は未確定。

### Windows の移設試験

[移設用のスクリプト](windows_stage.py) は x86_64 MSVC 用。配布の承認には使用しない。開発側は Python 3.12 以降と `llvm-readobj` を使用し、リポジトリのルートで実行する。`$work` は既存の絶対パス。以下の出力先はすべて未作成とし、試験用の CLI には `orc-jit` を含める。`$cli` はその実行物の絶対パス。必要な Cargo パッケージをあらかじめ取得しておく。

```powershell
cargo xtask native-notices cli x86_64-pc-windows-msvc "$work/notices-cli"
if ($LASTEXITCODE) { exit $LASTEXITCODE }
cargo xtask native-notices gui x86_64-pc-windows-msvc "$work/notices-gui"
if ($LASTEXITCODE) { exit $LASTEXITCODE }
python -B libraries/native/tests/windows_stage.py cli $cli "$work/cli" "$work/notices-cli"
```

次の処理を CPU と試験用 GPU の構築先ごとに行う。前節の公開 AOT が通ったものに限定する。CPU は `$mode = 'cpu'` とし、ANGLE の環境変数を外す。固定ソース版は `$mode = 'gpu-source'` とし、`REML_GUI_ANGLE_SDK` に移設した SDK の絶対パスを設定する。従来の試験用 GPU は `$mode = 'gpu-test'` とし、`REML_TEST_ANGLE_DIR` に照合済みの `libEGL.dll`、`libGLESv2.dll`、同一の取得元の `LICENSE` と `LICENSES.chromium.html` を置いた絶対パスを指定する。支援技術を使う場合は `REML_GUI_ACCESSKIT_DIR` を維持する。

```powershell
if ($mode -eq 'gpu-source') {
    $env:REML_GUI_ANGLE_INCLUDE_DIR = "$env:REML_GUI_ANGLE_SDK/include"
    $pin = python -B libraries/vendor/angle/source/windows.py --verify "$env:REML_GUI_ANGLE_SDK"
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    $env:REML_GUI_EGL = $pin
    $env:REML_DESKTOP_SMOKE = 'Gpu'
} elseif ($mode -eq 'gpu-test') {
    $pins = foreach ($name in 'libEGL.dll','libGLESv2.dll') {
        (Get-FileHash -Algorithm SHA256 -LiteralPath "$env:REML_TEST_ANGLE_DIR/$name").Hash.ToLowerInvariant()
    }
    $env:REML_GUI_EGL = 'bundle:' + ($pins -join ':')
    $env:REML_DESKTOP_SMOKE = 'Gpu'
} elseif ($mode -eq 'cpu') {
    $env:REML_GUI_EGL = $null
    $env:REML_GUI_ANGLE_INCLUDE_DIR = $null
    $env:REML_DESKTOP_SMOKE = 'Cpu'
} else { throw '構成が未指定です' }
foreach ($kind in 'examples','save-measure') {
    $env:REML_DESKTOP_EXAMPLES = "$work/build-$mode-$kind"
    python -B libraries/native/tests/run-link-windows.py $kind
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    python -B libraries/native/tests/windows_stage.py $mode $env:REML_DESKTOP_EXAMPLES "$work/$mode-$kind" "$work/notices-gui"
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
}
```

実行物の隣に Reskia と必要な場合は AccessKit、`lib` には試験用 GPU でのみ ANGLE を置く。CLI と CPU では ANGLE がなくても起動することを確認する。`links.json` の `external` には同梱していないインポート先を記録する。OS と VC ランタイムなどの前提を移設先と照合する。開発機の DLL を自動で複製しない。実行時の追加読み込み、署名、LLVM、内包依存物などの表示内容は別途確認する。

移設時には出力した `manifest.json` の SHA-256 を別途記録する。開発用ツールのない Windows の標準ユーザーで、信頼できる各フォルダを別名に移設し、Python とこのスクリプトだけを用意する。`$folder` に移設先、`$sha` に移設前に記録した対応する値を指定する。`verify` は移設後の全ファイルと構成を照合する。`run` は同じ照合後、検索先を System32 に限定して実行する。CLI は初回と続く20回、各公開例は権限なし・あり、計測用は3回実行する。開発ツールの検索だけでクリーンな環境とは断定できないので、OS の導入状態、前提のランタイムと機器情報も記録する。

```powershell
python -B windows_stage.py verify $folder $sha
if ($LASTEXITCODE) { exit $LASTEXITCODE }
python -B windows_stage.py run $folder $sha
```

## Linux の実窓試験

Wayland のクライアントとサーバーの開発ファイル、wayland-scanner、wayland-protocols、libxkbcommon、XKB の配列データ、Linux の入力イベントヘッダー、PangoFT2 1.50 以降と Fontconfig の開発ファイル、DejaVu と Noto CJK のフォント、pkg-config、CMake、C17 コンパイラー、ヘッドレスバックエンド、kiosk-shell と desktop-shell を含む Weston を用意する。実窓の試験ごとに専用のコンポジターを起動し、試験のあとで終了する。単独の試験は kiosk-shell、複数の窓と連続起動は desktop-shell を使う。Alpine では `weston-shell-desktop` も必要。`build` は書き込み可能な短いパスにする。

```sh
sh libraries/native/tests/run-wayland.sh "$build/cpu"
sh libraries/native/tests/run-wayland.sh "$build/egl" -DANGLE_INCLUDE_DIR="$headers"
```

[Wayland の窓の試験](window_wayland.c) は `libgamehost` に対し、同じ提示の前に通知を予約して取り消し、別の通知を予約する。取り消した通知が届く、次の通知が届かない、重複する場合は失敗する。CI の Weston では C による CPU 提示を検査する。Reskia と ANGLE を用意した環境では同じ手順を GPU にも適用する。

[文字配置の試験](text_pango.c) では日本語の禁則、結合文字、絵文字、双方向混在、代替フォント、キャレットの位置と選択区間を調べる。`window_host_wayland_input` は実際の XKB 配列と模擬イベントで編集・ゲームの優先順、押下と解放、フォーカス取得前に始まるドラッグ、スクロールを調べる。`window_wayland_cpu` は実窓への入力の登録、重複の拒否、解除、起床、初回の configure、共有メモリ、矩形の移動、2倍の出力、フレーム通知、閉鎖を確認する。2番目の構成は試験用の EGL で `wl_display` と `wl_egl_window` の受け渡しと失敗時の解放を確認する。実際の ANGLE Vulkan を試すには `-DANGLE_EGL_LIBRARY=/絶対パス/libEGL.so` も指定し、Wayland 対応ビルド、同じ版の GLES と利用可能な Vulkan ドライバーを用意する。`window_wayland_vulkan` の成功時だけ GPU の接続・画素読み戻しを確認済みとする。

`wayland_desktop` は同じ Weston に2窓を表示し、2番目の窓で閉鎖を取り消してから再度要求する。古い応答と重複した応答を拒否し、確定後に最初の窓へ再描画する。全窓の閉鎖後もコンポジターを残し、構成に応じて Rust の CPU、GPU を続けて起動し、最後に C から再接続する。Weston 14.0.2 の kiosk-shell は閉鎖後の再描画通知が届かず、C の後に Rust の窓を開くと Weston が停止する場合があるため、複数窓の合否を desktop-shell で判定する。

### Linux のゲームパッド

`linux/joystick.h` があれば [監視処理](../libraries/libgamehost/joystick.c) と [試験](gamepad_linux.c) を組み込む。通常の Wayland 試験で `gamepad_linux` が実行される。パイプに Linux の `js_event` 列を渡し、二重押下、ボタンとハットの重複、軸反転時の解放順、初期状態の再送、切断、過負荷、入力のない待機からの終了を検査する。再接続時の番号は同じスロットを再割り当てして調べる。実機の検出や権限はこの試験に含まれない。

実機では読み取り可能な `/dev/input/js0`〜`js15` を対象に、[ゲーム例](../../../tools/reml/tests/fixtures/graphics/system-game.reml) を起動する。入力がない間は監視スレッドが待機し、最初の入力でゲームの受信口を起こす。接続中の初期値は新規押下として扱わない。フォーカスのあるゲームで左右の移動、南ボタンでの休止と再開、方向を保持したままの切断、再接続を順に試す。筐体のボタン表示は製品ごとに異なる。イベントの番号は南・東・左・右・上・下が1〜6。切断後に保持が残らないことを画面で調べる。機器番号の確認時は `Gui.game_frame` の返す `device` と `disconnected` を記録し、再接続で機器番号が変わることを確認する。機器やヘッダーがない場合はキーボードで継続できる。

### ゲーム音声

Linux は OpenAL Soft の開発用ヘッダーが見つかれば音声を組み込む。Ubuntu のパッケージ名は `libopenal-dev`。実行時には最初の音源を作る時だけ OS 側の `libopenal.so.1` を開く。ヘッダーのないビルド、ライブラリの欠落、出力が使えない場合には音源の生成が失敗する。GUI やゲームの描画は継続できる。

```sh
sh libraries/native/tests/run-wayland.sh "$work/audio" -G Ninja -DREML_TEST_OPENAL_WAVE=ON
```

[WAV の読み取りと再生](game_audio.c) は `null` ドライバーと無効なドライバーで成功と失敗を試す。上の設定では Python 3 と OpenAL Soft の `wave` 出力を使い、[波形](check-game-audio.py) に再生・無音・復帰の3区間があることを検査する。実デバイスは使わない。

GNU arm64 の [計測用実行物](#linux-の計測) は、ハッシュを確認した後で次のように直接実行すると、計測終了後に無音1秒の再生試験も行う。1200ミリ秒の休止後に再開でき、描画しない間にも自然に終了し、再生中の音源も破棄できることを確認する。

```sh
(cd "$work/計測 CPU" && sha256sum --quiet -c SHA256SUMS)
sh libraries/native/tests/run-wayland.sh --client audio --seat env \
  REML_TEST_GUI_EVENTS=1 REML_TEST_GUI_AUDIO=1 ALSOFT_DRIVERS=null "$work/計測 CPU/measure"
```

### Linux の Reskia 接続試験

[Reskia の取り込み範囲と基準版](../../vendor/skia/sync.md)を確認する。RS-001 は基準版に含まれる。上記に加えて Rust 1.87、C++20、CMake 3.26.4 以降、Ninja、FreeType、Expat、JPEG、PNG、WebP、SharpYUV の開発環境が必要。次の手順では固定版を未使用の作業先に展開する。元のチェックアウトに変更を加えない。リポジトリ直下で `work` に新規ディレクトリの絶対パス、`reskia` に元の Git リポジトリを指定する。

```sh
mkdir "$work"
git -C "$reskia" archive 579b026e0c95cffa439bdd646de0e97a41c50ddb skia cmake LICENSE THIRD_PARTY_NOTICES.md | tar -xf - -C "$work"
cmake -S "$work/skia/modules/skcms" -B "$work/color" -G Ninja -DCMAKE_POSITION_INDEPENDENT_CODE=ON
cmake --build "$work/color" -j3
cmake -S "$work/skia" -B "$work/rs" -G Ninja -DCMAKE_PROJECT_INCLUDE="$PWD/libraries/vendor/skia/reskia-linux.cmake" \
  -DRESKIA_DEPS_MODE=system -DCMAKE_LIBRARY_PATH="$work/color" \
  -DRESKIA_ENABLE_FONTCONFIG_CAPI=ON -DRESKIA_BUILD_TESTS=OFF
cmake --build "$work/rs" --target reskia -j3
sh libraries/native/tests/run-wayland.sh "$work/draw" -G Ninja \
  -DRESKIA_SOURCE_DIR="$work/skia" -DRESKIA_BUILD_DIR="$work/rs" -DREML_TEST_RUST=ON
```

両ディレクトリを指定すると `window_wayland_cpu` は Pango が選んだフォントのパスとコレクション内の番号を使い、Reskia で「得点 42」を描く。背景の青と矩形の赤にはない緑成分を数えて描画を確認し、共有メモリで提示する。日本語のグリフ番号は `text_pango` でも検査する。どちらも公開 Reml の試験とは別に記録する。

[Linux 用の構成](../../vendor/skia/reskia-linux.cmake) は固定版で不足していたフォント関連の3ファイル、JPEG、PNG、Expat、WebP と WebP の分離処理をリンクする。SVG モジュールがない構成で SVG 型用の C API を除外し、共有ライブラリの未解決シンボルを検出する。`REML_TEST_RUST` を有効にすると [実窓試験](frame_wayland.rs) が Rust のフレーム・部品・ゲームと入力の単体試験を実行する。実窓では [共通のゲーム再生](game_wayland.rs) を使い、60 Hz の固定更新にキーの押下と解放を渡す。親子変換を使って画像を x=8、40、8 と移し、日本語の得点と一時停止ボタンを重ねて3回提示する。CPU で画像の色、文字の画素、部品の背景色を読み戻す。ボタンの押下・解放を模擬し、その後の更新が止まることを確認する。実入力と音声は含まない。

### Wayland の ANGLE Vulkan

上の CPU 試験と同じソースと skcms を使う。`headers` は EGL・GLES3・KHR ヘッダーの親ディレクトリ、`angle` は試験用の `libEGL.so`、`libGLESv2.so`、対応する Vulkan ローダーを用意したディレクトリとする。どちらも絶対パスを指定する。Vulkan の実装は `vulkaninfo --summary` で識別し、ソフトウェア描画をハードウェアでの計測から分ける。

```sh
cmake -S "$work/skia" -B "$work/gles" -G Ninja -DCMAKE_PROJECT_INCLUDE="$PWD/libraries/vendor/skia/reskia-linux.cmake" \
  -DRESKIA_DEPS_MODE=system -DCMAKE_LIBRARY_PATH="$work/color" \
  -DRESKIA_ENABLE_FONTCONFIG_CAPI=ON -DRESKIA_BUILD_TESTS=OFF \
  -DRESKIA_ENABLE_GPU_GANESH=ON -DRESKIA_ENABLE_GPU_GLES=ON
cmake --build "$work/gles" --target reskia -j3
LD_LIBRARY_PATH="$angle" sh libraries/native/tests/run-wayland.sh "$work/vk" -G Ninja \
  -DANGLE_INCLUDE_DIR="$headers" -DANGLE_EGL_LIBRARY="$angle/libEGL.so" \
  -DRESKIA_SOURCE_DIR="$work/skia" -DRESKIA_BUILD_DIR="$work/gles" \
  -DREML_TEST_RUST=ON -DREML_TEST_GANESH=ON
```

`window_wayland_vulkan` はレンダラーに ANGLE と Vulkan が含まれることを確認する。矩形の移動、上下の向き、倍率変更、描画先を外した後の再提示を検証する。Ganesh 有効時は「得点」の画素も読み戻す。`rust_wayland_vulkan` は別の Weston で同一スレッドからの二重初期化と別スレッドからの利用を拒否し、喪失を模擬して再初期化後の古い世代を拒否する。同じ文字と画像の ID で再描画する。

[Cargo の実窓試験](../../../runtime/tests/gui_frame_gpu.rs) も Linux では [同じクライアント](wayland_client.rs) を使う。`REML_GUI_RESKIA_SOURCE_DIR`、`REML_GUI_RESKIA_BUILD_DIR`、`REML_GUI_ANGLE_INCLUDE_DIR` に、上の `$work/skia`、`$work/gles`、`$headers` を設定する。検証用の Weston と信頼できる EGL の絶対パスを指定して実行する。

```sh
LD_LIBRARY_PATH="$work/gles:$angle" REML_GUI_EGL="$angle/libEGL.so" \
  sh libraries/native/tests/run-wayland.sh --client cargo-gpu \
  cargo test --locked --manifest-path runtime/Cargo.toml --test gui_frame_gpu
```

[窓とゲームの結合試験](../../../libraries/std/gui/src/wayland.rs) は同じ設定で desktop-shell を起動する。ヘッドレス環境でフォーカス取得だけを模擬し、フレーム通知はコンポジターから受ける。上記と同じ環境変数を設定する。musl で動的ライブラリを使う構成では `RUSTFLAGS="-C target-feature=-crt-static"` を指定する。

```sh
LD_LIBRARY_PATH="$work/gles:$angle" REML_GUI_EGL="$angle/libEGL.so" \
  sh libraries/native/tests/run-wayland.sh --client cargo-host --desktop-client \
  cargo test --locked --manifest-path runtime/Cargo.toml --lib \
  std_gui::wayland::tests::desktop_lifecycle -- --ignored --nocapture --test-threads=1
```

CPU だけで両方の窓を検査するときは、`REML_GUI_EGL` と `REML_GUI_ANGLE_INCLUDE_DIR` を外し、`REML_GUI_RESKIA_BUILD_DIR` と `LD_LIBRARY_PATH` を CPU 版 Reskia の場所にして、同じ `cargo-host` の試験を実行する。

### Linux の静的ランタイムのリンク

[リンク試験](run-link-linux.sh) は Python 3、Cargo、Clang、readelf を使う。C コンパイラの実行ファイルを `CC` で指定できる。前節と同じ Reskia のソースとビルドを用意し、CPU 版から順にリポジトリのルートで実行する。musl の場合は前節の `RUSTFLAGS` も必要。

```sh
export REML_GUI_RESKIA_SOURCE_DIR="$work/skia"
unset REML_GUI_ANGLE_INCLUDE_DIR REML_GUI_EGL
REML_GUI_RESKIA_BUILD_DIR="$work/rs" sh libraries/native/tests/run-link-linux.sh
REML_GUI_RESKIA_BUILD_DIR="$work/gles" REML_GUI_ANGLE_INCLUDE_DIR="$headers" \
  sh libraries/native/tests/run-link-linux.sh
```

同じ Cargo 実行で生成した Rust と C の両アーカイブを特定し、[LLVM のリンク引数](../../../compiler/backend/llvm/src/runtime_link.rs) で [受信・描画・ゲームの ABI を参照する実行物](../../../compiler/backend/llvm/tests/gui_linux_link.rs) を作る。`readelf` で直接依存を調べ、環境変数を空にして起動する。GPU 版のみ Wayland EGL を必要とし、どちらも起動時の ANGLE の直接リンクは不要。描画には別途、前節の試験が必要。公開 AOT の判定には GNU 環境での Reml 3例を使う。

### Linux GNU arm64 の公開 AOT

[リンク試験](run-link-linux.sh) の `aot` は、同じ静的ライブラリの組を使って [公開 CLI の試験](../../../tools/reml/tests/std_gui.rs) を動かす。Linux GNU arm64、Rust 1.95、LLVM 19 の開発ファイル、Clang、Make、前節の Reskia、Weston 13 の X11 バックエンドと desktop-shell、Xvfb、xauth、xdotool を用意する。`work` に書き込み可能な短い絶対パスを使う。ホストの開発環境に合わせて LLVM の場所を変更する。GUI を構築する Rust の出力は `$CARGO_TARGET_DIR/gui-static` に分ける。

```sh
export PATH="/usr/lib/llvm-19/bin:$PATH"
export LLVM_CONFIG=/usr/lib/llvm-19/bin/llvm-config REML_LLVM_MC=/usr/lib/llvm-19/bin/llvm-mc
export CC=clang CXX=clang++ CARGO_TARGET_DIR="$work/target"
export REML_FRONTEND="$CARGO_TARGET_DIR/debug/reml_frontend" REML_BACKEND="$CARGO_TARGET_DIR/debug/reml_backend"
export REML_GUI_RESKIA_SOURCE_DIR="$work/skia" REML_GUI_RESKIA_BUILD_DIR="$work/rs"
unset REML_GUI_EGL REML_GUI_ANGLE_INCLUDE_DIR
make -C runtime/native runtime
cargo test --locked --manifest-path compiler/backend/llvm/Cargo.toml --test backend_cli --no-run
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test typeck_portable typeck_std_gui:: --no-run
sh libraries/native/tests/run-link-linux.sh link
sh libraries/native/tests/run-wayland.sh --client aot --seat sh libraries/native/tests/run-link-linux.sh aot
```

`--seat` は Xvfb の中だけで Weston を起動し、仮想キーボードのフォーカスを Weston に渡す。Reml のアプリは Wayland を使い、`DISPLAY` は渡さない。矩形、チケット、ゲームの入口だけを自動操作に変える。もう1件は [未接続の OS 機能](../../../tools/reml/tests/fixtures/graphics/system-wayland.reml) で、クリップボード、通知、支援技術の失敗を確認する。各例で権限ありは終了値0、なしは43を要求する。

<a name="high-wayland"></a>
#### Linux GNU arm64 の高水準 GUI とゲーム

上記の公開 AOT と同じ準備を行い、`REML` にビルド済みの `reml` の絶対パスも指定する。`high` は [ビルド補助の試験](../../../tools/reml/examples/gui_build/tests.rs)を実行する。CPU 構成では `REML_GUI_EGL` と ANGLE 関連の設定を外す。`REML_HIGH_FILTER` で試験名を絞れる。件数が0なら設定を見直す。

```sh
dbus-run-session -- sh libraries/native/tests/run-wayland.sh --client high --seat \
  sh libraries/native/tests/run-link-linux.sh high
```

[GPU 用の構成](#linux-の移設試験)に切り替えたら、`REML_GUI_EGL` に同じ構成の `libEGL.so` の絶対パスを指定して `REML_HIGH_FILTER=drawing_gpu` を付けて繰り返す。ソフトウェア Vulkan の結果は実 GPU での計測と別記する。

次節の AccessKit と AT-SPI の準備後、入力を自動で与えない高水準版のチケットも作成できる。`REML_HIGH_MANUAL` には新しいディレクトリを指定する。ボタンが横並びで同じ高さにあること、役割、有効状態、4枚時の割引表示を AT-SPI から調べる。Orca は右のボタンをポインターで操作する。実行物の階層から横配置を判定するため、生成したパスを保つ。

```sh
REML_HIGH_MANUAL="$work/high-manual" REML_HIGH_FILTER=tickets_high \
  dbus-run-session -- sh libraries/native/tests/run-wayland.sh --client high-manual --seat \
  sh libraries/native/tests/run-link-linux.sh high
tickets="$work/high-manual/build/reml/tickets_high/native/program"
sh libraries/native/tests/run-wayland.sh --client high-ax --desktop-client \
  python3 libraries/native/tests/check-tickets-atspi.py "$tickets"
python3 libraries/native/tests/check-tickets-orca.py "$tickets"
```

#### Linux GNU arm64 の AT-SPI

上記と同じ環境で [AccessKit C 0.23.2 の固定ソース](../../vendor/accesskit/linux-source.cmake) を使う。公式 ZIP の Linux 用ライブラリは x86 系に限られる。検証用に Rust の共有版を作る。保存済みのアーカイブを使う場合は `-Darchive=/絶対パス/ソース.tar.gz` を追加する。ネットワークを使わない場合は Cargo の依存キャッシュも用意しておく。

```sh
cmake -Dout="$work/ax-sdk" -P libraries/vendor/accesskit/linux-source.cmake
export REML_GUI_ACCESSKIT_DIR="$work/ax-sdk"
export REML_DESKTOP_EXAMPLES="$work/ax-examples"
unset REML_DESKTOP_SMOKE
sh libraries/native/tests/run-link-linux.sh link
sh libraries/native/tests/run-link-linux.sh examples
sh libraries/native/tests/run-wayland.sh --client probe --desktop-client \
  python3 libraries/native/tests/check-tickets-atspi.py "$REML_DESKTOP_EXAMPLES/tickets"
```

[別プロセスの操作試験](check-tickets-atspi.py) は Ubuntu の at-spi2-core、dbus-daemon、gsettings-desktop-schemas、python3-gi、python3-pyatspi を使う。専用の D-Bus セッションで「星の劇場」を起動する。ボタンの名前、役割、有効状態、論理矩形と「増やす」3回、「減らす」1回での合計 800、1,600、2,400、2,800、2,400 円を照合する。手動例を試験側から終了するので、閉鎖の応答試験は `aot` で行う。読み上げの確認は別に行う。

移設には [AccessKit の表示文書](../notices/README.md#accesskit-c-の-linux-gnu-arm64-用ソース) を含める。手動例なら `stage-linux.sh cpu` の出力先にある `tickets` に対して上の試験を繰り返す。次節の自動実行用の入口とは区別する。

#### Linux の Orca からチケットを操作する

Ubuntu 24.04 の上記の環境に orca 46.1、speech-dispatcher、speech-dispatcher-espeak-ng、gir1.2-gtk-3.0 を追加する。試験は専用 VM で行う。前節で生成した手動版を渡す。

```sh
python3 libraries/native/tests/check-tickets-orca.py "$REML_DESKTOP_EXAMPLES/tickets"
```

[Orca 操作試験](check-tickets-orca.py) は一時ホーム、専用 D-Bus、Xvfb 内の Weston、ALSA の null 出力を使う。Tab で選んだ「増やす」に対して、Orca 自身の標準クリック処理 `leftClickReviewItem` を一度呼ぶ。続いて Enter、マウスの順で同じボタンを押す。AT-SPI 上の金額は 800、1,600、2,400、2,800 円。Tab で「減らす」へ移り、金額が変わらないことも確認する。マウスの位置は倍率2の描画色と寸法から求める。

両ボタンの名前と役割を Orca の発話ログと Speech Dispatcher から音声合成モジュールへの送信結果で照合する。Orca のショートカットの割り当て、音の聞き取り、日本語の発音は未検証。

#### Linux の移設試験

`run-link-linux.sh aot` は公開例の生成に使う CLI を描画依存なしで別に構築する。`sh libraries/native/tests/stage-linux.sh cli "$CARGO_TARGET_DIR/debug/reml" "$work/移設 CLI"` で、Wayland、Reskia、ANGLE、Vulkan への直接依存がないこと、`--version` で起動することを確認できる。OS 側に LLVM 19 などの実行時ライブラリが必要。CLI 単体の起動確認は、コンパイラー一式を使ったビルドとは別に記録する。

`examples` で実行物を新しいディレクトリに保存する。`REML_DESKTOP_SMOKE` を指定すると自動試験用になり、矩形では指定した描画方式との一致も検査する。手動操作にはこの変数を外す。[移設](stage-linux.sh) は patchelf と readelf で動的リンク先を検査し、実行物の隣の `lib` を参照するよう変更する。[起動試験](check-linux.sh) は3例の SHA-256 を検査し、開発用環境変数を渡さず、権限拒否、表示先なし、正常起動を試す。各実行の上限は30秒。

```sh
REML_DESKTOP_EXAMPLES="$work/cpu" REML_DESKTOP_SMOKE=Cpu sh libraries/native/tests/run-link-linux.sh examples
sh libraries/native/tests/stage-linux.sh cpu "$work/cpu" "$work/移設 CPU"
sh libraries/native/tests/run-wayland.sh --client moved --seat sh libraries/native/tests/check-linux.sh "$work/移設 CPU"
```

表示文書には [固定した Reskia](../../vendor/skia/sync.md) の `LICENSE` と `THIRD_PARTY_NOTICES.md` および同文書に列挙された各サブモジュールの文書が必要。固定版から `$work` に同じ相対パスで展開する。Rust は `cargo xtask native-notices gui aarch64-unknown-linux-gnu` で収集する。別の端末で収集済みなら、`REML_RUST_NOTICES` に出力ディレクトリを指定する。構成、ロックファイルと各文書のハッシュを照合する。

Ubuntu / Debian では移設前に `export REML_DEBIAN_NOTICES=1` を指定すると、CLI、CPU、試験用 GPU の各構成で [OS 依存一覧](collect-linux-notices.py) と表示文書が `notices/system` と `SHA256SUMS` に入る。Python 3.9 以上と dpkg が必要。`ldd` を使うため、手元で構築した信頼できる実行物に限って使う。移設時の解決先とパッケージを再確認するには同じ開発機で次を実行する。

```sh
python3 libraries/native/tests/collect-linux-notices.py --verify "$work/移設 CPU" "$work/移設 CPU/notices/system"
```

実行中に読み込む OpenAL、Vulkan のドライバーやビルド時のヘッダーは、対象を調べて別途記録する。例えば `python3 libraries/native/tests/collect-linux-notices.py "$work/移設 CPU" "$work/追加調査" --extra /usr/include/AL/al.h` とする。`--extra` は複数指定でき、照合時も同じ引数を渡す。[小さな構成での試験](test-linux-notices.sh) は `libopenal-dev` を導入した Ubuntu で実行する。

固定ソースで作る `gpu-source` は Linux 用 SDK の設定と移設 に従う。従来の `gpu-test` では `angle` に、同じ版の EGL、GLES、Vulkan ローダー、`LICENSE`、`LICENSES.chromium.html` を置く。前節の Ganesh とヘッダーの設定を使う。`Gpu` を要求した矩形の試験は CPU へ切り替わると終了値38になる。

```sh
export REML_GUI_RESKIA_BUILD_DIR="$work/gles" REML_GUI_ANGLE_INCLUDE_DIR="$headers"
export REML_GUI_EGL="$angle/libEGL.so"
sh libraries/native/tests/run-wayland.sh --client gpu --seat sh libraries/native/tests/run-link-linux.sh aot
pin=$(cd "$angle" && sha256sum libEGL.so libGLESv2.so libvulkan.so.1 | awk '{print $1}' | paste -sd: -)
REML_GUI_EGL="bundle:$pin" REML_DESKTOP_EXAMPLES="$work/gpu" REML_DESKTOP_SMOKE=Gpu \
  sh libraries/native/tests/run-link-linux.sh examples
sh libraries/native/tests/stage-linux.sh gpu-test "$work/gpu" "$work/移設 GPU"
sh libraries/native/tests/run-wayland.sh --client moved-gpu --seat sh libraries/native/tests/check-linux.sh "$work/移設 GPU"
```

移設先には OS の Wayland、Pango、フォントと Reskia の依存ライブラリが必要。試験専用の配置であり、配布前に利用条件、表示、署名の確認が必要。

#### Linux の計測

[計測プログラム](../../../runtime/tests/gui_events/desktop.rs) は GNU arm64 上の `gui_events` で動く。`measure` で構築し、移設先で同じ `check-linux.sh` を使う。CPU は ANGLE 関連の変数を外し、GPU では上記の固定値を使う。

```sh
# CPU
REML_DESKTOP_EXAMPLES="$work/measure-cpu" sh libraries/native/tests/run-link-linux.sh measure
sh libraries/native/tests/stage-linux.sh cpu "$work/measure-cpu" "$work/計測 CPU"
sh libraries/native/tests/run-wayland.sh --client times-cpu --seat sh libraries/native/tests/check-linux.sh "$work/計測 CPU"

# GPU のビルド設定に切り替えた後
REML_GUI_EGL="bundle:$pin" REML_DESKTOP_EXAMPLES="$work/measure-gpu" sh libraries/native/tests/run-link-linux.sh measure
sh libraries/native/tests/stage-linux.sh gpu-test "$work/measure-gpu" "$work/計測 GPU"
sh libraries/native/tests/run-wayland.sh --client times-gpu --seat sh libraries/native/tests/check-linux.sh "$work/計測 GPU"
```

自前の ANGLE を使う場合は Linux 用の固定ソースの構築手順 に従い、上記の `REML_GUI_EGL="bundle:$pin"` を `REML_GUI_EGL="$pin"` に、`gpu-test` を `gpu-source` に変更する。`--verify` の出力には `bundle:` が含まれる。

計測開始から最初の提示要求までを、アプリの初期化、EGL 設定（同梱物の SHA-256 照合を含む）、イベント購読と窓作成、描画方式の設定、日本語の文字列などの準備、初回描画の6区間に分ける。CPU では EGL 設定を行わない。集計スクリプトは区間ごとの時間を `startup_ms` に記録し、丸め誤差を考慮して合計と全体の差が0.004ミリ秒を超えたら失敗する。内訳を出力しない旧版の計測用実行物は CPU・GPU とも再構築する。

2秒の静止中に受け取ったイベント、プロセスのコンテキスト切替数、最大常駐量を記録する。192×128の窓を2倍で使い、日本語の得点と矩形を描く。合成した起床から提示要求の復帰までを120回、固定更新による描画は最初の8回を除いて120回計測する。物理入力からモニター表示までの時間やカーネルの割り込み数は測らない。

合成した起床の試行ごとに、起床要求の直前、受信直後、描画コールバックの冒頭、最後の命令の記録直後、`with_frame` 復帰直後を同じ時計で計る。4区間の和と全体の一致を確認する。区間別の中央値と p95 に加え、合計時間を昇順に並べて114番目となる試行の4区間も表示する。区間ごとの p95 は同じ試行とは限らない。最後の区間は Reskia の命令実行と提示処理を含む。Wayland の CPU バッファが使用中の場合は再提示の予約までとなる。

#### 開発用ツールのない Ubuntu arm64 での試験

Ubuntu Base 24.04.5 に、以下の実行用パッケージとその依存だけを追加した。コンパイラー、リンカー、Cargo、CMake を用意せず、一般ユーザーとして起動する。Ubuntu の標準の共有ライブラリと専用 Xvfb を使う。

```text
libllvm19 libwebpdemux2 libjpeg8 libpng16-16t64 libpangoft2-1.0-0 libwayland-egl1 libopenal1
fonts-noto-cjk fonts-dejavu-core fontconfig weston xvfb xauth xdotool mesa-vulkan-drivers python3
```

前節で作った5ディレクトリと [集計スクリプト](measure-linux.py)、[起動試験](check-linux.sh)、[コンポジター起動](run-wayland.sh) の3ファイルだけを試験端末にコピーする。3ファイルは同じ場所に置く。ログ用の新しい作業ディレクトリで実行する。

```sh
env -i HOME="$HOME" PATH=/usr/bin:/bin LANG=C.UTF-8 python3 "$tests/measure-linux.py" \
  "$stage/cli" "$stage/cpu" "$stage/gpu-test" "$stage/measure-cpu" "$stage/measure-gpu"
```

試験は同梱物のハッシュと ANGLE の有無を検査し、CLI の初回と続く20回の起動、CPU・GPU それぞれ9件の起動条件、各3回の描画計測を順に行う。標準出力の末尾に JSON で計測値と各 `SHA256SUMS` の SHA-256 を出力する。計測回数、描画方式、同一項目の重複を検査する。合格目標は機器別に 検証結果 と照合する。

自前の GPU 版と従来の試験版の初回提示を比較する場合、各回で起動順を一つずつずらして各構成を3回計測する。CPU の引数は省略できる。比較専用のため、CLI と公開例の検査は上の手順で別に実行する。

```sh
env -i HOME="$HOME" PATH=/usr/bin:/bin LANG=C.UTF-8 python3 "$tests/measure-linux.py" --compare \
  "$stage/measure-cpu" "$stage/measure-gpu-source" "$stage/measure-gpu-test"
```

SHA-256 計算の影響を調べるときは [リンクスクリプト](run-link-linux.sh) の `measure` を `measure-sha2` に変え、両方の計測用実行物を別のディレクトリに再構築して移設する。Cargo に `--config 'profile.test.package.sha2.opt-level=3'` を指定する。照合対象と期待するハッシュは変えない。

### Wayland の日本語入力

通常の構成では libimebridge の中核、C99 クライアント、`text-input-v3` の試験を行う。`REML_TEST_RUST=ON` では [模擬サーバー](ime_wayland.c) と [Rust の入力欄](ime_wayland.rs) をローカルソケットで接続する。[座席と入力欄の接続](../../../libraries/std/gui/src/ime_wayland.rs) は UI スレッドで借用したオブジェクトを使う。入力欄を破棄してから座席と親の窓を解放する。[AppKit と共通のクライアント](../../../libraries/std/gui/src/ime_client.rs) で選択、未確定文字、確定、Undo、候補位置、古い確定の無視を調べる。

[実際の変換試験](check-wayland-mozc.sh) は Ubuntu 24.04 arm64 上で CPU 用の [gui_events](../../../runtime/tests/gui_events/wayland_mozc.rs) を使う。Xvfb と xdotool、dbus-run-session、Sway 1.9、Fcitx 5.1.7 の Wayland モジュール、fcitx5-mozc 2.28 と日本語フォントを用意する。共有メモリ用の `/dev/shm` が必要。Mozc の学習結果や他のセッションと分離するため、試験専用 VM の一般ユーザーで実行する。専用ユーザー側でビルドする必要はない。

```sh
# 前節の CPU 用計測実行物と同じものを使う
REML_DESKTOP_EXAMPLES="$work/ime" sh libraries/native/tests/run-link-linux.sh measure
sh libraries/native/tests/check-wayland-mozc.sh "$work/ime/measure" "$work/ime-session"
```

`REML_GUI_RESKIA_BUILD_DIR` は CPU の共有ライブラリがある絶対パスとする。移設済みの場合は実行物に設定した参照先を使える。未使用の短い試験ディレクトリを指定する。専用 Xvfb 内の Sway 上に2窓を開き、ローマ字入力で「にほんご」を作る。入力欄の再配置後に空白で「日本語」に変換、Enter で確定して保存対象の版が1回だけ進むことと Undo を検証する。「あ」の変換中に別窓へ移動し、「別」に「い」だけが加わることを確認する。試験のログは `field.log`、`sway.log`、`fcitx.log` に残る。物理モニター間の移動時に候補位置がキャレットに追従するかは実機で別に確認する。

## Linux x86_64 の支援技術

GNU 環境で libatspi、GIO の開発環境、dbus-run-session、AT-SPI サービス、gsettings-desktop-schemas を用意する。`out` は既存のビルドと重ならない絶対パスを使う。

```sh
cmake -Dplatform=linux -Dout="$out/sdk" -P libraries/vendor/accesskit/fetch.cmake
cmake -S libraries/native/libraries/libaccessibilitybridge -B "$out/bridge" \
  -DACCESSIBILITYBRIDGE_LINUX=ON -DACCESSIBILITYBRIDGE_LINUX_EXTERNAL_TEST=ON \
  -Daccesskit_DIR="$out/sdk/accesskit-c-0.23.2"
cmake --build "$out/bridge" --parallel 2
ctest --test-dir "$out/bridge" --no-tests=error --output-on-failure
```

両 OS とも準備時に `-Darchive=<公式 ZIP の絶対パス>` を加えると取得を省ける。展開前に ZIP、構成時に [ヘッダーと静的ライブラリ](../libraries/libaccessibilitybridge/cmake/accesskit-pin.cmake) を照合する。Linux の外部試験は専用 D-Bus で実行し、別プロセスから行の位置、無効な操作、チェック状態、サブメニュー、フォーカス復帰を検査する。読み上げソフトの発話は対象外。
