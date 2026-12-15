#ifndef LIBCOCOA_RECENT_DOCUMENTS_H
#define LIBCOCOA_RECENT_DOCUMENTS_H

#include "native.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Main thread. Notifies the shared document controller of an opened file.
 * The NSURL is borrowed for the call. Returns true when the notification
 * was sent. AppKit applies the user's recent-items limit. */
bool libcocoa_recent_documents_note_file(libcocoa_ref file_url);

/* Main thread. Returns an owned snapshot of the recent NSURLs in AppKit
 * order. The array can be empty. The app's bundle identifies its history. */
libcocoa_ref libcocoa_recent_documents_copy(void);

#ifdef __cplusplus
}
#endif

#endif
