#ifndef WINDOWHOST_WAYLAND_H
#define WINDOWHOST_WAYLAND_H
#include "windowhost.h"
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif
struct wl_display;
struct wl_shm;
struct wl_surface;
struct wl_seat;
struct wl_registry;
struct wh_input;

/* windowhost::input の UI スレッド専用。座席と text-input-v3 の公開情報を借りる。
   入力を破棄するか、座席またはサービスが消える直前に、wh_input_create の
   data で invalidate を呼ぶ。そこで借用を終了し、窓の変更や再入はしない。
   再取得は同じ通知関数に限る。未提供時は WH_INVALID_STATE。 */
typedef struct {
    struct wl_registry *registry;
    uint32_t name, version;
    struct wl_seat *seat;
    struct wl_surface *surface;
} wh_wayland_text;
wh_result wh_wayland_text_input(struct wh_input *input, void (*invalidate)(void *),
                                wh_wayland_text *out);

/* 初期化から終了まで同じ UI スレッドを使用。終了前に窓とコンテキストを破棄する。 */
wh_result wh_wayland_initialize(void);
wh_result wh_wayland_shutdown(void);
/* ミリ秒。0 はポーリング、-1 は無期限。wake だけは別スレッドからも呼べる。
   呼び出し側は終了前に起床を送るスレッドを停止する。 */
wh_result wh_wayland_dispatch(int timeout_ms);
/* dispatch と同時に追加の fd を読み取り待ちする。呼び出し中だけ借用し、
   読み取りも close もしない。成功後、readable が真のものを呼び出し側で処理する。 */
typedef struct { int fd; bool readable; } wh_wayland_watch;
wh_result wh_wayland_dispatch_watching(int timeout_ms, wh_wayland_watch *extra, size_t count);
wh_result wh_wayland_wake(void);
/* 借用。窓は表示要求後に最初の configure を受けてから描画できる。 */
struct wl_display *wh_wayland_display(void);
struct wl_shm *wh_wayland_shm(void);
struct wl_surface *wh_wayland_surface(const wh_window *window);
bool wh_wayland_configured(const wh_window *window);
/* 表示済みの窓の全画面化を要求する。WH_OK は要求を送れたことだけを表す。
   コンポジターが configure で確定した状態を別途照会する。 */
wh_result wh_wayland_set_fullscreen(wh_window *window, bool enabled);
bool wh_wayland_fullscreen(const wh_window *window);
#ifdef __cplusplus
}
#endif
#endif
