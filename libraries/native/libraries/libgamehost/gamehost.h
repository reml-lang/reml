#ifndef REML_GAMEHOST_H
#define REML_GAMEHOST_H
#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif
/* UI スレッド専用。release まで window と data を呼び出し側が保持する。
   notify は OS の待機を起こす合図だけを送り、アプリのコードを実行しない。 */
typedef struct gh_session gh_session;
typedef void (*gh_notify)(void *data);
#ifdef __linux__
/* 次の commit に対する1回限りの描画許可。通知直前に自動解放する。
   窓を閉じる際は、通知をまだ受けていない要求だけを取り消す。 */
struct wl_surface;
typedef struct gh_frame gh_frame;
gh_frame *gh_wayland_request(struct wl_surface *surface, gh_notify notify, void *data);
void gh_wayland_cancel(gh_frame *frame);
/* 別スレッドから notify を呼ぶ。gh_release が戻った後は呼ばない。
   デバイスを利用できなくても窓とキーボードは引き続き使える。 */
gh_session *gh_linux_pads(gh_notify notify, void *data);
#elif defined(_WIN32)
/* XInput。終了後の通知はない。未接続の間は探索間隔を長くする。 */
gh_session *gh_win32_pads(gh_notify notify, void *data);
#elif defined(__APPLE__)
gh_session *gh_open(void *window, gh_notify notify, void *data);
void gh_pause(gh_session *s, bool paused);
bool gh_ready(gh_session *s);
bool gh_fullscreen(gh_session *s);
#endif
#if defined(__APPLE__) || defined(__linux__) || defined(_WIN32)
void gh_release(gh_session *s);
enum { GH_CONFIRM = 1, GH_BACK, GH_LEFT, GH_RIGHT, GH_UP, GH_DOWN };
enum { GH_BUTTON, GH_DISCONNECT, GH_LOST };
typedef struct {
    uint32_t device;
    uint16_t button;
    uint8_t kind;
    bool down;
} gh_event;
bool gh_next(gh_session *s, gh_event *out);
#endif
/* 再生は非同期。データの内容は生成時にコピーする。 */
typedef struct gh_sound gh_sound;
gh_sound *gh_sound_create(const uint8_t *bytes, size_t count);
bool gh_sound_play(gh_sound *sound);
bool gh_sound_pause(gh_sound *sound);
bool gh_sound_resume(gh_sound *sound);
void gh_sound_release(gh_sound *sound);
#ifdef __cplusplus
}
#endif
#endif
