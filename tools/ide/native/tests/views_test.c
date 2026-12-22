#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#include "test_win32.h"
#define mkdir(path, mode) _mkdir(path)
#else
#include <sys/stat.h>
#include <unistd.h>
#endif

#include "complete.h"
#include "explorer.h"
#include "problems.h"

#define CHECK(expression) do { \
    if (!(expression)) { \
        fprintf(stderr, "line %d: %s\n", __LINE__, #expression); \
        exit(EXIT_FAILURE); \
    } \
} while (0)

static bool text_is(editor *ed, const char *expected)
{
    size_t length;
    char *text = editor_copy_text(ed, &length);
    const bool same = text && !strcmp(text, expected);
    if (!same) fprintf(stderr, "text: %s\n", text);
    free(text);
    return same;
}

static void positions(void)
{
    const char line[] = "a日😀b"; /* UTF-16 units 1, 1, 2, 1. */
    CHECK(lsp_character_of(line, 4) == 2 && lsp_character_of(line, 8) == 4);
    CHECK(lsp_byte_of(line, 9, 2) == 4 && lsp_byte_of(line, 9, 4) == 8 && lsp_byte_of(line, 9, 99) == 9);
}

static void completing(void)
{
    const char code[] = "fn greet() {}\nlet greeting = \"挨拶\"\n  gr\n";
    editor *ed = editor_create(code, sizeof(code) - 1);
    completion *list = completion_create();
    CHECK(ed && list);
    editor_go_to(ed, 3, 5);
    CHECK(completion_begin(list, editor_document(ed)));
    completion_update(list, editor_document(ed), true);
    CHECK(completion_count(list) == 2 && !strcmp(completion_label(list, 0), "greet"));
    CHECK(!strcmp(completion_source(list, 0), "このファイル"));

    /* The server adds a path with an import. */
    const lsp_edit import = {{{0, 0}, {0, 0}}, "use std.parse as Parse\n"};
    const lsp_item item = {.label = "std.parse.grapheme", .filter = "gr std.parse.grapheme",
                           .text = "Parse.grapheme", .has_range = true, .range = {{2, 2}, {2, 4}},
                           .extra = &import, .extra_count = 1};
    completion_add(list, &item, 1);
    completion_update(list, editor_document(ed), false);
    CHECK(completion_count(list) == 3);
    /* Typing narrows, and the selection wraps. */
    editor_insert(ed, "a", 1);
    completion_update(list, editor_document(ed), false);
    CHECK(completion_count(list) == 1 && !strcmp(completion_label(list, 0), "std.parse.grapheme"));
    completion_move(list, -1);
    CHECK(completion_selected(list) == 0);
    CHECK(completion_accept(list, ed) && !completion_open(list));
    CHECK(text_is(ed, "use std.parse as Parse\nfn greet() {}\nlet greeting = \"挨拶\"\n  Parse.grapheme\n"));
    CHECK(editor_undo(ed));

    /* Leaving the word closes the list. */
    editor_go_to(ed, 3, 5);
    CHECK(completion_begin(list, editor_document(ed)));
    completion_update(list, editor_document(ed), false);
    editor_insert(ed, " ", 1);
    completion_update(list, editor_document(ed), false);
    CHECK(!completion_open(list));
    completion_destroy(list);
    editor_destroy(ed);
}

static void reporting(void)
{
    const char code[] = "fn main() {\n  let x: Int = \"a\"\n  println(y)\n}\n";
    editor *ed = editor_create(code, sizeof(code) - 1);
    problems *list = problems_create();
    CHECK(ed && list);
    const lsp_diagnostic server = {{{2, 10}, {2, 11}}, 1, "unknown y"};
    problems_set_server(list, &server, 1, editor_document(ed));
    problems_set_check(list,
        "error: 型が一致しません\n  --> /tmp/none.reml:2:16\n  code: type.mismatch\n\n"
        "error: 重複\n  --> /tmp/none.reml:3:11\n\n"
        "warning: 他のファイル\n  --> /tmp/other.reml:1:1\n",
        "/tmp/none.reml", editor_document(ed));
    CHECK(problems_count(list, true) == 2 && problems_count(list, false) == 0);
    CHECK(!strcmp(problems_on_line(list, 1), "型が一致しません") && !problems_on_line(list, 0));
    size_t count, line, start;
    const editor_mark *marks = problems_marks(list, &count);
    CHECK(count == 2 && marks[0].line == 2 && marks[0].start == 10 && marks[1].line == 1);
    CHECK(marks[1].start == 15 && marks[1].end == 16);
    CHECK(problems_next(list, 0, &line, &start) && line == 1);
    CHECK(problems_next(list, 2, &line, &start) && line == 1);
    problems_clear_check(list);
    CHECK(problems_count(list, true) == 1);
    problems_clear(list);
    CHECK(!problems_next(list, 0, &line, &start));
    problems_destroy(list);
    editor_destroy(ed);
}

static void write_file(const char *path)
{
    FILE *file = fopen(path, "w");
    CHECK(file);
    fclose(file);
}

static void listing(void)
{
#ifdef _WIN32
    char folder[PATH_MAX];
    CHECK(test_folder(folder));
#else
    char folder[] = "/tmp/reml-ide-views-XXXXXX";
    CHECK(mkdtemp(folder));
#endif
    CHECK(!chdir(folder));
    CHECK(!mkdir("src", 0700) && !mkdir(".git", 0700) && !mkdir("src/deep", 0700));
    write_file("b.reml");
    write_file("A.txt");
    write_file("src/deep/c.reml");
    explorer *files = explorer_create();
    CHECK(files && !explorer_set_root(files, "/tmp/reml-ide-none"));
    CHECK(explorer_set_root(files, folder));
    uic_tree *tree = explorer_tree(files);
    CHECK(uic_tree_row_count(tree) == 3); /* src, A.txt, b.reml */
    const uic_item src = uic_tree_row(tree, 0, NULL);
    CHECK(!strcmp(uic_tree_label(tree, src), "src") && !strcmp(uic_tree_label(tree, uic_tree_row(tree, 1, NULL)), "A.txt"));
    char path[1024];
    snprintf(path, sizeof(path), "%s/src/deep/c.reml", folder);
    const uic_item found = explorer_reveal(files, path);
    CHECK(found && uic_tree_row_count(tree) == 5);
    char *full = explorer_path(files, found);
    CHECK(full && !strcmp(full, path));
    free(full);
    CHECK(!explorer_reveal(files, "/etc/hosts"));
    /* Finding does not open folders. */
    explorer_toggle(files, src);
    CHECK(!explorer_find(files, path) && uic_tree_row_count(tree) == 3);
    explorer_toggle(files, src);
    CHECK(explorer_reveal(files, path) && explorer_find(files, path));
    write_file("src/new.reml");
    explorer_refresh(files);
    CHECK(uic_tree_row_count(explorer_tree(files)) == 6); /* Folders stay open. */
    explorer_destroy(files);
    CHECK(!unlink("src/deep/c.reml") && !unlink("src/new.reml") && !rmdir("src/deep") && !rmdir("src"));
    CHECK(!unlink("b.reml") && !unlink("A.txt") && !rmdir(".git"));
#ifdef _WIN32
    CHECK(!chdir("C:/"));
    test_remove_tree(folder);
#else
    CHECK(!chdir("/") && !rmdir(folder));
#endif
}

int main(void)
{
    positions();
    completing();
    reporting();
    listing();
    return EXIT_SUCCESS;
}
