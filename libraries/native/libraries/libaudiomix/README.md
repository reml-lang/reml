# libaudiomix

C11 の機器不要ミキサー。[公開 API](audiomix.h) は miniaudio の型を公開しない。ミキサーを作成した側で破棄し、操作は一つのスレッドに直列化する。作成と破棄は機器のコールバック外で行う。

## ループと一時的な減衰

`am_change_loops` は退出する ID と新たな素材を一括で受け取る。全件の引数と発音枠を検査してから、退出フェードと新規ループを同じ位置で開始する。停止通知の回収までは枠が必要。再利用時に以前の素材が混入しないよう、停止した `ma_sound` の先読みを破棄する。この処理は 0.11.26 の内部フィールドに依存するため、更新時には [別の素材で同じ枠を再利用する試験](tests/mixer.c)を行う。

`am_duck` はバスごとに1本の包絡線で `am_bus_gain` の基準音量に倍率を掛ける。下降中の再指定は同じ深さまで、保持中の再指定はその位置から保持期間を延長する。復帰先は変更後の基準音量。変化中は1フレームずつ処理するため、実時間性能は別途測定する。

## 最小例

```c
#include "audiomix.h"
int pair(float output[640])
{
    const float pulse[] = {0.25f, -0.5f};
    am_mixer *m;
    am_result r = am_create(48000, 2, 2, 1, &m);
    if (r != AM_OK) return r;
    am_voice v;
    am_cue c = {pulse, 1, 63, 0, 0, 0, 1, 0};
    r = am_play(m, c, &v);
    c.start = 127;
    if (r == AM_OK) r = am_play(m, c, &v);
    if (r == AM_OK) r = am_render(m, output, 320);
    am_destroy(m);
    return r;
}
```

- `am_create` で発音・命令・通知領域とエンジンの音源ノードを確保する。`am_play` が受理した PCM は借用し、終端通知を `am_poll` で回収するまで、または破棄まで保持する。全枠が使用中なら `AM_CAPACITY`。世代が尽きた枠は再利用しない。
- 処理区間は先頭を含み末尾を除く。自然終了は直前の標本を出した時点で確定する。整数フレームを指定した予約操作は同じ時刻なら受理順。過去の指定は `AM_LATE`。現在位置での停止は即時、未開始なら取消し。停止専用に各枠1件を確保し、複数の停止予約では最も早い時刻を使う。全停止は未開始も含めて今すぐ終了する。
- `gain` とバスの倍率を掛け、ステレオでは `pan` が −1 で左、0 で中央、1 で右。`fade` は等倍から0までのフレーム数、0は一定。`loop` を設定すると素材全体を繰り返す。`am_render` の結果は加算値を保つ。機器手前の `am_limit` と WAV 整数化時だけ ±1 を超える標本を制限し、チャンネル別の標本数を合計する。
- WAV は RIFF の PCM 16 bit、44.1・48 kHz、1・2 ch に対応。復号後は符号付き値を32768で割る。書き出しは32768倍して最近整数に丸め、ちょうど半分ではゼロから遠い側を取る。+1 は32767。非有限値を含む入力は書き込まない。
- `am_convert` は素材の準備時に別領域へ変換する。モノラルは左右に複製し、ステレオからは平均を取る。長さは `ceil(入力長 × 出力周波数 / 入力周波数)`。位置は毎回原点から整数商と剰余で求め、倍精度で線形補間し、末尾は最後の標本を保つ。帯域制限付きの高品質変換は未対応。
- `am_length` は入力長、有限の余韻を足した長さ、明示した終了位置を区別する。無限の区間は `AM_EXPLICIT` で有限の上限を与える。`am_render_wav` は指定長だけ同じミキサーから取り出してメモリ上の WAV を作る。ファイル操作は呼び出し側が担当する。

`am_play_generated` は、次の区間を処理する直前に PCM を書き込める有限の発音。先読みを現在の区間に制限する。ポインタ、チャンネル数と全体の長さは発音後も固定する。

## 依存物と単独ビルド

[外部依存の miniaudio 0.11.26](https://github.com/mackron/miniaudio/releases/tag/0.11.26) は MIT-0 を選択した。同じディレクトリに [ヘッダー](https://raw.githubusercontent.com/mackron/miniaudio/0.11.26/miniaudio.h) と [LICENSE](https://raw.githubusercontent.com/mackron/miniaudio/0.11.26/LICENSE) を置く。単独構成では CMake が両方の SHA-256 を検査する。

miniaudio 0.11.26 の `miniaudio.h` を `$sdk` に置き、外部の作業用ディレクトリを設定する。

```sh
cmake -S . -B "$out" -DMINIAUDIO_DIR="$sdk"
cmake --build "$out"
ctest --test-dir "$out" --output-on-failure
```

[WAV](tests/wave.c) と[発音管理](tests/mixer.c)は機器や GUI に依存しない。ほかの miniaudio 利用者と結合するときは、同じ設定の `audio_miniaudio` ターゲットを親で一度だけ定義する。

## ライセンス

自作部分には [MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) を選べます。第三者の提供物にはそれぞれの条件が適用されます。[適用範囲](LICENSE)
