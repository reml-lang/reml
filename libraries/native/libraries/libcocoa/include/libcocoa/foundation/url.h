#ifndef LIBCOCOA_FOUNDATION_URL_H
#define LIBCOCOA_FOUNDATION_URL_H

#include "../common/types.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Returns an unowned file URL for a non-nil NSString path. */
id NSURL_fileURLWithPath(id path);
/* macOS 10.9+. On success, writes a null-terminated path into the caller's buffer.
 * A non-file URL or insufficient capacity returns NO and leaves the buffer unchanged. */
BOOL NSURL_getFileSystemRepresentation(id url, char* buffer, NSUInteger capacity);

#ifdef __cplusplus
}
#endif

#endif
