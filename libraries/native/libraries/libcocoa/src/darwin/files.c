#define _DARWIN_C_SOURCE

#include "libcocoa/darwin_files.h"

#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <stdint.h>
#include <stdio.h>
#include <sys/attr.h>
#include <unistd.h>

int libcocoa_darwin_fd_path(int fd, char *path, size_t capacity)
{
    if (!path || capacity < PATH_MAX) {
        errno = EINVAL;
        return -1;
    }
    return fcntl(fd, F_GETPATH, path);
}

int libcocoa_darwin_require_exclusive_rename(int directory_fd)
{
    struct attrlist request = {
        .bitmapcount = ATTR_BIT_MAP_COUNT,
        .volattr = ATTR_VOL_INFO | ATTR_VOL_CAPABILITIES
    };
    struct {
        uint32_t length;
        vol_capabilities_attr_t volume;
    } reply;
    if (fgetattrlist(directory_fd, &request, &reply, sizeof(reply), 0) < 0) {
        return -1;
    }
    if (reply.length < sizeof(reply) ||
        !(reply.volume.valid[VOL_CAPABILITIES_INTERFACES] &
          reply.volume.capabilities[VOL_CAPABILITIES_INTERFACES] & VOL_CAP_INT_RENAME_EXCL)) {
        errno = ENOTSUP;
        return -1;
    }
    return 0;
}

int libcocoa_darwin_rename_exclusive(int from_dir, const char *from, int to_dir, const char *to)
{
    return renameatx_np(from_dir, from, to_dir, to, RENAME_EXCL);
}
