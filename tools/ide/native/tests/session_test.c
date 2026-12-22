#define _DARWIN_C_SOURCE
#include "session.h"

#include <fcntl.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#include "test_win32.h"
#include <process.h>
#define realpath(path, out) (win_resolve(path, out) ? (out) : NULL)
#define mkdir(path, mode) _mkdir(path)
#else
#include <dirent.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>
#endif

#define CHECK(expression) do { \
    if (!(expression)) { \
        fprintf(stderr, "line %d: %s\n", __LINE__, #expression); \
        exit(EXIT_FAILURE); \
    } \
} while (0)

static void put(const char *path, const char *text)
{
    FILE *file = fopen(path, "wb");
    CHECK(file && fwrite(text, 1, strlen(text), file) == strlen(text) && !fclose(file));
}

static tab *add(void *context)
{
    editor *ed = editor_create("", 0);
    problems *found = problems_create();
    CHECK(ed && found);
    return tabs_add(context, ed, found);
}

static tab *open_file(tabs *list, const char *path)
{
    tab *one = add(list);
    char *text;
    size_t length;
    CHECK(one && file_load(&one->file, path, &text, &length) == FILE_OK && editor_load(one->ed, text, length));
    free(text);
    tabs_activate(list, one);
    return one;
}

static bool text_is(const tab *one, const char *expected)
{
    size_t length;
    char *text = editor_copy_text(one->ed, &length);
    const bool same = text && !strcmp(text, expected);
    free(text);
    return same;
}

static size_t entries(const char *folder)
{
    DIR *listing = opendir(folder);
    if (!listing) return 0;
    size_t count = 0;
    for (struct dirent *entry; (entry = readdir(listing));) count += entry->d_name[0] != '.';
    closedir(listing);
    return count;
}

/* Restores into a list holding one blank tab, as the application starts. */
typedef struct { session *s; tabs *list; size_t made; char *folder; } restored;

static restored restore(const char *asked)
{
    restored r = {session_open("state"), tabs_create(), 0, NULL};
    CHECK(r.s && r.list && add(r.list));
    r.made = session_restore(r.s, r.list, add, r.list, asked, &r.folder);
    return r;
}

static void drop(restored *r)
{
    tabs_destroy(r->list);
    session_close(r->s);
    free(r->folder);
}

/* What a process that edits and writes does before it is killed without
 * cleaning up. */
static void crash_child(const char *path, const char *typed, const char *untitled)
{
    session *s = session_open("state");
    tabs *list = tabs_create();
    CHECK(s && list);
    tab *first = open_file(list, path);
    editor_select(first->ed, 0, 0);
    editor_insert(first->ed, typed, strlen(typed));
    if (untitled) {
        tab *other = add(list);
        tabs_activate(list, other);
        editor_insert(other->ed, untitled, strlen(untitled));
    }
    CHECK(session_write(s, list, tabs_active(list), NULL, false));
}

#ifdef _WIN32
static const char *own_program;

static void crash_with(const char *path, const char *typed, const char *untitled)
{
    /* The same program again, which ends without session_close. */
    char quoted_typed[64], quoted_untitled[64];
    snprintf(quoted_typed, sizeof(quoted_typed), "\"%s\"", typed);
    snprintf(quoted_untitled, sizeof(quoted_untitled), "\"%s\"", untitled ? untitled : "");
    CHECK(_spawnl(_P_WAIT, own_program, own_program, "--crash", path, quoted_typed, quoted_untitled, NULL) == 0);
}
#else
static void crash_with(const char *path, const char *typed, const char *untitled)
{
    const pid_t child = fork();
    CHECK(child >= 0);
    if (!child) {
        crash_child(path, typed, untitled);
        _exit(0); /* No session_close. */
    }
    int status;
    CHECK(waitpid(child, &status, 0) == child && WIFEXITED(status) && !WEXITSTATUS(status));
}
#endif

int main(int argc, char **argv)
{
#ifdef _WIN32
    own_program = argv[0];
    if (argc == 5 && !strcmp(argv[1], "--crash")) {
        crash_child(argv[2], argv[3], argv[4][0] ? argv[4] : NULL);
        _exit(0);
    }
    char directory[PATH_MAX];
    CHECK(test_folder(directory) && !chdir(directory));
#else
    (void)argc;
    (void)argv;
    char directory[] = "session-test-XXXXXX";
    CHECK(mkdtemp(directory) && !chdir(directory));
#endif
    put("a.reml", "alpha\nbeta\n");
    put("b.reml", "gamma\r\ndelta\r\n");
    char folder[PATH_MAX], a[PATH_MAX], b[PATH_MAX];
    CHECK(realpath(".", folder) && realpath("a.reml", a) && realpath("b.reml", b));

    /* Tabs, the active one, positions, the folder and unsaved text return. */
    session *s = session_open("state");
    tabs *list = tabs_create();
    CHECK(s && list);
    tab *first = open_file(list, "a.reml"), *second = open_file(list, "b.reml"), *third = add(list);
    tabs_activate(list, third);
    editor_insert(third->ed, "未保存のメモ", strlen("未保存のメモ"));
    editor_select(first->ed, 6, 10);
    editor_select(second->ed, 6, 6);
    editor_insert(second->ed, "new ", 4);
    tabs_activate(list, second);
    CHECK(session_stale(s, list, second, folder));
    CHECK(session_write(s, list, second, folder, false));
    CHECK(!session_stale(s, list, second, folder));

    /* A running instance is left alone. */
    restored other = restore(NULL);
    CHECK(other.made == 0 && !other.folder);
    drop(&other);

    /* Only what changed is written again, and old texts are removed. */
    editor_insert(second->ed, "!", 1);
    CHECK(session_stale(s, list, second, folder));
    CHECK(session_write(s, list, second, folder, false));
    editor_select(first->ed, 0, 0);
    CHECK(session_stale(s, list, second, folder));
    editor_select(first->ed, 6, 10);
    CHECK(session_write(s, list, second, folder, false));
    CHECK(entries("state/sessions") == 1);
    tabs_destroy(list);
    session_close(s);

    restored r = restore(NULL);
    CHECK(r.made == 3 && tabs_count(r.list) == 4 && r.folder && !strcmp(r.folder, folder));
    tab *one = tabs_find(r.list, a), *two = tabs_find(r.list, b), *memo = tabs_at(r.list, 3);
    CHECK(one && two && tabs_at(r.list, 1) == one && tabs_at(r.list, 2) == two);
    CHECK(tabs_active(r.list) == two);
    CHECK(!editor_modified(one->ed) && editor_get_view(one->ed).anchor == 6 && editor_get_view(one->ed).cursor == 10);
    CHECK(editor_modified(two->ed) && text_is(two, "gamma\nnew !delta\n") && two->file.crlf);
    CHECK(editor_get_view(two->ed).cursor == 11 && two->notice == DISK_SAME && file_unchanged(&two->file));
    CHECK(editor_undo(two->ed) && text_is(two, "gamma\ndelta\n") && !editor_modified(two->ed));
    CHECK(editor_redo(two->ed));
    CHECK(!memo->file.path && editor_modified(memo->ed) && text_is(memo, "未保存のメモ"));

    /* What was taken over stays until it has been written again. */
    CHECK(entries("state/sessions") == 2);
    CHECK(session_write(r.s, r.list, tabs_active(r.list), folder, false));
    CHECK(entries("state/sessions") == 1);

    /* Quitting without saving drops the text and keeps the file's tab. */
    two->discard = memo->discard = true;
    CHECK(session_write(r.s, r.list, tabs_active(r.list), folder, true));
    drop(&r);
    r = restore(NULL);
    CHECK(r.made == 2 && !editor_modified(tabs_find(r.list, b)->ed));
    CHECK(session_write(r.s, r.list, tabs_active(r.list), folder, false));
    drop(&r);

    /* Asking for the remembered folder, written either way, brings back all. */
    char slashed[PATH_MAX + 1];
    snprintf(slashed, sizeof(slashed), "%s/", folder);
    r = restore(slashed);
    CHECK(r.made == 2);
    CHECK(session_write(r.s, r.list, tabs_active(r.list), slashed, false));
    drop(&r);
    r = restore(folder);
    CHECK(r.made == 2);
    CHECK(session_write(r.s, r.list, tabs_active(r.list), folder, false));
    drop(&r);

    /* Asking for another folder brings back unsaved text only. */
    r = restore("/elsewhere");
    CHECK(r.made == 0 && !r.folder);
    CHECK(session_write(r.s, r.list, tabs_active(r.list), "/elsewhere", false));
    drop(&r);

    /* A killed process loses nothing, and a changed file is not overwritten
     * without asking. */
    crash_with("a.reml", "typed ", "scratch");
    put("a.reml", "changed outside, and longer\n");
    r = restore(NULL);
    one = tabs_find(r.list, a);
    CHECK(r.made == 2 && one && editor_modified(one->ed) && text_is(one, "typed alpha\nbeta\n"));
    CHECK(one->notice == DISK_CONFLICT && !file_unchanged(&one->file));
    size_t length;
    char *text = editor_copy_text(one->ed, &length);
    CHECK(file_save(&one->file, text, length, false) == FILE_CHANGED_ON_DISK);
    free(text);
    CHECK(session_write(r.s, r.list, tabs_active(r.list), NULL, false));
    drop(&r);

    /* So does a removed file. Two ended instances editing one file both
     * return, the second one untitled. */
    put("b.reml", "gamma\n");
    crash_with("b.reml", "one ", NULL);
    crash_with("b.reml", "two ", NULL);
    CHECK(!unlink("a.reml"));
    r = restore(NULL);
    one = tabs_find(r.list, a);
    CHECK(one && editor_modified(one->ed) && one->notice == DISK_REMOVED && text_is(one, "typed alpha\nbeta\n"));
    two = tabs_find(r.list, b);
    CHECK(two && editor_modified(two->ed));
    size_t copies = 0;
    for (size_t i = 0; i < tabs_count(r.list); ++i) {
        const tab *each = tabs_at(r.list, i);
        copies += !each->file.path && (text_is(each, "one gamma\n") || text_is(each, "two gamma\n"));
    }
    CHECK(copies == 1);
    CHECK(session_write(r.s, r.list, tabs_active(r.list), NULL, false));
    CHECK(entries("state/sessions") == 1 && entries("state/unrecovered") == 0);
    drop(&r);

    /* What cannot be read is moved aside instead of removed. */
    CHECK(!mkdir("state/sessions/broken", 0700));
    put("state/sessions/broken/session.json", "{ not json");
    r = restore(NULL);
    CHECK(session_write(r.s, r.list, tabs_active(r.list), NULL, false));
    CHECK(entries("state/unrecovered") == 1);
    drop(&r);

#ifdef _WIN32
    CHECK(!chdir("C:/"));
    test_remove_tree(directory);
#else
    CHECK(!chdir(".."));
    char command[256];
    snprintf(command, sizeof(command), "rm -rf '%s'", directory);
    CHECK(!system(command));
#endif
    puts("session tests passed");
    return 0;
}
