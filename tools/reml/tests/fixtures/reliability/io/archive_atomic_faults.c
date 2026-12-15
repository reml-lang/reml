/* N186のmacOS対照でのみ、隔離した展開先に競合と削除失敗を発生させる。 */
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

static int fault_rename(int from_dir, const char *from, int to_dir, const char *to,
                        unsigned int flags) {
    static int unsupported_seen;
    if (strcmp(to, ".publish-test-moved") == 0 && !unsupported_seen) {
        unsupported_seen = 1;
        errno = ENOTSUP;
        return -1;
    }
    if (strcmp(to, "race-target") == 0) {
        if (mkdirat(to_dir, to, 0700) != 0) abort();
        int directory = openat(to_dir, to, O_RDONLY | O_DIRECTORY);
        if (directory < 0) abort();
        int marker = openat(directory, "marker.txt", O_WRONLY | O_CREAT | O_EXCL, 0600);
        if (marker < 0 || write(marker, "competing", 9) != 9) abort();
        if (close(marker) != 0 || close(directory) != 0) abort();
    }
    return renameatx_np(from_dir, from, to_dir, to, flags);
}

static int fault_unlink(int dir, const char *name, int flags) {
    if (flags == 0 && strcmp(name, "keep-on-cleanup") == 0) {
        errno = EACCES;
        return -1;
    }
    return unlinkat(dir, name, flags);
}

#define INTERPOSE(replacement, original)                                      \
    __attribute__((used, section("__DATA,__interpose"))) static const struct { \
        const void *replacement_address;                                      \
        const void *original_address;                                         \
    } interpose_##original = {(const void *)&replacement, (const void *)&original}

INTERPOSE(fault_rename, renameatx_np);
INTERPOSE(fault_unlink, unlinkat);
