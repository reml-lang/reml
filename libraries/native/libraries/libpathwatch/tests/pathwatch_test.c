#define _DARWIN_C_SOURCE
#include <pathwatch/pathwatch.h>

#include <fcntl.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

#define CHECK(value) do { if (!(value)) { \
    fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #value); exit(EXIT_FAILURE); } } while (0)

static void put(const char *path, const char *text, int flags)
{
    const int file = open(path, O_WRONLY | O_CREAT | flags, 0600);
    CHECK(file >= 0 && write(file, text, strlen(text)) == (ssize_t)strlen(text) && !close(file));
}

static bool readable(const pathwatch *watcher, int milliseconds)
{
    struct pollfd wait = {pathwatch_descriptor(watcher), POLLIN, 0};
    return poll(&wait, 1, milliseconds) == 1;
}

static pathwatch_event found[16];

/* Whether the watch was reported, and with what existence. */
static int reported(size_t count, pathwatch_id id)
{
    for (size_t i = 0; i < count; ++i) {
        if (found[i].id == id) return found[i].exists ? 1 : 0;
    }
    return -1;
}

static size_t changes(pathwatch *watcher)
{
    CHECK(readable(watcher, 2000));
    return pathwatch_read(watcher, found, 16);
}

int main(void)
{
    char temporary[1024];
    const char *base = getenv("TMPDIR");
    snprintf(temporary, sizeof(temporary), "%s/pathwatch.XXXXXX", base && *base ? base : "/tmp");
    CHECK(mkdtemp(temporary) && !chdir(temporary));
    put("file", "one", O_TRUNC);
    put("other", "x", O_TRUNC);
    CHECK(!mkdir("dir", 0700));

    pathwatch *watcher;
    CHECK(pathwatch_create(&watcher) == PATHWATCH_OK);
    pathwatch_id file, dir, late, bad;
    CHECK(pathwatch_add(watcher, "file", &file) == PATHWATCH_OK);
    CHECK(pathwatch_add(watcher, "dir/", &dir) == PATHWATCH_OK);
    CHECK(pathwatch_add(watcher, "dir/late", &late) == PATHWATCH_OK); /* Not there yet. */
    CHECK(pathwatch_add(watcher, "missing/file", &bad) == PATHWATCH_SYSTEM_ERROR && !bad);
    CHECK(pathwatch_add(watcher, "", &bad) == PATHWATCH_INVALID_ARGUMENT);
    CHECK(!readable(watcher, 0) && !pathwatch_read(watcher, found, 16));

    /* Writing in place, which leaves the folder untouched. */
    put("file", " two", O_APPEND);
    size_t count = changes(watcher);
    CHECK(count == 1 && reported(count, file) == 1);

    /* Another file in the same folder is not a change to this one. */
    put("other", "y", O_APPEND);
    CHECK(!pathwatch_read(watcher, found, 16));

    /* Replacing by renaming, as editors and Git do, twice. */
    for (int i = 0; i < 2; ++i) {
        put("new", i ? "again" : "replaced", O_TRUNC);
        CHECK(!rename("new", "file"));
        count = changes(watcher);
        CHECK(count == 1 && reported(count, file) == 1);
    }
    put("file", "!", O_APPEND); /* The new file is followed. */
    count = changes(watcher);
    CHECK(count == 1 && reported(count, file) == 1);

    CHECK(!unlink("file"));
    count = changes(watcher);
    CHECK(count == 1 && reported(count, file) == 0);
    put("file", "back", O_TRUNC);
    count = changes(watcher);
    CHECK(count == 1 && reported(count, file) == 1);
    put("file", "?", O_APPEND);
    count = changes(watcher);
    CHECK(count == 1 && reported(count, file) == 1);

    /* Entries appearing in a folder, and a watched path appearing. */
    put("dir/late", "here", O_TRUNC);
    count = changes(watcher);
    CHECK(count == 2 && reported(count, dir) == 1 && reported(count, late) == 1);
    CHECK(!unlink("dir/late"));
    count = changes(watcher);
    CHECK(count == 2 && reported(count, dir) == 1 && reported(count, late) == 0);

    /* A folder removed and made again. */
    CHECK(!rmdir("dir"));
    count = changes(watcher);
    CHECK(reported(count, dir) == 0);
    CHECK(!mkdir("dir", 0700));
    count = changes(watcher);
    CHECK(reported(count, dir) == 1);
    put("dir/a", "a", O_TRUNC);
    count = changes(watcher);
    CHECK(reported(count, dir) == 1);

    /* A small buffer keeps the rest for the next call. */
    put("file", "1", O_APPEND);
    put("dir/b", "b", O_TRUNC);
    CHECK(readable(watcher, 2000));
    CHECK(pathwatch_read(watcher, found, 1) == 1);
    CHECK(pathwatch_read(watcher, found, 16) == 1);

    pathwatch_remove(watcher, file);
    pathwatch_remove(watcher, file);
    put("file", "2", O_APPEND);
    CHECK(!pathwatch_read(watcher, found, 16));
    pathwatch_remove(watcher, late);
    put("dir/c", "c", O_TRUNC);
    count = changes(watcher);
    CHECK(count == 1 && reported(count, dir) == 1);

    pathwatch_destroy(watcher);
    pathwatch_destroy(NULL);
    CHECK(!unlink("dir/a") && !unlink("dir/b") && !unlink("dir/c") && !rmdir("dir"));
    CHECK(!unlink("file") && !unlink("other"));
    CHECK(!chdir("/") && !rmdir(temporary));
    return EXIT_SUCCESS;
}
