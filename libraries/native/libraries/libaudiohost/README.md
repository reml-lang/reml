# libaudiohost

出力機器を開閉し、必要なフレーム数を `f32` のインターリーブ形式で要求する C11 ライブラリ。公開境界は [audiohost.h](audiohost.h)。呼び出し側が制御スレッドと音声処理を用意する。GUI やファイルの復号には依存しない。

`ah_create` でホストを作り、出力一覧の番号か `AH_DEFAULT` を使って `ah_open`、`ah_start`、`ah_stop`、`ah_close`、`ah_destroy` を呼ぶ。機器名はホストが所有する。`AH_VIRTUAL` は明示的な試験用。`AH_SYSTEM` から仮想出力に切り替えない。機器の形式と利用者への要求形式は異なる場合がある。処理するフレーム数は毎回コールバックの引数から取る。

出力関数は全フレームを書き、バッファを持ち出さない。利用者データは `ah_close` の完了まで保持する。制御側は `ah_take_events` で停止や経路変更を回収する。同種の通知はビットに集約される。予期しない停止後は閉じて再度開く。機器一覧の再取得にはホストを作り直す。

[最小例](examples/silence.c)は仮想の出力を開いて無音を供給し、停止・解放する。制御側からのみ開閉する。

## 依存物と単独ビルド

[外部依存の miniaudio 0.11.26](https://github.com/mackron/miniaudio/releases/tag/0.11.26) は MIT-0 を選択した。同じディレクトリに [ヘッダー](https://raw.githubusercontent.com/mackron/miniaudio/0.11.26/miniaudio.h) と [LICENSE](https://raw.githubusercontent.com/mackron/miniaudio/0.11.26/LICENSE) を置く。単独構成では CMake が両方の SHA-256 を検査する。

miniaudio 0.11.26 の `miniaudio.h` を置いたディレクトリを指定し、外部作業領域で実行する。

```sh
cmake -S . -B "$out" -DMINIAUDIO_DIR="$sdk"
cmake --build "$out"
ctest --test-dir "$out" --output-on-failure
```

自動試験は仮想機器だけを使用する。`"$out/audiohost_test" --system-silence` は明示的に既定の実出力を開き、無音だけを送る。マイク入力、音量の変更、音が届くまでの測定は行わない。

## 入力

`ah_open_input` は権限と OS の許可を確認した呼び出し側が、出力とは別のホストで使う。`AH_DEFAULT` は開始時点で既定の入力を見つけ、その機器の ID を指定する。見つからないときは `AH_NO_DEVICE` を返す。機器の再列挙を伴うため、開く前の機器名へのポインターは保持しない。

`ah_capture` は受け取ったフレームを呼び出し中だけ読み取れる。バッファが null の場合も時間は進む。入力の経路変更・中断では `AH_EVENT_LOST` も立て、利用者へ別のマイクの音を転送しない。開始のやり直しにはいったん閉じて入力を明示的に開く。自動試験の録音は `AH_VIRTUAL` のみ。

## ライセンス

自作部分には [MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) を選べます。第三者の提供物にはそれぞれの条件が適用されます。[適用範囲](LICENSE)
