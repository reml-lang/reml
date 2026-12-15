#define _DARWIN_C_SOURCE
#include "disk.h"
#include "watcher.h"

#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

#define CHECK(value) do { if (!(value)) { \
    fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #value); exit(EXIT_FAILURE); } } while (0)

static void put(const char *path, const char *text)
{
    FILE *file = fopen(path, "wb");
    CHECK(file && fwrite(text, 1, strlen(text), file) == strlen(text) && !fclose(file));
}

static bool holds(const editor *ed, const char *expected)
{
    size_t length;
    char *text = editor_copy_text(ed, &length);
    const bool equal = text && length == strlen(expected) && !memcmp(text, expected, length);
    free(text);
    return equal;
}

static size_t caret(const editor *ed) { return (size_t)editor_document(ed)->selection.cursor; }

static void replacing(void)
{
    editor *ed = editor_create("one\ntwo\nthree\n", 14);
    CHECK(ed);
    editor_go_to(ed, 3, 3); /* th|ree */
    CHECK(caret(ed) == 10);
    /* Lines added above move the caret with its surroundings. */
    CHECK(editor_replace_text(ed, "zero\none\ntwo\nthree\n", 19));
    CHECK(holds(ed, "zero\none\ntwo\nthree\n") && caret(ed) == 15);
    /* Changes below leave it. */
    CHECK(editor_replace_text(ed, "zero\none\ntwo\nthree\nfour\n", 24) && caret(ed) == 15);
    /* Inside the replaced part it keeps the line and column. */
    CHECK(editor_replace_text(ed, "A\nB\nC\nDEFG\n", 11) && caret(ed) == 8);
    /* Each replacement is one undo step. */
    CHECK(editor_undo(ed) && holds(ed, "zero\none\ntwo\nthree\nfour\n"));
    CHECK(editor_redo(ed) && holds(ed, "A\nB\nC\nDEFG\n"));
    /* Characters sharing bytes are not split. */
    CHECK(editor_replace_text(ed, "あい", 6) && editor_replace_text(ed, "あう", 6) && holds(ed, "あう"));
    CHECK(editor_replace_text(ed, "う", 3) && holds(ed, "う"));
    CHECK(editor_replace_text(ed, "", 0) && holds(ed, "") && caret(ed) == 0);
    CHECK(editor_replace_text(ed, "", 0));
    editor_destroy(ed);
}

static void syncing(void)
{
    put("a.reml", "first\r\n");
    ide_file file = {0};
    char *text;
    size_t length;
    CHECK(file_load(&file, "a.reml", &text, &length) == FILE_OK);
    editor *ed = editor_create(text, length);
    free(text);
    CHECK(ed);
    disk_memory memory = {0};

    CHECK(disk_sync(&memory, ed, &file, false) == DISK_SAME);
    /* An unedited document follows the file, including its line endings. */
    put("a.reml", "second\n");
    CHECK(disk_sync(&memory, ed, &file, false) == DISK_RELOADED);
    CHECK(holds(ed, "second\n") && !editor_modified(ed) && !file.crlf);
    CHECK(editor_undo(ed) && holds(ed, "first\n") && editor_modified(ed));
    CHECK(editor_redo(ed) && !editor_modified(ed));
    /* Writing the same text again says nothing. */
    CHECK(!unlink("a.reml"));
    put("a.reml", "second\n");
    CHECK(disk_sync(&memory, ed, &file, false) == DISK_SAME && !editor_modified(ed));

    /* Unsaved edits are never replaced unasked. */
    editor_go_to(ed, 1, 1);
    editor_insert(ed, "mine ", 5);
    put("a.reml", "third\n");
    CHECK(disk_sync(&memory, ed, &file, false) == DISK_CONFLICT && holds(ed, "mine second\n"));
    CHECK(file_save(&file, "x", 1, false) == FILE_CHANGED_ON_DISK);
    CHECK(disk_sync(&memory, ed, &file, true) == DISK_RELOADED && holds(ed, "third\n"));
    CHECK(!editor_modified(ed));
    CHECK(editor_undo(ed) && holds(ed, "mine second\n"));
    /* Another program writing what the editor holds settles it. */
    put("a.reml", "mine second\n");
    CHECK(disk_sync(&memory, ed, &file, false) == DISK_SAME && !editor_modified(ed));

    /* A removed file leaves the text unsaved, and its return is loaded. */
    CHECK(!unlink("a.reml"));
    CHECK(disk_sync(&memory, ed, &file, false) == DISK_REMOVED && editor_modified(ed));
    CHECK(disk_sync(&memory, ed, &file, false) == DISK_REMOVED);
    put("a.reml", "returned\n");
    CHECK(disk_sync(&memory, ed, &file, false) == DISK_RELOADED && holds(ed, "returned\n"));
    CHECK(!editor_modified(ed));
    /* After editing the removed text, the return is a conflict. */
    CHECK(!unlink("a.reml"));
    CHECK(disk_sync(&memory, ed, &file, false) == DISK_REMOVED);
    editor_insert(ed, "!", 1);
    put("a.reml", "again\n");
    CHECK(disk_sync(&memory, ed, &file, false) == DISK_CONFLICT);

    FILE *binary = fopen("a.reml", "wb");
    CHECK(binary && fwrite("a\0b", 1, 3, binary) == 3 && !fclose(binary));
    CHECK(disk_sync(&memory, ed, &file, false) == DISK_UNREADABLE);

    editor_destroy(ed);
    file_close(&file);
    CHECK(!unlink("a.reml"));
}

static void read_changes(watcher *watch, bool *file, bool *folders)
{
    struct pollfd wait = {watcher_descriptor(watch), POLLIN, 0};
    *file = *folders = false;
    if (poll(&wait, 1, 500) == 1) watcher_read(watch, file, folders);
}

static void watching_after_save(void)
{
    put("save.reml", "before");
    ide_file file = {0};
    char *text;
    size_t length;
    CHECK(file_load(&file, "save.reml", &text, &length) == FILE_OK);
    free(text);
    watcher *watch = watcher_create();
    CHECK(watch);
    watcher_set_file(watch, file.path);
    struct stat before, after;
    CHECK(!stat(file.path, &before));
    CHECK(file_save(&file, "saved", 5, false) == FILE_OK);
    CHECK(!stat(file.path, &after) && before.st_ino != after.st_ino);

    /* Consume the replacement before testing a write to the new inode. */
    bool changed, folders;
    read_changes(watch, &changed, &folders);
    CHECK(changed && !folders);
    put("save.reml", "external");
    read_changes(watch, &changed, &folders);
    CHECK(changed && !folders);
    watcher_destroy(watch);
    file_close(&file);
    CHECK(!unlink("save.reml"));
}

static void watching(void)
{
    CHECK(!mkdir("sub", 0700));
    put("a.reml", "a");
    watcher *watch = watcher_create();
    CHECK(watch);
    char *folders[] = {".", "sub"};
    watcher_set_file(watch, "a.reml");
    watcher_set_folders(watch, folders, 2);
    bool file, listed;
    put("a.reml", "ab");
    watcher_set_file(watch, "a.reml"); /* Setting it again loses nothing. */
    watcher_set_folders(watch, folders, 2);
    read_changes(watch, &file, &listed);
    CHECK(file && !listed);
    put("sub/new", "n");
    read_changes(watch, &file, &listed);
    CHECK(!file && listed);
    watcher_set_folders(watch, folders, 1); /* "sub" is closed. */
    put("sub/other", "o");
    read_changes(watch, &file, &listed);
    CHECK(!file && !listed);
    watcher_set_file(watch, NULL);
    watcher_set_folders(watch, NULL, 0);
    put("a.reml", "abc");
    read_changes(watch, &file, &listed);
    CHECK(!file && !listed);
    watcher_destroy(watch);
    CHECK(!unlink("a.reml") && !unlink("sub/new") && !unlink("sub/other") && !rmdir("sub"));
}

int main(void)
{
    char folder[1024];
    const char *base = getenv("TMPDIR");
    snprintf(folder, sizeof(folder), "%s/ide-disk.XXXXXX", base && *base ? base : "/tmp");
    CHECK(mkdtemp(folder) && !chdir(folder));
    replacing();
    syncing();
    watching_after_save();
    watching();
    CHECK(!chdir("/") && !rmdir(folder));
    return EXIT_SUCCESS;
}
