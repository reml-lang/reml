#define _DARWIN_C_SOURCE
#include "fileops.h"

#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef _WIN32
#include "test_win32.h"
#else
#include <ftw.h>
#include <limits.h>
#include <sys/stat.h>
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

#ifndef _WIN32
static int remove_one(const char *path, const struct stat *info, int flag, struct FTW *where)
{
    (void)info;
    (void)flag;
    (void)where;
    return remove(path);
}
#endif

static void write_text(const char *path, const char *text)
{
    FILE *file = fopen(path, "w");
    if (file) {
        fputs(text, file);
        fclose(file);
    }
}

static char *read_text(const char *path, char *buffer, size_t size)
{
    FILE *file = fopen(path, "r");
    buffer[0] = '\0';
    if (file) {
        size_t used = fread(buffer, 1, size - 1, file);
        buffer[used] = '\0';
        fclose(file);
    }
    return buffer;
}

int main(void)
{
    CHECK(!fileops_name_problem("a.reml") && !fileops_name_problem("日本語.reml") && !fileops_name_problem(".hidden"));
    CHECK(fileops_name_problem("") && fileops_name_problem("a/b") && fileops_name_problem("..") &&
          fileops_name_problem("."));
    char big[300];
    memset(big, 'x', sizeof(big) - 1);
    big[sizeof(big) - 1] = '\0';
    CHECK(fileops_name_problem(big));

    CHECK(fileops_inside("/a/b", "/a") && fileops_inside("/a", "/a") && !fileops_inside("/ab", "/a") &&
          fileops_inside("/a", "/") && fileops_inside("/a/b/", "/a/b"));
    char text[PATH_MAX];
    fileops_parent("/a/b/c.txt", text, sizeof(text));
    CHECK(!strcmp(text, "/a/b"));
    fileops_parent("/c.txt", text, sizeof(text));
    CHECK(!strcmp(text, "/"));
    CHECK(!strcmp(fileops_relative("/a", "/a/b/c"), "b/c") && !strcmp(fileops_relative("/a/", "/a/b"), "b") &&
          !strcmp(fileops_relative("/a", "/ab/c"), "/ab/c") && !strcmp(fileops_relative("/a", "/a"), ".") &&
          !strcmp(fileops_relative(NULL, "/x"), "/x"));

#ifdef _WIN32
    CHECK(fileops_name_problem("a\\b") && fileops_name_problem("a:b") && fileops_name_problem("a.") &&
          fileops_name_problem("nul") && fileops_name_problem("Com1.txt") && !fileops_name_problem("console"));
    fileops_parent("C:/a", text, sizeof(text));
    CHECK(!strcmp(text, "C:/"));
    char root[PATH_MAX];
    if (!test_folder(root)) return 2;
#else
    char root[] = "/private/tmp/ide-fileops-XXXXXX";
    if (!mkdtemp(root)) return 2;
#endif
    char one[PATH_MAX], two[PATH_MAX], three[PATH_MAX];

    snprintf(one, sizeof(one), "%s/a.txt", root);
    CHECK(fileops_create_file(one) == 0 && fileops_exists(one) && !fileops_is_folder(one));
    CHECK(fileops_create_file(one) == EEXIST);
    snprintf(two, sizeof(two), "%s/dir", root);
    CHECK(fileops_create_folder(two) == 0 && fileops_is_folder(two) && fileops_create_folder(two) == EEXIST);

    fileops_unique(root, "a.txt", three, sizeof(three));
    snprintf(two, sizeof(two), "%s/a copy.txt", root);
    CHECK(!strcmp(three, two));
    write_text(two, "x");
    fileops_unique(root, "a.txt", three, sizeof(three));
    snprintf(two, sizeof(two), "%s/a copy 2.txt", root);
    CHECK(!strcmp(three, two));
    fileops_unique(root, "fresh.txt", three, sizeof(three));
    snprintf(two, sizeof(two), "%s/fresh.txt", root);
    CHECK(!strcmp(three, two));
    snprintf(two, sizeof(two), "%s/.rc", root);
    write_text(two, "x");
    fileops_unique(root, ".rc", three, sizeof(three));
    snprintf(two, sizeof(two), "%s/.rc copy", root);
    CHECK(!strcmp(three, two));

    /* Moving and renaming never replace. */
    write_text(one, "hello");
    snprintf(two, sizeof(two), "%s/b.txt", root);
    CHECK(fileops_move(one, two) == 0 && !fileops_exists(one) && fileops_exists(two));
    write_text(one, "other");
    CHECK(fileops_move(one, two) == EEXIST);
    char buffer[64];
    CHECK(!strcmp(read_text(two, buffer, sizeof(buffer)), "hello"));
    CHECK(!strcmp(read_text(one, buffer, sizeof(buffer)), "other"));
    snprintf(three, sizeof(three), "%s/missing-dir/x", root);
    CHECK(fileops_move(two, three) != 0 && fileops_exists(two));

    /* A folder goes into another, not into itself. */
    snprintf(one, sizeof(one), "%s/dir", root);
    snprintf(two, sizeof(two), "%s/dir/sub", root);
    CHECK(fileops_create_folder(two) == 0);
    snprintf(three, sizeof(three), "%s/dir/sub/dir", root);
    CHECK(fileops_move(one, three) == EINVAL && fileops_is_folder(one));
    CHECK(fileops_copy(one, three) == EINVAL && !fileops_exists(three));

    /* Copies keep the original, and take whole folders. */
    snprintf(three, sizeof(three), "%s/dir/sub/inner.txt", root);
    write_text(three, "inner");
    snprintf(two, sizeof(two), "%s/dir copy", root);
    CHECK(fileops_copy(one, two) == 0);
    snprintf(three, sizeof(three), "%s/dir copy/sub/inner.txt", root);
    CHECK(!strcmp(read_text(three, buffer, sizeof(buffer)), "inner"));
    snprintf(three, sizeof(three), "%s/dir/sub/inner.txt", root);
    CHECK(fileops_exists(three));
    CHECK(fileops_copy(one, two) == EEXIST);
    snprintf(one, sizeof(one), "%s/b.txt", root);
    snprintf(two, sizeof(two), "%s/b copy.txt", root);
    CHECK(fileops_copy(one, two) == 0 && !strcmp(read_text(two, buffer, sizeof(buffer)), "hello"));

#ifdef _WIN32
    /* Japanese names, and renaming only the case of a name. */
    snprintf(one, sizeof(one), "%s/日本語", root);
    snprintf(two, sizeof(two), "%s/日本語 copy", root);
    CHECK(fileops_create_folder(one) == 0);
    snprintf(three, sizeof(three), "%s/日本語/中.txt", root);
    CHECK(fileops_create_file(three) == 0 && fileops_copy(one, two) == 0);
    snprintf(three, sizeof(three), "%s/日本語 copy/中.txt", root);
    CHECK(fileops_exists(three));
    snprintf(one, sizeof(one), "%s/b.txt", root);
    snprintf(two, sizeof(two), "%s/B.txt", root);
    CHECK(fileops_move(one, two) == 0 && !strcmp(read_text(two, buffer, sizeof(buffer)), "hello"));
    test_remove_tree(root);
#else
    nftw(root, remove_one, 16, FTW_DEPTH | FTW_PHYS);
#endif
    if (failures) fprintf(stderr, "%d failures\n", failures);
    return failures ? 1 : 0;
}
