#ifndef LIBCOCOA_WORKSPACE_H
#define LIBCOCOA_WORKSPACE_H

#include "native.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Opens an absolute NSURL through the system's default handler. The URL is
 * borrowed for the call. Returns false for NULL, relative URLs, or when
 * NSWorkspace cannot open the location. May be called from any thread
 * on macOS 10.6 and later. */
bool libcocoa_workspace_open_url(libcocoa_ref url);

/* macOS 10.6+. Returns an unowned file NSURL for the default handler.
 * Returns NULL for an invalid location, a missing file or no handler.
 * May be called from any thread. */
libcocoa_ref libcocoa_workspace_default_app_url(libcocoa_ref url);

/* Returns an unowned NSImage for a file NSURL. AppKit may provide a
 * generic icon for a nonexistent path. Invalid arguments return NULL.
 * May be called from any thread. */
libcocoa_ref libcocoa_workspace_file_icon(libcocoa_ref file_url);

/* macOS 10.6+. Asks Finder to select the files in a borrowed, nonempty
 * NSArray of file NSURLs. Returns true when the request has been sent.
 * Finder provides no result for the individual items. Any thread. */
bool libcocoa_workspace_reveal_file_urls(libcocoa_ref urls);

/* macOS 10.8+. Moves the file or folder at a file NSURL to the Trash, so that
 * it can be put back. Returns whether it was moved. Any thread. */
bool libcocoa_workspace_trash_file_url(libcocoa_ref url);

typedef void (*libcocoa_workspace_open_callback)(void *context, libcocoa_ref application,
                                                  const char *error_message);
/* macOS 10.15+. Opens a nonempty NSArray of absolute NSURLs in the app at
 * the given file URL. The array is copied and its elements are retained for
 * the request. Returns true when the request is submitted, with one callback
 * on the main queue. Keep context alive until then. The running app and the
 * UTF-8 error message are borrowed during the callback. A failed request
 * delivers NULL for the app. Submission failure returns false with no callback.
 * AppKit reports launch errors to the callback instead of presenting error UI. */
bool libcocoa_workspace_open_urls_in_app(libcocoa_ref urls, libcocoa_ref app_url,
                                         libcocoa_workspace_open_callback callback, void *context);

#ifdef __cplusplus
}
#endif

#endif
