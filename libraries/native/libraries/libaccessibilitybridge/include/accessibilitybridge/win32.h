#ifndef ACCESSIBILITYBRIDGE_WIN32_H
#define ACCESSIBILITYBRIDGE_WIN32_H

#include "accessibilitybridge.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef struct ab_win32 ab_win32;

/* Attach an HWND with a published tree and an active message loop. Call on
 * the HWND's thread. The host must detach the adapter before releasing it
 * or destroying the window. Actions can arrive on UI Automation threads
 * and are validated again on the window thread before delivery. */
ab_win32 *ab_win32_attach(ab_bridge *bridge, void *window);
ab_result ab_win32_detach(ab_win32 *adapter);

#ifdef __cplusplus
}
#endif
#endif
