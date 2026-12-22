#include "finder.h"

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef _WIN32
#include "platform_win32.h"
#else
#include <dirent.h>
#include <limits.h>
#include <sys/stat.h>
#endif

struct finder_files {
    char **paths;
    size_t count, capacity;
};

static bool add(finder_files *files, const char *path)
{
    if (files->count == files->capacity) {
        const size_t capacity = files->capacity ? files->capacity * 2 : 256;
        char **grown = realloc(files->paths, capacity * sizeof(*grown));
        if (!grown) return false;
        files->paths = grown;
        files->capacity = capacity;
    }
    char *copy = strdup(path);
    if (!copy) return false;
    files->paths[files->count++] = copy;
    return true;
}

/* Names carry their kind in the first byte, which does not take part. */
static int by_name(const void *a, const void *b) { return strcmp(*(char *const *)a + 1, *(char *const *)b + 1); }

static int by_plain(const void *a, const void *b) { return strcmp(*(char *const *)a, *(char *const *)b); }

typedef enum { KIND_OTHER, KIND_FILE, KIND_FOLDER } kind;

static kind kind_of(const char *path, const struct dirent *entry)
{
    if (entry->d_type == DT_REG) return KIND_FILE;
    if (entry->d_type == DT_DIR) return KIND_FOLDER;
#ifdef _WIN32
    /* Only links and junctions get here. One to a file counts as a file, and one to a folder as nothing. */
    win_info link;
    return !win_stat(path, &link) && !link.folder ? KIND_FILE : KIND_OTHER;
#else
    struct stat info;
    /* A link to a file counts as a file, and one to a folder as nothing. */
    if (entry->d_type == DT_LNK) return stat(path, &info) == 0 && S_ISREG(info.st_mode) ? KIND_FILE : KIND_OTHER;
    if (lstat(path, &info) != 0) return KIND_OTHER;
    return S_ISREG(info.st_mode) ? KIND_FILE : S_ISDIR(info.st_mode) ? KIND_FOLDER : KIND_OTHER;
#endif
}

/* Lists a folder and the folders in it, by name.
 * `path` holds the folder and has room for what follows; `relative` is the
 * length of the part below the root. Returns false only when out of memory. */
static bool walk(finder_files *files, char *path, size_t length, size_t relative, size_t limit, bool *truncated)
{
    DIR *dir = opendir(path);
    if (!dir) return true;
    char **names = NULL;
    size_t count = 0, capacity = 0;
    bool ok = true;
    for (const struct dirent *entry; ok && (entry = readdir(dir));) {
        if (entry->d_name[0] == '.') continue;
        if (count == capacity) {
            char **grown = realloc(names, (capacity ? capacity * 2 : 32) * sizeof(*grown));
            if (!grown) { ok = false; break; }
            names = grown;
            capacity = capacity ? capacity * 2 : 32;
        }
        const size_t size = strlen(entry->d_name);
        if (length + 1 + size + 1 >= PATH_MAX) continue;
        /* One byte of kind in front of the name, so that sorting is by name. */
        char *name = malloc(size + 3);
        if (!name) { ok = false; break; }
        path[length] = '/';
        memcpy(path + length + 1, entry->d_name, size + 1);
        name[0] = (char)kind_of(path, entry);
        memcpy(name + 1, entry->d_name, size + 1);
        if (name[0] == KIND_OTHER) free(name);
        else names[count++] = name;
    }
    closedir(dir);
    if (names) qsort(names, count, sizeof(*names), by_name);
    for (size_t i = 0; ok && i < count; ++i) {
        const char *name = names[i] + 1;
        const size_t size = strlen(name);
        path[length] = '/';
        memcpy(path + length + 1, name, size + 1);
        if (names[i][0] == KIND_FILE) {
            if (files->count >= limit) {
                *truncated = true;
            } else {
                ok = add(files, path + relative);
            }
        } else if (!*truncated) {
            ok = walk(files, path, length + 1 + size, relative, limit, truncated);
        }
        path[length] = '\0';
    }
    for (size_t i = 0; i < count; ++i) free(names[i]);
    free(names);
    return ok;
}

finder_files *finder_scan(const char *root, size_t limit, bool *truncated)
{
    bool ignored;
    if (!truncated) truncated = &ignored;
    *truncated = false;
#ifdef _WIN32
    win_info info;
    if (!root || win_stat(root, &info) != 0 || !info.folder) return NULL;
#else
    struct stat info;
    if (!root || stat(root, &info) != 0 || !S_ISDIR(info.st_mode)) return NULL;
#endif
    finder_files *files = calloc(1, sizeof(*files));
    if (!files) return NULL;
    char path[PATH_MAX];
    size_t length = strlen(root);
    if (length + 2 >= sizeof(path)) {
        free(files);
        return NULL;
    }
    memcpy(path, root, length + 1);
    while (length > 1 && path[length - 1] == '/') path[--length] = '\0';
    /* The relative part starts after the root and its slash. */
    if (!walk(files, path, length, length + 1, limit, truncated)) {
        finder_free(files);
        return NULL;
    }
    return files;
}

char **finder_top(const char *root, size_t *count)
{
    *count = 0;
    DIR *dir = opendir(root);
    if (!dir) return NULL;
    char **names = NULL;
    size_t size = 0, capacity = 0;
    char path[PATH_MAX];
    for (const struct dirent *entry; (entry = readdir(dir));) {
        if (entry->d_name[0] == '.' || strlen(root) + 1 + strlen(entry->d_name) >= sizeof(path)) continue;
        snprintf(path, sizeof(path), "%s/%s", root, entry->d_name);
        if (kind_of(path, entry) == KIND_OTHER) continue;
        if (size == capacity) {
            char **grown = realloc(names, (capacity ? capacity * 2 : 32) * sizeof(*grown));
            if (!grown) break;
            names = grown;
            capacity = capacity ? capacity * 2 : 32;
        }
        if (!(names[size] = strdup(entry->d_name))) break;
        ++size;
    }
    closedir(dir);
    qsort(names, size, sizeof(*names), by_plain);
    *count = size;
    return names ? names : calloc(1, sizeof(char *));
}

void finder_free_names(char **names, size_t count)
{
    for (size_t i = 0; names && i < count; ++i) free(names[i]);
    free(names);
}

void finder_free(finder_files *files)
{
    if (!files) return;
    for (size_t i = 0; i < files->count; ++i) free(files->paths[i]);
    free(files->paths);
    free(files);
}

size_t finder_count(const finder_files *files) { return files ? files->count : 0; }

const char *finder_path(const finder_files *files, size_t index)
{
    return files && index < files->count ? files->paths[index] : NULL;
}

static char lower(char c) { return c >= 'A' && c <= 'Z' ? (char)(c - 'A' + 'a') : c; }

static bool holds(const char *text, size_t length, const char *word, size_t size)
{
    if (!size) return true;
    for (size_t at = 0; at + size <= length; ++at) {
        size_t i = 0;
        while (i < size && lower(text[at + i]) == word[i]) ++i;
        if (i == size) return true;
    }
    return false;
}

typedef struct {
    uint64_t key;
    size_t index;
} ranked;

static int by_key(const void *a, const void *b)
{
    const ranked *x = a, *y = b;
    if (x->key != y->key) return x->key < y->key ? -1 : 1;
    return x->index < y->index ? -1 : x->index > y->index;
}

size_t finder_rank(const finder_files *files, const char *query, size_t *out, size_t capacity)
{
    if (!files) return 0;
    /* The words of the query, in lower case. */
    char words[16][64];
    size_t sizes[16], nwords = 0;
    for (const char *p = query ? query : ""; *p && nwords < 16;) {
        while (*p == ' ' || *p == '\t') ++p;
        size_t size = 0;
        while (p[size] && p[size] != ' ' && p[size] != '\t') ++size;
        if (!size) break;
        if (size >= sizeof(words[0])) size = sizeof(words[0]) - 1;
        for (size_t i = 0; i < size; ++i) words[nwords][i] = lower(p[i]);
        sizes[nwords++] = size;
        p += size;
        while (*p && *p != ' ' && *p != '\t') ++p;
    }
    ranked *hits = malloc((files->count ? files->count : 1) * sizeof(*hits));
    if (!hits) return 0;
    size_t found = 0;
    for (size_t i = 0; i < files->count; ++i) {
        const char *path = files->paths[i];
        const size_t length = strlen(path);
        const char *slash = strrchr(path, '/');
        const char *name = slash ? slash + 1 : path;
        const size_t name_length = length - (size_t)(name - path);
        bool all = true, in_name = true;
        for (size_t w = 0; all && w < nwords; ++w) {
            if (!holds(path, length, words[w], sizes[w])) all = false;
            else if (!holds(name, name_length, words[w], sizes[w])) in_name = false;
        }
        if (!all) continue;
        hits[found].key = (in_name ? 0 : (uint64_t)1 << 32) + length;
        hits[found].index = i;
        ++found;
    }
    qsort(hits, found, sizeof(*hits), by_key);
    for (size_t i = 0; i < found && i < capacity; ++i) out[i] = hits[i].index;
    free(hits);
    return found;
}

bool finder_parse_hit(const char *line, char *path, size_t path_size, size_t *number, const char **text)
{
    /* The path may hold colons, so the number is the first ":digits:" that follows one. */
    for (const char *colon = strchr(line, ':'); colon; colon = strchr(colon + 1, ':')) {
        const char *digits = colon + 1;
        size_t value = 0;
        const char *p = digits;
        while (*p >= '0' && *p <= '9' && value < SIZE_MAX / 20) value = value * 10 + (size_t)(*p++ - '0');
        if (p == digits || *p != ':') continue;
        const size_t size = (size_t)(colon - line);
        if (!size || size >= path_size) return false;
        memcpy(path, line, size);
        path[size] = '\0';
        *number = value;
        *text = p + 1;
        return true;
    }
    return false;
}
