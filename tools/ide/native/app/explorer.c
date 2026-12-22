#include "explorer.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef _WIN32
#include "platform_win32.h"
#else
#include <dirent.h>
#include <strings.h>
#include <sys/stat.h>
#endif

enum { ENTRY_LIMIT = 5000 };

struct explorer {
    char *root;
    uic_tree *tree;
};

typedef struct { char *name; bool folder; } entry;

explorer *explorer_create(void)
{
    explorer *files = calloc(1, sizeof(*files));
    if (files) files->tree = uic_tree_create();
    if (files && !files->tree) {
        free(files);
        return NULL;
    }
    return files;
}

void explorer_destroy(explorer *files)
{
    if (!files) return;
    uic_tree_destroy(files->tree);
    free(files->root);
    free(files);
}

const char *explorer_root(const explorer *files) { return files->root; }
uic_tree *explorer_tree(explorer *files) { return files->tree; }

static char *join(const char *folder, const char *name)
{
    const size_t size = strlen(folder) + strlen(name) + 2;
    char *path = malloc(size);
    if (path) snprintf(path, size, "%s%s%s", folder, folder[strlen(folder) - 1] == '/' ? "" : "/", name);
    return path;
}

char *explorer_path(const explorer *files, uic_item item)
{
    if (!files->root) return NULL;
    if (!item) return strdup(files->root);
    const char *name = uic_tree_label(files->tree, item);
    char *folder = name ? explorer_path(files, uic_tree_parent(files->tree, item)) : NULL;
    char *path = folder ? join(folder, name) : NULL;
    free(folder);
    return path;
}

/* Folders first, then names without regard to case. */
static int in_order(const void *left, const void *right)
{
    const entry *a = left, *b = right;
    if (a->folder != b->folder) return a->folder ? -1 : 1;
    const int order = strcasecmp(a->name, b->name);
    return order ? order : strcmp(a->name, b->name);
}

static bool read_folder(explorer *files, uic_item item)
{
    char *path = explorer_path(files, item);
    DIR *folder = path ? opendir(path) : NULL;
    if (!folder) {
        free(path);
        return false;
    }
    entry *entries = NULL;
    size_t count = 0, capacity = 0;
    struct dirent *next;
    while (count < ENTRY_LIMIT && (next = readdir(folder))) {
        if (next->d_name[0] == '.') continue;
        if (count == capacity) {
            capacity = capacity ? capacity * 2 : 64;
            entry *grown = realloc(entries, capacity * sizeof(*entries));
            if (!grown) break;
            entries = grown;
        }
        bool is_folder = next->d_type == DT_DIR;
        if (next->d_type == DT_LNK || next->d_type == DT_UNKNOWN) {
            char *full = join(path, next->d_name);
#ifdef _WIN32
            win_info info;
            is_folder = full && !win_stat(full, &info) && info.folder;
#else
            struct stat info;
            is_folder = full && !stat(full, &info) && S_ISDIR(info.st_mode);
#endif
            free(full);
        }
        entries[count] = (entry){strdup(next->d_name), is_folder};
        if (entries[count].name) ++count;
    }
    closedir(folder);
    if (count) qsort(entries, count, sizeof(*entries), in_order);
    uic_tree_clear(files->tree, item);
    for (size_t i = 0; i < count; ++i) {
        uic_tree_add(files->tree, item, entries[i].name, entries[i].folder);
        free(entries[i].name);
    }
    free(entries);
    free(path);
    return true;
}

bool explorer_set_root(explorer *files, const char *path)
{
    char *root = strdup(path);
    if (!root) return false;
    char *previous = files->root;
    files->root = root;
    uic_tree *tree = files->tree;
    files->tree = uic_tree_create();
    if (!files->tree || !read_folder(files, UIC_ITEM_NONE)) {
        uic_tree_destroy(files->tree);
        files->tree = tree;
        files->root = previous;
        free(root);
        return false;
    }
    uic_tree_destroy(tree);
    free(previous);
    return true;
}

void explorer_toggle(explorer *files, uic_item item)
{
    if (!uic_tree_is_container(files->tree, item)) return;
    const bool open = !uic_tree_is_open(files->tree, item);
    if (open) read_folder(files, item);
    uic_tree_set_open(files->tree, item, open);
}

static uic_item child_named(const explorer *files, uic_item item, const char *name, size_t length)
{
    for (uic_item child = uic_tree_first_child(files->tree, item); child;
         child = uic_tree_next_sibling(files->tree, child)) {
        const char *label = uic_tree_label(files->tree, child);
        if (strlen(label) == length && !memcmp(label, name, length)) return child;
    }
    return UIC_ITEM_NONE;
}

static uic_item walk(explorer *files, const char *path, bool open)
{
    if (!files->root) return UIC_ITEM_NONE;
    const size_t root = strlen(files->root);
    if (strncmp(path, files->root, root) || (path[root] != '/' && files->root[root - 1] != '/')) {
        return UIC_ITEM_NONE;
    }
    uic_item item = UIC_ITEM_NONE;
    for (const char *at = path + root; *at;) {
        while (*at == '/') ++at;
        const size_t length = strcspn(at, "/");
        if (!length) break;
        if (item && !uic_tree_is_open(files->tree, item)) {
            if (!open) return UIC_ITEM_NONE;
            explorer_toggle(files, item);
        }
        item = child_named(files, item, at, length);
        if (!item) break;
        at += length;
    }
    return item;
}

uic_item explorer_find(explorer *files, const char *path) { return walk(files, path, false); }
uic_item explorer_reveal(explorer *files, const char *path) { return walk(files, path, true); }

/* Collects the open folders below an item as paths. */
static void open_folders(const explorer *files, uic_item item, char ***paths, size_t *count)
{
    for (uic_item child = uic_tree_first_child(files->tree, item); child;
         child = uic_tree_next_sibling(files->tree, child)) {
        if (!uic_tree_is_open(files->tree, child)) continue;
        char **grown = realloc(*paths, (*count + 1) * sizeof(**paths));
        if (!grown) return;
        *paths = grown;
        (*paths)[(*count)++] = explorer_path(files, child);
        open_folders(files, child, paths, count);
    }
}

char **explorer_open_folders(const explorer *files, size_t *count)
{
    *count = 0;
    if (!files->root) return NULL;
    char **paths = malloc(sizeof(*paths));
    if (!paths) return NULL;
    paths[0] = strdup(files->root);
    if (!paths[0]) {
        free(paths);
        return NULL;
    }
    *count = 1;
    open_folders(files, UIC_ITEM_NONE, &paths, count);
    return paths;
}

void explorer_refresh(explorer *files)
{
    if (!files->root) return;
    char **paths = NULL;
    size_t count = 0;
    open_folders(files, UIC_ITEM_NONE, &paths, &count);
    if (read_folder(files, UIC_ITEM_NONE)) {
        for (size_t i = 0; i < count; ++i) { /* Parents come before children. */
            const uic_item item = paths[i] ? explorer_reveal(files, paths[i]) : UIC_ITEM_NONE;
            if (item && !uic_tree_is_open(files->tree, item)) explorer_toggle(files, item);
        }
    }
    for (size_t i = 0; i < count; ++i) free(paths[i]);
    free(paths);
}
