# サウンドの比較入力と期待値

## S1 の候補比較

[miniaudio 0.11.26](https://github.com/mackron/miniaudio/releases/tag/0.11.26) の [ヘッダー](https://raw.githubusercontent.com/mackron/miniaudio/0.11.26/miniaudio.h) と [LICENSE](https://raw.githubusercontent.com/mackron/miniaudio/0.11.26/LICENSE) を外部の同じディレクトリに置く。利用条件は MIT-0 を選択した。両ファイルを [共通の CMake 設定](../../audio/CMakeLists.txt) の SHA-256 で照合する。取得物をリポジトリに含めず、ビルド中の自動取得は行わない。

```sh
cmake -S libraries/native/tests/audio -B "$out" -DMINIAUDIO_DIR="$sdk" -DCMAKE_BUILD_TYPE=Release
cmake --build "$out"
ctest --test-dir "$out" --verbose
```

機器なしの比較では `-DAUDIO_TEST_HOST=OFF`、仮想機器だけの比較では `-DAUDIO_TEST_MIX=OFF` を指定する。両方を組み込む場合も実装は一つの静的ライブラリで共有する。リソース管理、復号、符号化、信号生成は無効。Unix ではスレッド、動的ロードと数学ライブラリを使う。

[ミキサー比較](mix_probe.c)は各ケースの全出力を一括・64・127・128・256・不規則分割で検査する。比較値はすべて2進数で正確に表現でき、許容誤差は0。候補に渡したメモリ管理関数が読取り中に呼ばれれば失敗する。CPU 時間は試験処理の参考値で、機器の遅延や任意の負荷での実時間性を示すものではない。イベントの順序は S2 の制御処理で別途検証する。

## S2 の回帰試験

上記の機器なし構成の CTest は [libaudiomix](../../libraries/libaudiomix/README.md) の単独試験と [mix_verify.c](mix_verify.c) も実行する。生成器が用意した4形式を読み戻してバイト列を比較し、`pcm/roundtrip-*.wav` を別の復号器で検査できる。5ケース×6分割では全標本、整数化した全バイトと通知の順・位置・件数を照合する。

直接加算と2進分数のフェードは誤差0。PCM は丸めと飽和を適用した整数に完全一致させる。変換は傾き1/512の直線を用い、絶対値1未満での `f32` 丸め誤差の上限である 2⁻²⁵ を許容する。合成器の比較は S7 で別に定める。

## 比較入力の単独生成

実装計画の V1 用に、製品のミキサー・音声機器・外部音源を使わず [fixtures.rs](fixtures.rs) で生成する。リポジトリ直下から[作業環境](../../../../dev/storage/README.md)を準備して実行する。

```sh
work=$(mktemp -d "${REML_WORK_ROOT:?}/runs/audio-fixtures.XXXXXX")
rustc --edition 2021 -Dwarnings --test libraries/native/tests/audio/fixtures.rs -o "$work/test"
"$work/test"
rustc --edition 2021 -Dwarnings libraries/native/tests/audio/fixtures.rs -o "$work/generate"
"$work/generate" "$work/pcm"
```

`commands.csv` の各行は一つの予約。`case` ごとに空のミキサーに先頭から登録し、48 kHz ステレオで320フレームを取り出す。`voice` は試験側の識別子、`clip` は拡張子を除いた入力名。開始位置を含み、停止位置を含まない。`stop` が `-` なら素材の末尾で終了する。`repeat` は素材の反復、`cancel` は描画開始前の取消し、`fade_frames` は発音開始時の等倍から0まで線形に下げる長さ（0なら一定）。`events.csv` はこの操作に対応する論理イベントで、API の名前や GUI に届く時刻から独立している。

| ケース | `expected-*.wav` の基準 |
| --- | --- |
| edges | 0、63、64、127、128、255、256 の7位置。左は8192、右は−16384 |
| gate | 63〜127 の65フレームだけ左右8192。取り消した声は出力しない |
| overlap | 127で左右各24576の2音が重なる。加算中は1.5、最終 PCM は32767 |
| loop | 4フレーム周期で63から繰り返し、128で停止 |
| fade | 64で8192、96で4096、127で128、128で0 |

`edges-周波数-チャンネル数.wav` は44.1・48 kHz の各1・2チャンネル。`silence.wav` は無音、`truncated.wav` は末尾1バイト欠落、`oversize.wav` は宣言したデータ長が実体を超える。生成したファイルは外部作業領域に置く。
