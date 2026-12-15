#ifndef LIBCOCOA_WATCH_H
#define LIBCOCOA_WATCH_H

#ifdef __cplusplus
extern "C" {
#endif

/* Main queue notifications about descriptors and processes, for hosts that run
 * the application loop. Create and cancel on the main thread. */

typedef struct libcocoa_watch libcocoa_watch;
typedef void (*libcocoa_watch_callback)(void *context);

/* Calls back while the descriptor has data or has reached its end, so cancel
 * the watch once reading reports the end. */
libcocoa_watch *libcocoa_watch_readable(int descriptor, libcocoa_watch_callback callback, void *context);
/* Calls back while the descriptor can accept data, so cancel the watch once
 * there is nothing left to write. */
libcocoa_watch *libcocoa_watch_writable(int descriptor, libcocoa_watch_callback callback, void *context);
/* Calls back once after the delay. Cancel afterwards too, to free it. */
libcocoa_watch *libcocoa_watch_after(double seconds, libcocoa_watch_callback callback, void *context);
/* Calls back once when the process exits. */
libcocoa_watch *libcocoa_watch_exit(long process_id, libcocoa_watch_callback callback, void *context);
/* No callback runs afterwards, even one already pending. Safe from within the
 * callback. The descriptor stays open and may be closed right away. */
void libcocoa_watch_cancel(libcocoa_watch *watch);

#ifdef __cplusplus
}
#endif
#endif
