#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "file.h"

#ifdef _WIN32
#include "test_win32.h"
#else
#include <sys/stat.h>
#include <unistd.h>
#endif

#define CHECK(expression) do { \
    if (!(expression)) { \
        fprintf(stderr, "line %d: %s\n", __LINE__, #expression); \
        exit(EXIT_FAILURE); \
    } \
} while (0)

static void put(const char *path, const char *bytes, size_t size)
{
    FILE *out = fopen(path, "wb");
    CHECK(out && fwrite(bytes, 1, size, out) == size && !fclose(out));
}

static bool holds(const char *path, const char *bytes, size_t size)
{
    char actual[256];
    FILE *in = fopen(path, "rb");
    CHECK(in);
    const size_t count = fread(actual, 1, sizeof(actual), in);
    fclose(in);
    return count == size && !memcmp(actual, bytes, size);
}

#ifndef _WIN32
static mode_t mode_of(const char *path)
{
    struct stat info;
    CHECK(!stat(path, &info));
    return info.st_mode & 0777;
}
#endif

int main(void)
{
#ifdef _WIN32
    char directory[PATH_MAX];
    CHECK(test_folder(directory) && !chdir(directory));
#else
    char directory[] = "file-test-XXXXXX";
    CHECK(mkdtemp(directory) && !chdir(directory));
    umask(022);
#endif
    ide_file file = {0};
    char *text;
    size_t length;

    /* A byte order mark and CRLF line breaks survive a round trip. */
    const char windows[] = "\xef\xbb\xbfone\r\ntwo\r\n";
    put("windows", windows, sizeof(windows) - 1);
#ifndef _WIN32
    CHECK(chmod("windows", 0755) == 0);
#endif
    CHECK(file_load(&file, "windows", &text, &length) == FILE_OK);
    CHECK(file.bom && file.crlf && length == 8 && !strcmp(text, "one\ntwo\n"));
    CHECK(file_save(&file, text, length, false) == FILE_OK);
    CHECK(holds("windows", windows, sizeof(windows) - 1));
#ifndef _WIN32
    CHECK(mode_of("windows") == 0755);
#endif
    free(text);

    /* Mixed line breaks are left as they are. */
    put("mixed", "a\r\nb\n", 5);
    CHECK(file_load(&file, "mixed", &text, &length) == FILE_OK && !file.crlf && !file.bom && length == 5);
    CHECK(file_save(&file, text, length, false) == FILE_OK && holds("mixed", "a\r\nb\n", 5));
    free(text);

    /* A change made elsewhere is reported before it is overwritten. */
    put("mixed", "outside edit", 12);
    CHECK(file_save(&file, "mine", 4, false) == FILE_CHANGED_ON_DISK && holds("mixed", "outside edit", 12));
    CHECK(file_save(&file, "mine", 4, true) == FILE_OK && holds("mixed", "mine", 4));
    CHECK(file_save(&file, "more", 4, false) == FILE_OK);
    CHECK(!unlink("mixed"));
    CHECK(file_save(&file, "back", 4, false) == FILE_CHANGED_ON_DISK);
    CHECK(file_save(&file, "back", 4, true) == FILE_OK && holds("mixed", "back", 4));

    /* Content that is not text is refused and the document stays. */
    put("binary", "a\0b", 3);
    CHECK(file_load(&file, "binary", &text, &length) == FILE_NOT_TEXT && !text);
    put("latin", "\xe9t\xe9", 3);
    CHECK(file_load(&file, "latin", &text, &length) == FILE_NOT_TEXT);
    CHECK(file_load(&file, "missing", &text, &length) == FILE_UNREADABLE);
    CHECK(file_load(&file, ".", &text, &length) == FILE_UNREADABLE);
    CHECK(!strcmp(file_name(&file), "mixed"));

#ifndef _WIN32 /* Making a link on Windows needs a privilege most users lack. */
    /* A symbolic link keeps pointing at the file that is saved. */
    put("target", "old", 3);
    CHECK(!symlink("target", "link"));
    CHECK(file_load(&file, "link", &text, &length) == FILE_OK);
    free(text);
    CHECK(file_save(&file, "new", 3, false) == FILE_OK && holds("target", "new", 3));
    struct stat info;
    CHECK(!lstat("link", &info) && S_ISLNK(info.st_mode));
#endif

    /* A new file gets ordinary permissions, a read-only one is not replaced. */
    CHECK(file_save_as(&file, "created", "hi", 2) == FILE_OK);
    CHECK(holds("created", "hi", 2) && !strcmp(file_name(&file), "created"));
#ifdef _WIN32
    CHECK(SetFileAttributesW(L"created", FILE_ATTRIBUTE_READONLY));
    CHECK(file_save(&file, "no", 2, true) == FILE_UNWRITABLE && holds("created", "hi", 2));
    CHECK(SetFileAttributesW(L"created", FILE_ATTRIBUTE_NORMAL));
    /* A Japanese name and backslashes come back as one path with '/'. */
    CHECK(file_save_as(&file, ".\\日本語.reml", "a\n", 2) == FILE_OK);
    CHECK(!strcmp(file_name(&file), "日本語.reml") && !strchr(file.path, '\\'));
    CHECK(file_load(&file, "日本語.reml", &text, &length) == FILE_OK && length == 2);
    free(text);
    CHECK(DeleteFileW(L"日本語.reml"));
#else
    CHECK(mode_of("created") == 0644);
    CHECK(!chmod("created", 0444));
    if (getuid() != 0) {
        CHECK(file_save(&file, "no", 2, true) == FILE_UNWRITABLE && holds("created", "hi", 2));
    }
#endif

    file_close(&file);
    CHECK(!unlink("windows") && !unlink("mixed") && !unlink("binary") && !unlink("latin"));
#ifndef _WIN32
    CHECK(!unlink("link") && !unlink("target"));
#endif
    CHECK(!unlink("created"));
    CHECK(!chdir("..") && !rmdir(directory));
    return EXIT_SUCCESS;
}
