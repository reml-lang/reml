#ifndef AUDIOHOST_H
#define AUDIOHOST_H

#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif

typedef struct ah_host ah_host;
typedef enum {
    AH_OK = 0, AH_INVALID, AH_NO_DEVICE, AH_BUSY, AH_IO_ERROR, AH_LOST, AH_NO_MEMORY
} ah_result;
typedef enum { AH_SYSTEM, AH_VIRTUAL } ah_provider;
enum { AH_EVENT_LOST = 1, AH_EVENT_ROUTE = 2, AH_EVENT_INTERRUPTED = 4, AH_EVENT_RESUMED = 8 };
#define AH_DEFAULT UINT32_MAX

/* 変更可能なバッファは今回の呼び出し中だけ借用する。確保・待機・開閉は禁止。 */
typedef void (*ah_render)(void *user, float *output, uint32_t frames, uint32_t channels);
typedef void (*ah_capture)(void *user, const float *input, uint32_t frames, uint32_t channels);

typedef struct {
    uint32_t sample_rate;
    uint32_t channels;
    uint32_t period_frames;
} ah_format;

/* 列挙と開閉は同じ制御スレッドで行う。出力一覧はホストを作った時点のもの。 */
ah_result ah_create(ah_provider provider, ah_host **out);
uint32_t ah_output_count(const ah_host *host);
const char *ah_output_name(const ah_host *host, uint32_t index);
const char *ah_backend(const ah_host *host);
ah_result ah_open(ah_host *host, uint32_t index, ah_format request, ah_render render, void *user);
/* 入力の権限と OS 側の許可を検査した後、出力とは別のホストで使う。 */
ah_result ah_open_input(ah_host *host, uint32_t index, ah_format request, ah_capture capture, void *user);
ah_format ah_format_client(const ah_host *host);
ah_format ah_format_device(const ah_host *host);
ah_result ah_start(ah_host *host);
ah_result ah_stop(ah_host *host);
uint32_t ah_take_events(ah_host *host);
void ah_close(ah_host *host);
void ah_destroy(ah_host *host);

#ifdef __cplusplus
}
#endif
#endif
