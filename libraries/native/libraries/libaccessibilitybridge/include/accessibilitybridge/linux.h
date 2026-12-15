#ifndef ACCESSIBILITYBRIDGE_LINUX_H
#define ACCESSIBILITYBRIDGE_LINUX_H

#include <accessibilitybridge/accessibilitybridge.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct ab_linux ab_linux;

/* Call on the thread that owns the bridge, including during detach.
 * Bounds are window-relative logical coordinates on Wayland. */
ab_linux *ab_linux_attach(ab_bridge *bridge, bool focused);
ab_result ab_linux_detach(ab_linux *adapter);
ab_result ab_linux_set_focus(ab_linux *adapter, bool focused);

/* Poll the borrowed descriptor for readability and call dispatch from the UI
 * thread. Dispatch revalidates native actions against the current tree.
 * Remove the descriptor from the event loop before disconnecting or detaching. */
int ab_linux_event_fd(const ab_linux *adapter);
ab_result ab_linux_dispatch(ab_linux *adapter);

#ifdef __cplusplus
}
#endif
#endif
