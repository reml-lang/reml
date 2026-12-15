#ifndef LIBCOCOA_FILE_INFO_H
#define LIBCOCOA_FILE_INFO_H

#include "native.h"
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef enum {
    LIBCOCOA_FILE_OTHER,
    LIBCOCOA_FILE_REGULAR,
    LIBCOCOA_FILE_DIRECTORY,
} libcocoa_file_kind;

typedef struct {
    libcocoa_file_kind kind;
    uint64_t size_bytes;
} libcocoa_file_info;

/* macOS 10.6+. Reads the kind and logical size of a local file URL.
 * Size is zero for non-regular files. Each call reads fresh properties.
 * On failure, returns false and leaves the output untouched. */
bool libcocoa_file_read_info(libcocoa_ref file_url, libcocoa_file_info *info);

#ifdef __cplusplus
}
#endif

#endif
