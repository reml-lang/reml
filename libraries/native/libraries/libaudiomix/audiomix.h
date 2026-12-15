#ifndef AUDIOMIX_H
#define AUDIOMIX_H

#include <stdint.h>
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif

typedef enum {
    AM_OK, AM_INVALID, AM_TRUNCATED, AM_MALFORMED, AM_UNSUPPORTED, AM_CAPACITY,
    AM_NO_MEMORY, AM_STALE, AM_LATE, AM_ENGINE, AM_UNBOUNDED
} am_result;

typedef struct {
    uint32_t rate;
    uint32_t channels;
    uint64_t frames;
} am_format;

/* バイト列と並び順を保った f32 配列は別の領域を渡す。容量の単位は要素数。 */
am_result am_wav_info(const uint8_t *src, size_t bytes, am_format *format);
am_result am_wav_read(const uint8_t *src, size_t bytes, float *output, size_t samples);
am_result am_wav_size(am_format format, size_t *bytes);
am_result am_wav_write(am_format format, const float *input, uint8_t *dst,
                       size_t bytes, uint64_t *clipped);
uint64_t am_limit(float *samples, size_t count);

typedef struct am_mixer am_mixer;
typedef struct { uint32_t slot, generation; } am_voice;
typedef struct {
    const float *pcm;
    uint64_t frames, start, fade;
    uint32_t bus, loop;
    float gain, pan;
} am_cue;
typedef enum { AM_START, AM_END, AM_STOP, AM_CANCEL } am_kind;
typedef struct { am_voice voice; uint64_t frame; am_kind kind; } am_event;
typedef enum { AM_INPUT, AM_TAIL, AM_EXPLICIT } am_extent;
#define AM_FOREVER UINT64_MAX

/* 準備側で作成・破棄する。以降は一つの実行スレッドが順に操作する。
   PCM はセッションと同じ周波数、同じチャンネル数の交互配置。
   受理後、終了通知の回収またはミキサー破棄まで変更・解放しない。 */
am_result am_create(uint32_t rate, uint32_t channels, uint32_t voices, uint32_t buses,
                    am_mixer **out);
void am_destroy(am_mixer *mix);
am_result am_play(am_mixer *mix, am_cue cue, am_voice *voice);
/* 有限の生成音。領域の場所と長さは固定し、am_render の直前に同じスレッドから
   次に読む区間だけを書き込める。ループと、処理中の書き換えは禁止。 */
am_result am_play_generated(am_mixer *mix, am_cue cue, am_voice *voice);
am_result am_stop(am_mixer *mix, am_voice voice, uint64_t frame);
/* 短いループの差分。新規ループは現在位置から開始し、退出するループと重なる。
   全件受理できなければ、発音、予約、通知、出力 ID は変化しない。 */
typedef struct { am_voice voice; uint64_t fade; } am_exit;
am_result am_change_loops(am_mixer *mix, const am_exit *exits, uint32_t leaving,
                          const am_cue *cues, am_voice *out, uint32_t entering);
void am_stop_all(am_mixer *mix);
am_result am_bus_gain(am_mixer *mix, uint32_t bus, float gain);
/* バスの基準音量に対する一時的な減衰。長さはフレーム、倍率は 0〜1。 */
am_result am_duck(am_mixer *mix, uint32_t bus, float scale, uint32_t attack,
                  uint32_t hold, uint32_t release);
uint64_t am_position(const am_mixer *mix);
int am_poll(am_mixer *mix, am_event *event);
/* 出力領域は frames × channels 要素。加算後の振幅を保持する。 */
am_result am_render(am_mixer *mix, float *output, uint32_t frames);

/* 以下は機器のコールバック外で使う。変換先の容量は f32 の要素数。 */
am_result am_convert_size(am_format source, uint32_t rate, uint64_t *frames);
am_result am_convert(am_format source, const float *input, uint32_t rate, uint32_t channels,
                     float *output, size_t capacity);
am_result am_length(am_extent mode, uint64_t input, uint64_t tail, uint64_t end, uint64_t *frames);
am_result am_render_wav(am_mixer *mix, uint32_t frames, float *scratch, size_t capacity,
                        uint8_t *dst, size_t bytes, uint64_t *clipped);

#ifdef __cplusplus
}
#endif
#endif
