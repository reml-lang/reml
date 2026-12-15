#ifndef WINDOWHOST_WIN32_H
#define WINDOWHOST_WIN32_H

#include "windowhost.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Initialize once on the GUI thread before creating a context. The app owns
 * the message loop and selects its preferred process DPI awareness before
 * creating windows. */
wh_result wh_win32_initialize(void);
/* Borrowed HWND, available on the GUI thread until closing begins. */
void *wh_win32_window(const wh_window *window);
bool wh_win32_ui_thread(void);
wh_result wh_win32_set_fullscreen(wh_window *window, bool enabled);
bool wh_win32_fullscreen(const wh_window *window);

/* 任意の待機処理。アプリの UI スレッドで開閉し、他スレッドの wake は
   close より前に終了させる。負の待機時間は無期限、0 は待機なし。
   WM_QUIT は再掲し、WH_INVALID_STATE を返す。 */
typedef struct wh_win32_loop wh_win32_loop;
wh_result wh_win32_loop_open(wh_win32_loop **out);
wh_result wh_win32_loop_dispatch(wh_win32_loop *loop, int timeout_ms);
wh_result wh_win32_loop_wake(wh_win32_loop *loop);
wh_result wh_win32_loop_close(wh_win32_loop *loop);

#ifdef __cplusplus
}
#endif
#endif
