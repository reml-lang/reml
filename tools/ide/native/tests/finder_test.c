#include "finder.h"

#define _DARWIN_C_SOURCE
#include <ftw.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

static int failures;
#define CHECK(condition)                                                        \
    do {                                                                        \
        if (!(condition)) {                                                     \
            fprintf(stderr, "line %d: %s\n", __LINE__, #condition);             \
            ++failures;                                                         \
        }                                                                       \
    } while (0)

static int remove_one(const char *path, const struct stat *info, int flag, struct FTW *where)
{
    (void)info;
    (void)flag;
    (void)where;
    return remove(path);
}

static void touch(const char *root, const char *relative)
{
    char path[PATH_MAX];
    snprintf(path, sizeof(path), "%s/%s", root, relative);
    for (char *slash = strchr(path + strlen(root) + 1, '/'); slash; slash = strchr(slash + 1, '/')) {
        *slash = '\0';
        mkdir(path, 0700);
        *slash = '/';
    }
    FILE *file = fopen(path, "w");
    if (file) {
        fputs("x\n", file);
        fclose(file);
    }
}

int main(void)
{
    const char *tmp = getenv("TMPDIR");
    char template[PATH_MAX];
    snprintf(template, sizeof(template), "%s/ide-finder-XXXXXX", tmp && *tmp ? tmp : "/tmp");
    if (!mkdtemp(template)) return 1;
    touch(template, "src/main.reml");
    touch(template, "src/util/main_helper.reml");
    touch(template, "docs/Main Notes.md");
    touch(template, "docs/日本語/設計.md");
    touch(template, ".hidden/secret.txt");
    touch(template, "src/.cache");
    char link[PATH_MAX], target[PATH_MAX];
    snprintf(link, sizeof(link), "%s/loop", template);
    snprintf(target, sizeof(target), "%s", template);
    symlink(target, link);                       /* A link to a folder: not followed. */
    snprintf(link, sizeof(link), "%s/alias.md", template);
    snprintf(target, sizeof(target), "%s/docs/Main Notes.md", template);
    symlink(target, link);                       /* A link to a file: listed. */

    bool truncated = true;
    finder_files *files = finder_scan(template, 100, &truncated);
    CHECK(files && !truncated && finder_count(files) == 5);
    bool saw_hidden = false, saw_loop = false;
    for (size_t i = 0; files && i < finder_count(files); ++i) {
        saw_hidden |= strstr(finder_path(files, i), "secret") || strstr(finder_path(files, i), ".cache");
        saw_loop |= !strncmp(finder_path(files, i), "loop", 4);
    }
    CHECK(!saw_hidden && !saw_loop);
    CHECK(files && !strcmp(finder_path(files, 0), "alias.md"));   /* By name. */

    size_t out[16];
    CHECK(finder_rank(files, "", out, 16) == 5);
    CHECK(finder_rank(files, "main", out, 16) == 3);
    /* The file name beats the folder name, then the shorter path. */
    CHECK(!strcmp(finder_path(files, out[0]), "src/main.reml"));
    CHECK(!strcmp(finder_path(files, out[1]), "docs/Main Notes.md") ||
          !strcmp(finder_path(files, out[1]), "src/util/main_helper.reml"));
    CHECK(finder_rank(files, "SRC helper", out, 16) == 1);       /* Every word, any case. */
    CHECK(finder_rank(files, "設計", out, 16) == 1);
    CHECK(finder_rank(files, "nothing", out, 16) == 0);
    CHECK(finder_rank(files, "main", out, 1) == 3);              /* Counts past the capacity. */
    finder_free(files);

    size_t tops;
    char **top = finder_top(template, &tops);
    CHECK(top && tops == 3 && !strcmp(top[0], "alias.md") && !strcmp(top[1], "docs") && !strcmp(top[2], "src"));
    finder_free_names(top, tops);

    files = finder_scan(template, 2, &truncated);
    CHECK(files && truncated && finder_count(files) == 2);
    finder_free(files);
    CHECK(!finder_scan("/nonexistent-folder-for-test", 10, &truncated));

    char path[64];
    size_t number;
    const char *text;
    CHECK(finder_parse_hit("./src/a:b.reml:12:let x = 1", path, sizeof(path), &number, &text) &&
          !strcmp(path, "./src/a:b.reml") && number == 12 && !strcmp(text, "let x = 1"));
    CHECK(finder_parse_hit("a.md:3:12:3", path, sizeof(path), &number, &text) && !strcmp(path, "a.md") &&
          number == 3 && !strcmp(text, "12:3"));
    CHECK(!finder_parse_hit("no numbers here", path, sizeof(path), &number, &text));
    CHECK(!finder_parse_hit(":5:x", path, sizeof(path), &number, &text));
    CHECK(!finder_parse_hit("verylongpathname:5:x", path, 8, &number, &text));

    nftw(template, remove_one, 16, FTW_DEPTH | FTW_PHYS);   /* This test's own folder. */
    if (failures) fprintf(stderr, "%d failed\n", failures);
    return failures ? 1 : 0;
}
