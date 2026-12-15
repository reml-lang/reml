#ifndef LIBCOCOA_FILE_DROP_H
#define LIBCOCOA_FILE_DROP_H

#include "native.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Receives a nonempty, borrowed NSArray of file NSURLs in pasteboard order.
 * Return true when the drop was handled. Retain the array to keep it. */
typedef bool (*libcocoa_file_drop_callback)(void *context, libcocoa_ref urls);

/* Main thread, macOS 10.13+. Creates an owned NSView. */
libcocoa_ref libcocoa_file_drop_view_create(void);

/* Main thread. Registers the view for file URL drops that allow copying.
 * Pass NULL as the callback to unregister, including from the callback
 * itself. Keep context alive while registered and until the callback returns. */
bool libcocoa_file_drop_view_set_callback(libcocoa_ref view, libcocoa_file_drop_callback callback, void *context);

#ifdef __cplusplus
}
#endif

#endif
