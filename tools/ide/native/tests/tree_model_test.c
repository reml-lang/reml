#include "tree_model.h"

#include "fileops.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef _WIN32
#include "test_win32.h"
#else
#include <limits.h>
#include <unistd.h>
#endif

static int failures;
#define CHECK(condition)                                                        \
    do {                                                                        \
        if (!(condition)) {                                                     \
            fprintf(stderr, "line %d: %s\n", __LINE__, #condition);             \
            ++failures;                                                         \
        }                                                                       \
    } while (0)

static void touch(const char *path)
{
    FILE *file = fopen(path, "w");
    if (file) fclose(file);
}

static void paths(void)
{
    char *joined = join_path("/", "a");
    CHECK(joined && !strcmp(joined, "/a"));
    free(joined);
    joined = join_path("/x/y", "z.txt");
    CHECK(joined && !strcmp(joined, "/x/y/z.txt"));
    free(joined);
    CHECK(!strcmp(base_name("/x/y/z.txt"), "z.txt") && !strcmp(base_name("plain"), "plain"));
}

static void rules(void)
{
    char real[PATH_MAX];
#ifdef _WIN32
    CHECK(test_folder(real));
#else
    char root[PATH_MAX] = "/tmp/ide-tree-model-XXXXXX";
    CHECK(mkdtemp(root));
    CHECK(realpath(root, real));
#endif
    char sub[PATH_MAX], other[PATH_MAX], file[PATH_MAX], inner[PATH_MAX], clash[PATH_MAX];
    snprintf(sub, sizeof(sub), "%s/sub", real);
    snprintf(other, sizeof(other), "%s/other", real);
    snprintf(file, sizeof(file), "%s/a.txt", real);
    snprintf(inner, sizeof(inner), "%s/sub/in.txt", real);
    snprintf(clash, sizeof(clash), "%s/other/a.txt", real);
    CHECK(!fileops_create_folder(sub) && !fileops_create_folder(other));
    touch(file);
    touch(inner);
    touch(clash);

    CHECK(tree_may_move_into(file, sub));          /* A free name in another folder. */
    CHECK(!tree_may_move_into(file, real));        /* Where it already is. */
    CHECK(!tree_may_move_into(file, other));       /* The name is taken. */
    CHECK(!tree_may_move_into(sub, sub));          /* Into itself. */
    char deeper[PATH_MAX];
    snprintf(deeper, sizeof(deeper), "%s/sub/deeper", real);
    CHECK(!fileops_create_folder(deeper));
    CHECK(!tree_may_move_into(sub, deeper));       /* Into what is inside it. */
    CHECK(tree_may_move_into(other, sub));

    pathset selected = {0}, roots = {0};
    pathset_add(&selected, sub);
    pathset_add(&selected, inner);
    pathset_add(&selected, file);
    char gone[PATH_MAX];
    snprintf(gone, sizeof(gone), "%s/gone.txt", real);
    pathset_add(&selected, gone);
    tree_roots(&selected, NULL, &roots);
    CHECK(roots.count == 2 && pathset_contains(&roots, sub) && pathset_contains(&roots, file));
    pathset_clear(&roots);
    pathset_clear(&selected);
    tree_roots(&selected, other, &roots);          /* Nothing selected: the focus. */
    CHECK(roots.count == 1 && pathset_contains(&roots, other));
    pathset_clear(&roots);
    tree_roots(&selected, gone, &roots);           /* A focus that is gone. */
    CHECK(roots.count == 0);

    char title[96], detail[600];
    pathset one = {0};
    pathset_add(&one, sub);
    tree_delete_text(&one, title, sizeof(title), detail, sizeof(detail));
    CHECK(strstr(title, "ゴミ箱") && strstr(detail, sub) && strstr(detail, "中身ごと"));
    pathset_clear(&one);
    pathset_add(&one, file);
    tree_delete_text(&one, title, sizeof(title), detail, sizeof(detail));
    CHECK(strstr(detail, file) && !strstr(detail, "中身ごと"));
    pathset many = {0};
    for (int i = 0; i < 12; ++i) {
        char name[64];
        snprintf(name, sizeof(name), "/x/item%d", i);
        pathset_add(&many, name);
    }
    tree_delete_text(&many, title, sizeof(title), detail, sizeof(detail));
    CHECK(strstr(detail, "12 個") && strstr(detail, "item7") && !strstr(detail, "item8") && strstr(detail, "…"));
    tree_delete_text(&many, title, sizeof(title), detail, 24);   /* Small buffers are cut, not overrun. */
    CHECK(strlen(detail) < 24);
    pathset_clear(&many);
    pathset_clear(&one);

#ifdef _WIN32
    test_remove_tree(real);
#else
    char command[PATH_MAX + 16];
    snprintf(command, sizeof(command), "rm -rf '%s'", real);
    CHECK(!system(command));
#endif
}

static tree_action key(unsigned code, bool shift, bool other, bool command, tree_cursor at)
{
    return tree_key_action(code, shift, other, command, &at);
}

static void keys(void)
{
    const tree_cursor file = {.here = 3, .count = 10, .page = 4, .has_item = true, .parent_row = 1, .selected = 1};
    const tree_cursor folder = {.here = 3, .count = 10, .page = 4, .has_item = true, .is_folder = true,
                                .parent_row = -1, .selected = 1};
    const tree_cursor none = {.here = -1, .count = 10, .page = 4, .selected = 0};
    tree_action a;

    a = key(TREE_KEY_DOWN, false, false, false, file);
    CHECK(a.what == TREE_GO && a.row == 4 && !a.extend);
    a = key(TREE_KEY_UP, true, false, false, file);
    CHECK(a.what == TREE_GO && a.row == 2 && a.extend);
    a = key(TREE_KEY_UP, false, false, false, none);
    CHECK(a.what == TREE_GO && a.row == 0);                       /* From nothing, the first row. */
    a = key(TREE_KEY_DOWN, false, false, false, none);
    CHECK(a.what == TREE_GO && a.row == 0);
    a = key(TREE_KEY_HOME, false, false, false, file);
    CHECK(a.row == 0);
    a = key(TREE_KEY_END, true, false, false, file);
    CHECK(a.what == TREE_GO && a.row == 9 && a.extend);
    a = key(TREE_KEY_PAGE_DOWN, false, false, false, file);
    CHECK(a.row == 7);
    a = key(TREE_KEY_PAGE_UP, false, false, false, file);
    CHECK(a.row == -1);                                           /* The caller keeps it in the list. */
    tree_cursor small = file;
    small.page = 0;
    a = key(TREE_KEY_PAGE_DOWN, false, false, false, small);
    CHECK(a.row == 4);                                            /* A page is at least a row. */

    a = key(TREE_KEY_LEFT, false, false, false, file);
    CHECK(a.what == TREE_GO && a.row == 1);                       /* To the folder it is in. */
    tree_cursor top = file;
    top.parent_row = -1;
    CHECK(key(TREE_KEY_LEFT, false, false, false, top).what == TREE_SWALLOW);
    tree_cursor open = folder;
    open.is_open = true;
    CHECK(key(TREE_KEY_LEFT, false, false, false, open).what == TREE_TOGGLE);   /* Closes it. */
    CHECK(key(TREE_KEY_RIGHT, false, false, false, folder).what == TREE_TOGGLE); /* Opens it. */
    open.has_child = true;
    a = key(TREE_KEY_RIGHT, false, false, false, open);
    CHECK(a.what == TREE_GO && a.row == 4);                       /* Into the first entry. */
    open.has_child = false;
    CHECK(key(TREE_KEY_RIGHT, false, false, false, open).what == TREE_SWALLOW);
    CHECK(key(TREE_KEY_RIGHT, false, false, false, file).what == TREE_SWALLOW);

    CHECK(key(TREE_KEY_SPACE, false, false, false, file).what == TREE_OPEN_FILE);
    CHECK(key(TREE_KEY_SPACE, false, false, false, folder).what == TREE_TOGGLE);
    CHECK(key(TREE_KEY_SPACE, false, false, false, none).what == TREE_SWALLOW);
    CHECK(key(TREE_KEY_RETURN, false, false, false, file).what == TREE_RENAME);
    CHECK(key(TREE_KEY_ENTER, false, false, false, file).what == TREE_RENAME);
    CHECK(key(TREE_KEY_FORWARD_DELETE, false, false, false, file).what == TREE_DELETE);
    CHECK(key(TREE_KEY_BACKSPACE, false, false, false, file).what == TREE_SWALLOW);   /* Plain Delete does nothing. */
    CHECK(key(TREE_KEY_BACKSPACE, false, true, true, file).what == TREE_DELETE);       /* Command + Delete. */
    CHECK(key(TREE_KEY_BACKSPACE, false, true, false, file).what == TREE_PASS);        /* Option + Delete. */
    CHECK(key(TREE_KEY_DOWN, false, true, true, file).what == TREE_PASS);              /* Command + Down is the menus'. */
    tree_cursor many = file;
    many.selected = 3;
    CHECK(key(TREE_KEY_ESCAPE, false, false, false, many).what == TREE_UNSELECT);
    CHECK(key(TREE_KEY_ESCAPE, false, false, false, file).what == TREE_LEAVE);
    CHECK(key(TREE_KEY_TAB, false, false, false, many).what == TREE_LEAVE);
    CHECK(key(0, false, false, false, file).what == TREE_SWALLOW);    /* A letter does not edit the document. */
}

int main(void)
{
    paths();
    rules();
    keys();
    if (failures) fprintf(stderr, "%d failures\n", failures);
    return failures ? 1 : 0;
}
