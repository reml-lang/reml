#ifndef ACCESSIBILITYBRIDGE_MACOS_H
#define ACCESSIBILITYBRIDGE_MACOS_H

#include "accessibilitybridge.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef struct ab_macos ab_macos;

/* Attach a live NSView with no other AX adapter and an already published
 * tree. The adapter retains the view until detach. Call on the main thread,
 * keep the bridge and view on that thread, and detach before destroying the
 * host window. AccessKit defers actions through the main queue. Removed IDs
 * and disconnected adapters are rechecked when the actions are delivered. */
ab_macos *ab_macos_attach(ab_bridge *bridge, void *view, bool focused);

/* Use libcocoa's native accessibility tree on a libcocoa canvas. This
 * exposes outline disclosure and contextual menu actions on individual rows.
 * Ownership, main-thread actions and detach follow the same contract. */
ab_macos *ab_macos_attach_canvas(ab_bridge *bridge, void *canvas, bool focused);
void ab_macos_focus(ab_macos *adapter, bool focused);
ab_result ab_macos_detach(ab_macos *adapter);

#ifdef __cplusplus
}
#endif
#endif
