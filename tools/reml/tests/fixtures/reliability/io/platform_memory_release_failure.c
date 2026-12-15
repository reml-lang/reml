#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <stdatomic.h>
#include <stdint.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

static _Atomic(uintptr_t) target_view;
static atomic_int fault_seen;

static int is_release_target(int fd) {
    char path[PATH_MAX];
    if (fd < 0 || fcntl(fd, F_GETPATH, path) != 0) {
        return 0;
    }
    const char *basename = strrchr(path, '/');
    return basename != NULL && strcmp(basename + 1, "release-target") == 0;
}

static void append_trace(const char *text) {
    int fd = open("release-trace", O_WRONLY | O_CREAT | O_APPEND, 0600);
    if (fd >= 0) {
        (void)write(fd, text, strlen(text));
        (void)close(fd);
    }
}

static void *observe_mmap(void *addr, size_t len, int prot, int flags, int fd, off_t offset) {
    const int observed = is_release_target(fd);
    void *view = mmap(addr, len, prot, flags, fd, offset);
    if (observed && view != MAP_FAILED) {
        atomic_store(&target_view, (uintptr_t)view);
    }
    return view;
}

static int fail_after_close(int fd) {
    const int observed = is_release_target(fd);
    int result = close(fd);
    if (observed && result == 0 && !atomic_exchange(&fault_seen, 1)) {
        append_trace("close_backing\n");
        errno = EIO;
        return -1;
    }
    return result;
}

static int observe_munmap(void *addr, size_t len) {
    int result = munmap(addr, len);
    if ((uintptr_t)addr == atomic_load(&target_view) && atomic_load(&fault_seen)) {
        const int saved_errno = errno;
        append_trace(result == 0 ? "unmap\n" : "unmap_failed\n");
        if (result == 0) {
            int fd = open("release-unmapped", O_WRONLY | O_CREAT, 0600);
            if (fd >= 0) {
                (void)close(fd);
            }
        }
        errno = saved_errno;
    }
    return result;
}

__attribute__((used, section("__DATA,__interpose")))
static const struct {
    const void *replacement;
    const void *original;
} memory_release_hooks[] = {
    {observe_mmap, mmap},
    {fail_after_close, close},
    {observe_munmap, munmap},
};
