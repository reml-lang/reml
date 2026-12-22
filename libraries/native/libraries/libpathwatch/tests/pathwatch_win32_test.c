#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include <pathwatch/pathwatch.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(value) do { if (!(value)) { \
    fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #value); exit(EXIT_FAILURE); } } while (0)

static wchar_t *wide(const char *text)
{
    static wchar_t buffers[2][1024];
    static int next;
    wchar_t *out = buffers[next++ % 2];
    CHECK(MultiByteToWideChar(CP_UTF8, 0, text, -1, out, 1024));
    return out;
}

/* Write times move in steps of the system clock, so changes are spaced. */
static void settle(void) { Sleep(30); }

static void put(const char *path, const char *text, bool append)
{
    settle();
    const HANDLE file = CreateFileW(wide(path), append ? FILE_APPEND_DATA : GENERIC_WRITE, FILE_SHARE_READ, NULL,
                                    append ? OPEN_ALWAYS : CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    DWORD written;
    CHECK(file != INVALID_HANDLE_VALUE && WriteFile(file, text, (DWORD)strlen(text), &written, NULL));
    CHECK(CloseHandle(file));
}

static void drop(const char *path)
{
    settle();
    CHECK(DeleteFileW(wide(path)));
}

static void folder(const char *path, bool make)
{
    settle();
    CHECK(make ? CreateDirectoryW(wide(path), NULL) : RemoveDirectoryW(wide(path)));
}

static void move(const char *from, const char *to)
{
    settle();
    CHECK(MoveFileExW(wide(from), wide(to), MOVEFILE_REPLACE_EXISTING));
}

static pathwatch_event found[16];

static int reported(size_t count, pathwatch_id id)
{
    for (size_t i = 0; i < count; ++i) {
        if (found[i].id == id) return found[i].exists ? 1 : 0;
    }
    return -1;
}

static size_t changes(pathwatch *watcher) { return pathwatch_read(watcher, found, 16); }

int main(void)
{
    wchar_t base[MAX_PATH], temporary[MAX_PATH + 64];
    CHECK(GetTempPathW(MAX_PATH, base));
    swprintf(temporary, MAX_PATH + 64, L"%lspathwatch-%lu", base, GetCurrentProcessId());
    CHECK(CreateDirectoryW(temporary, NULL) && SetCurrentDirectoryW(temporary));
    put("ファイル", "one", false);
    put("other", "x", false);
    folder("親", true);
    folder("親/dir", true);

    pathwatch *watcher;
    CHECK(pathwatch_create(&watcher) == PATHWATCH_OK);
    CHECK(pathwatch_descriptor(watcher) == -1);
    pathwatch_id file, dir, late, bad;
    CHECK(pathwatch_add(watcher, "ファイル", &file) == PATHWATCH_OK);
    CHECK(pathwatch_add(watcher, "親/dir/", &dir) == PATHWATCH_OK);
    CHECK(pathwatch_add(watcher, "親/dir/late", &late) == PATHWATCH_OK); /* Not there yet. */
    CHECK(pathwatch_add(watcher, "missing/file", &bad) == PATHWATCH_SYSTEM_ERROR && !bad);
    CHECK(pathwatch_add(watcher, "", &bad) == PATHWATCH_INVALID_ARGUMENT);
    CHECK(!changes(watcher));

    put("ファイル", " two", true);
    size_t count = changes(watcher);
    CHECK(count == 1 && reported(count, file) == 1);

    put("other", "y", true);
    CHECK(!changes(watcher));

    for (int i = 0; i < 2; ++i) {
        put("new", i ? "again" : "replaced", false);
        move("new", "ファイル");
        count = changes(watcher);
        CHECK(count == 1 && reported(count, file) == 1);
    }

    drop("ファイル");
    count = changes(watcher);
    CHECK(count == 1 && reported(count, file) == 0);
    put("ファイル", "back", false);
    count = changes(watcher);
    CHECK(count == 1 && reported(count, file) == 1);

    put("親/dir/late", "here", false);
    count = changes(watcher);
    CHECK(count == 2 && reported(count, dir) == 1 && reported(count, late) == 1);
    drop("親/dir/late");
    count = changes(watcher);
    CHECK(count == 2 && reported(count, dir) == 1 && reported(count, late) == 0);

    /* Watching holds nothing, so a folder above a watched one can be renamed. */
    move("親", "新しい親");
    count = changes(watcher);
    CHECK(count == 1 && reported(count, dir) == 0);
    move("新しい親", "親");
    count = changes(watcher);
    CHECK(count == 1 && reported(count, dir) == 1);

    folder("親/dir", false);
    count = changes(watcher);
    CHECK(reported(count, dir) == 0);
    folder("親/dir", true);
    count = changes(watcher);
    CHECK(reported(count, dir) == 1);

    /* A small buffer keeps the rest for the next call. */
    put("ファイル", "1", true);
    put("親/dir/b", "b", false);
    CHECK(pathwatch_read(watcher, found, 1) == 1);
    CHECK(pathwatch_read(watcher, found, 16) == 1);

    pathwatch_remove(watcher, file);
    pathwatch_remove(watcher, file);
    put("ファイル", "2", true);
    CHECK(!changes(watcher));

    pathwatch_destroy(watcher);
    pathwatch_destroy(NULL);
    drop("親/dir/b");
    folder("親/dir", false);
    folder("親", false);
    drop("ファイル");
    drop("other");
    CHECK(SetCurrentDirectoryW(base) && RemoveDirectoryW(temporary));
    return EXIT_SUCCESS;
}
