#define _DARWIN_C_SOURCE
#include "session.h"

#include <yyjson.h>

#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#ifdef _WIN32
#include "platform_win32.h"
#include <windows.h>
#include <io.h>
#include <process.h>

/* The few system calls this file makes, over UTF-8 paths. The lock is held on a
 * file that other instances open too, and goes with the process like flock does. */
enum { LOCK_EX = 2, LOCK_NB = 4 };
#define O_CLOEXEC 0
#define F_OK 0
#define access(path, mode) stat_exists(path)
typedef long long ssize_t;
struct stat {
    time_t st_mtime;
    struct timespec st_mtimespec;
};

static int mkdir_utf8(const char *path)
{
    wchar_t *wide = win_wide(path);
    const bool made = wide && CreateDirectoryW(wide, NULL);
    const DWORD attributes = wide ? GetFileAttributesW(wide) : INVALID_FILE_ATTRIBUTES;
    free(wide);
    if (made) return 0;
    errno = attributes != INVALID_FILE_ATTRIBUTES && (attributes & FILE_ATTRIBUTE_DIRECTORY) ? EEXIST : EACCES;
    return -1;
}

static int unlink_utf8(const char *path)
{
    wchar_t *wide = win_wide(path);
    const bool done = wide && DeleteFileW(wide);
    free(wide);
    return done ? 0 : -1;
}

static int rmdir_utf8(const char *path)
{
    wchar_t *wide = win_wide(path);
    const bool done = wide && RemoveDirectoryW(wide);
    free(wide);
    return done ? 0 : -1;
}

static int rename_utf8(const char *from, const char *to)
{
    wchar_t *a = win_wide(from), *b = win_wide(to);
    const bool done = a && b && MoveFileExW(a, b, MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH);
    free(a);
    free(b);
    return done ? 0 : -1;
}

static int stat_utf8(const char *path, struct stat *out)
{
    wchar_t *wide = win_wide(path);
    WIN32_FILE_ATTRIBUTE_DATA data;
    const bool found = wide && GetFileAttributesExW(wide, GetFileExInfoStandard, &data);
    free(wide);
    if (!found) return -1;
    /* 100 ns steps from 1601 to seconds and nanoseconds from 1970. */
    const unsigned long long ticks = ((unsigned long long)data.ftLastWriteTime.dwHighDateTime << 32) |
                                     data.ftLastWriteTime.dwLowDateTime;
    const unsigned long long since = ticks - 116444736000000000ull;
    out->st_mtime = (time_t)(since / 10000000ull);
    out->st_mtimespec.tv_sec = out->st_mtime;
    out->st_mtimespec.tv_nsec = (long)(since % 10000000ull) * 100;
    return 0;
}

static int stat_exists(const char *path)
{
    struct stat info;
    return stat_utf8(path, &info);
}

static int open_utf8(const char *path, int flags)
{
    wchar_t *wide = win_wide(path);
    const DWORD access = (flags & O_WRONLY) ? GENERIC_WRITE : GENERIC_READ | GENERIC_WRITE;
    const HANDLE handle = wide ? CreateFileW(wide, access, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                                             NULL, (flags & O_TRUNC) ? CREATE_ALWAYS : OPEN_ALWAYS,
                                             FILE_ATTRIBUTE_NORMAL, NULL)
                               : INVALID_HANDLE_VALUE;
    free(wide);
    if (handle == INVALID_HANDLE_VALUE) return -1;
    const int descriptor = _open_osfhandle((intptr_t)handle, _O_BINARY);
    if (descriptor < 0) CloseHandle(handle);
    return descriptor;
}

static int flock_utf8(int descriptor, int how)
{
    OVERLAPPED at = {0};
    return LockFileEx((HANDLE)_get_osfhandle(descriptor),
                      LOCKFILE_EXCLUSIVE_LOCK | ((how & LOCK_NB) ? LOCKFILE_FAIL_IMMEDIATELY : 0), 0, 1, 0, &at)
        ? 0 : -1;
}

#define mkdir(path, mode) mkdir_utf8(path)
#define unlink(path) unlink_utf8(path)
#define rmdir(path) rmdir_utf8(path)
#define rename(from, to) rename_utf8(from, to)
#define stat(path, info) stat_utf8(path, info)
#define open(path, flags, mode) open_utf8(path, flags)
#define flock(descriptor, how) flock_utf8(descriptor, how)
#else
#include <dirent.h>
#include <sys/file.h>
#include <sys/stat.h>
#include <unistd.h>
#endif

/* <directory>/sessions/<name>/lock, session.json and <tab>-<version>.txt */

enum { FORMAT = 1, ORPHAN_LIMIT = 32, UNFINISHED_SECONDS = 60 };

static const char manifest_name[] = "session.json";

typedef struct {
    char path[PATH_MAX];
    int lock;
    bool failed;         /* Something in it could not be restored. */
    struct timespec written;
    yyjson_doc *manifest;
} orphan;

struct session {
    char root[PATH_MAX];     /* The folder holding the sessions. */
    char unrecovered[PATH_MAX];
    char own[PATH_MAX];
    int lock;
    uint64_t written;        /* The signature last written, zero for none. */
    uint64_t next_id;
    orphan adopted[ORPHAN_LIMIT];
    size_t adopted_count;
};

static bool join(char *out, const char *folder, const char *name)
{
    return snprintf(out, PATH_MAX, "%s/%s", folder, name) < PATH_MAX;
}

static bool make_folders(const char *path)
{
    char partial[PATH_MAX];
    if (snprintf(partial, sizeof(partial), "%s", path) >= PATH_MAX) return false;
    for (char *slash = strchr(partial + 1, '/');; slash = strchr(slash + 1, '/')) {
        if (slash) *slash = '\0';
        if (mkdir(partial, 0700) && errno != EEXIST) return false;
        if (!slash) return true;
        *slash = '/';
    }
}

/* The lock must not pass to child processes, which may outlive this one. */
static int lock_folder(const char *folder, int how)
{
    char path[PATH_MAX];
    if (!join(path, folder, "lock")) return -1;
    const int descriptor = open(path, O_CREAT | O_RDWR | O_CLOEXEC, 0600);
    if (descriptor >= 0 && flock(descriptor, how)) {
        close(descriptor);
        return -1;
    }
    return descriptor;
}

static void remove_folder(const char *folder)
{
    DIR *listing = opendir(folder);
    if (listing) {
        for (struct dirent *entry; (entry = readdir(listing));) {
            char path[PATH_MAX];
            if (strcmp(entry->d_name, ".") && strcmp(entry->d_name, "..") && join(path, folder, entry->d_name)) {
                unlink(path);
            }
        }
        closedir(listing);
    }
    rmdir(folder);
}

session *session_open(const char *directory)
{
    session *s = calloc(1, sizeof(*s));
    if (!s) return NULL;
    static unsigned opened;
    char name[96];
    snprintf(name, sizeof(name), "%lld-%ld-%u", (long long)time(NULL), (long)getpid(), opened++);
    s->lock = -1;
    if (!join(s->root, directory, "sessions") || !join(s->unrecovered, directory, "unrecovered") ||
        !make_folders(s->root) || !join(s->own, s->root, name) || (mkdir(s->own, 0700) && errno != EEXIST) ||
        (s->lock = lock_folder(s->own, LOCK_EX)) < 0) {
        session_close(s);
        return NULL;
    }
    s->next_id = 1;
    return s;
}

static void release_orphan(orphan *one)
{
    yyjson_doc_free(one->manifest);
    one->manifest = NULL;
    if (one->lock >= 0) close(one->lock);
    one->lock = -1;
}

void session_close(session *s)
{
    if (!s) return;
    for (size_t i = 0; i < s->adopted_count; ++i) release_orphan(&s->adopted[i]);
    if (!s->written && s->own[0]) remove_folder(s->own); /* Nothing was kept in it. */
    if (s->lock >= 0) close(s->lock);
#ifdef _WIN32
    if (!s->written && s->own[0]) rmdir(s->own); /* An open file keeps its folder. */
#endif
    free(s);
}

/* --- Writing --- */

static uint64_t mixed(uint64_t hash, const void *bytes, size_t size)
{
    for (size_t i = 0; i < size; ++i) hash = (hash ^ ((const unsigned char *)bytes)[i]) * 1099511628211u;
    return hash;
}

static uint64_t mixed_text(uint64_t hash, const char *text)
{
    return text ? mixed(hash, text, strlen(text) + 1) : mixed(hash, "\1", 1);
}

/* Whether a tab's text must be kept, and whether the tab is worth listing. */
static bool keeps_text(const tab *one, bool quitting)
{
    if (!editor_modified(one->ed) || (quitting && one->discard)) return false;
    return one->file.path || doc_length(editor_document(one->ed));
}

static bool listed(const tab *one, bool quitting)
{
    return one->file.path || keeps_text(one, quitting);
}

static uint64_t signature(const tabs *list, const tab *active, const char *folder, bool quitting)
{
    uint64_t hash = mixed_text(14695981039346656037u, folder);
    for (size_t i = 0; i < tabs_count(list); ++i) {
        const tab *one = tabs_at(list, i);
        if (!listed(one, quitting)) continue;
        const editor_view view = editor_get_view(one->ed);
        const bool kept = keeps_text(one, quitting);
        const uint64_t values[] = {
            one == active, kept, kept ? editor_document(one->ed)->committed_version : 0,
            view.anchor, view.cursor, (uint64_t)view.scroll, (uint64_t)view.scroll_x,
            one->file.device, one->file.inode, one->file.size, (uint64_t)one->file.seconds,
            (uint64_t)one->file.nanoseconds};
        hash = mixed(mixed_text(hash, one->file.path), values, sizeof(values));
    }
    return hash ? hash : 1;
}

bool session_stale(const session *s, const tabs *list, const tab *active, const char *folder)
{
    return signature(list, active, folder, false) != s->written;
}

/* Replaces a file so that it is either absent, the old one or complete. */
static bool publish(const char *path, const char *bytes, size_t size)
{
    char temporary[PATH_MAX];
    if (snprintf(temporary, sizeof(temporary), "%s.tmp", path) >= PATH_MAX) return false;
    const int descriptor = open(temporary, O_CREAT | O_TRUNC | O_WRONLY | O_CLOEXEC, 0600);
    if (descriptor < 0) return false;
    bool written = true;
    for (size_t done = 0; written && done < size;) {
        const ssize_t count = write(descriptor, bytes + done, size - done);
        if (count > 0) done += (size_t)count;
        else written = count < 0 && errno == EINTR;
    }
    written = !close(descriptor) && written && !rename(temporary, path);
    if (!written) unlink(temporary);
    return written;
}

/* Writes the unsaved text unless this version of it is there already. */
static bool keep_text(session *s, tab *one, char *name, size_t size)
{
    if (!one->backup_id) one->backup_id = s->next_id++;
    snprintf(name, size, "%llu-%llu.txt", (unsigned long long)one->backup_id,
             (unsigned long long)editor_document(one->ed)->committed_version);
    char path[PATH_MAX];
    struct stat info;
    if (!join(path, s->own, name)) return false;
    if (!stat(path, &info)) return true;
    size_t length;
    char *text = editor_copy_text(one->ed, &length);
    const bool written = text && publish(path, text, length);
    free(text);
    return written;
}

/* Removes the texts that the manifest no longer names. */
static void sweep(const session *s, yyjson_mut_val *entries)
{
    DIR *listing = opendir(s->own);
    if (!listing) return;
    for (struct dirent *entry; (entry = readdir(listing));) {
        const size_t length = strlen(entry->d_name);
        if (length < 4 || strcmp(entry->d_name + length - 4, ".txt")) continue;
        bool named = false;
        size_t index, count;
        yyjson_mut_val *one;
        yyjson_mut_arr_foreach(entries, index, count, one) {
            const char *backup = yyjson_mut_get_str(yyjson_mut_obj_get(one, "backup"));
            named = named || (backup && !strcmp(backup, entry->d_name));
        }
        char path[PATH_MAX];
        if (!named && join(path, s->own, entry->d_name)) unlink(path);
    }
    closedir(listing);
}

bool session_write(session *s, const tabs *list, const tab *active, const char *folder, bool quitting)
{
    const uint64_t current = signature(list, active, folder, quitting);
    if (current == s->written && !s->adopted_count) return true;
    yyjson_mut_doc *doc = yyjson_mut_doc_new(NULL);
    yyjson_mut_val *root = doc ? yyjson_mut_obj(doc) : NULL;
    yyjson_mut_val *entries = doc ? yyjson_mut_arr(doc) : NULL;
    bool complete = root && entries;
    if (complete) {
        yyjson_mut_doc_set_root(doc, root);
        yyjson_mut_obj_add_int(doc, root, "version", FORMAT);
        if (folder) yyjson_mut_obj_add_strcpy(doc, root, "folder", folder);
    }
    size_t used = 0;
    for (size_t i = 0; complete && i < tabs_count(list); ++i) {
        tab *one = tabs_at(list, i);
        if (!listed(one, quitting)) continue;
        yyjson_mut_val *entry = yyjson_mut_arr_add_obj(doc, entries);
        if (!entry) {
            complete = false;
            break;
        }
        if (one == active) yyjson_mut_obj_add_uint(doc, root, "active", used);
        ++used;
        if (one->file.path) yyjson_mut_obj_add_strcpy(doc, entry, "path", one->file.path);
        if (keeps_text(one, quitting)) {
            char name[64];
            complete = keep_text(s, one, name, sizeof(name)) &&
                       yyjson_mut_obj_add_strcpy(doc, entry, "backup", name);
        }
        const editor_view view = editor_get_view(one->ed);
        yyjson_mut_obj_add_uint(doc, entry, "anchor", view.anchor);
        yyjson_mut_obj_add_uint(doc, entry, "cursor", view.cursor);
        yyjson_mut_obj_add_real(doc, entry, "scroll", view.scroll);
        yyjson_mut_obj_add_real(doc, entry, "scroll_x", view.scroll_x);
        yyjson_mut_obj_add_bool(doc, entry, "bom", one->file.bom);
        yyjson_mut_obj_add_bool(doc, entry, "crlf", one->file.crlf);
        yyjson_mut_obj_add_uint(doc, entry, "device", one->file.device);
        yyjson_mut_obj_add_uint(doc, entry, "inode", one->file.inode);
        yyjson_mut_obj_add_uint(doc, entry, "size", one->file.size);
        yyjson_mut_obj_add_sint(doc, entry, "seconds", one->file.seconds);
        yyjson_mut_obj_add_sint(doc, entry, "nanoseconds", one->file.nanoseconds);
    }
    complete = complete && yyjson_mut_obj_add_val(doc, root, "tabs", entries);
    size_t length = 0;
    char *json = complete ? yyjson_mut_write(doc, 0, &length) : NULL;
    char path[PATH_MAX];
    const bool written = json && join(path, s->own, manifest_name) && publish(path, json, length);
    if (written) {
        s->written = current;
        sweep(s, entries);
        for (size_t i = 0; i < s->adopted_count; ++i) { /* Safely kept here now. */
            if (!s->adopted[i].failed) {
                remove_folder(s->adopted[i].path);
            } else if (make_folders(s->unrecovered)) {
                char to[PATH_MAX];
                const char *name = strrchr(s->adopted[i].path, '/');
#ifdef _WIN32
                /* A folder with an open file in it cannot be moved. */
                if (s->adopted[i].lock >= 0) close(s->adopted[i].lock);
                s->adopted[i].lock = -1;
#endif
                if (name && join(to, s->unrecovered, name + 1)) rename(s->adopted[i].path, to);
            }
            release_orphan(&s->adopted[i]);
        }
        s->adopted_count = 0;
    }
    free(json);
    yyjson_mut_doc_free(doc);
    return written;
}

/* --- Restoring --- */

static yyjson_doc *read_manifest(const char *path)
{
#ifdef _WIN32
    /* yyjson opens the file with the ANSI code page. */
    wchar_t *wide = win_wide(path);
    FILE *in = wide ? _wfopen(wide, L"rb") : NULL;
    free(wide);
    if (!in) return NULL;
    yyjson_doc *doc = NULL;
    fseek(in, 0, SEEK_END);
    const long size = ftell(in);
    char *bytes = size >= 0 ? malloc((size_t)size + 1) : NULL;
    rewind(in);
    if (bytes && fread(bytes, 1, (size_t)size, in) == (size_t)size) doc = yyjson_read(bytes, (size_t)size, 0);
    free(bytes);
    fclose(in);
    return doc;
#else
    return yyjson_read_file(path, 0, NULL, NULL);
#endif
}

/* Locks and reads what ended instances left, oldest first. */
static void adopt(session *s)
{
    DIR *listing = opendir(s->root);
    if (!listing) return;
    const char *own = strrchr(s->own, '/') + 1;
    for (struct dirent *entry; (entry = readdir(listing)) && s->adopted_count < ORPHAN_LIMIT;) {
        orphan one = {.lock = -1};
        if (entry->d_name[0] == '.' || !strcmp(entry->d_name, own) ||
            !join(one.path, s->root, entry->d_name)) continue;
        one.lock = lock_folder(one.path, LOCK_EX | LOCK_NB);
        if (one.lock < 0) continue; /* Still running. */
        char path[PATH_MAX];
        struct stat info;
        if (!join(path, one.path, manifest_name) || stat(path, &info)) {
            /* An instance that has only just started, or one that ended before
             * writing anything. */
            if (!stat(one.path, &info) && time(NULL) - info.st_mtime > UNFINISHED_SECONDS) remove_folder(one.path);
            close(one.lock);
            continue;
        }
        one.written = info.st_mtimespec;
        one.manifest = read_manifest(path);
        yyjson_val *root = one.manifest ? yyjson_doc_get_root(one.manifest) : NULL;
        one.failed = yyjson_get_int(yyjson_obj_get(root, "version")) != FORMAT ||
                     !yyjson_is_arr(yyjson_obj_get(root, "tabs"));
        size_t at = s->adopted_count++;
        while (at && (s->adopted[at - 1].written.tv_sec > one.written.tv_sec ||
                      (s->adopted[at - 1].written.tv_sec == one.written.tv_sec &&
                       s->adopted[at - 1].written.tv_nsec > one.written.tv_nsec))) {
            s->adopted[at] = s->adopted[at - 1];
            --at;
        }
        s->adopted[at] = one;
    }
    closedir(listing);
}

static char *read_text(const char *path, size_t *length)
{
    ide_file file = {0};
    char *text = NULL;
    /* Kept texts are UTF-8 with '\n' breaks, which loading leaves as they are,
     * except for a byte order mark that was part of the text. */
    if (file_load(&file, path, &text, length) != FILE_OK) return NULL;
    file_close(&file);
    return text;
}

/* Fills an empty tab. Unsaved text becomes one undo step from what is on disk,
 * and saving still asks when the file changed in the meantime. */
static bool fill(tab *target, yyjson_val *entry, const char *path, const char *backup, size_t backup_length)
{
    const ide_file recorded = {
        .bom = yyjson_get_bool(yyjson_obj_get(entry, "bom")),
        .crlf = yyjson_get_bool(yyjson_obj_get(entry, "crlf")),
        .device = yyjson_get_uint(yyjson_obj_get(entry, "device")),
        .inode = yyjson_get_uint(yyjson_obj_get(entry, "inode")),
        .size = yyjson_get_uint(yyjson_obj_get(entry, "size")),
        .seconds = yyjson_get_sint(yyjson_obj_get(entry, "seconds")),
        .nanoseconds = yyjson_get_sint(yyjson_obj_get(entry, "nanoseconds"))};
    ide_file file = {0};
    char *text = NULL;
    size_t length = 0;
    const file_status status = path ? file_load(&file, path, &text, &length) : FILE_OK;
    bool filled = !path || status == FILE_OK ? editor_load(target->ed, text ? text : "", length) : backup != NULL;
    free(text);
    if (filled && backup) filled = editor_replace_text(target->ed, backup, backup_length);
    if (!filled) {
        file_close(&file);
        return false;
    }
    if (path && status != FILE_OK) { /* Gone or unreadable: only the kept text. */
        file = recorded;
        file.path = strdup(path);
        if (!file.path) return false;
        editor_mark_unsaved(target->ed);
        target->notice = access(path, F_OK) ? DISK_REMOVED : DISK_UNREADABLE;
    } else if (path && backup && editor_modified(target->ed) &&
               (file.size != recorded.size || file.seconds != recorded.seconds ||
                file.nanoseconds != recorded.nanoseconds || file.inode != recorded.inode)) {
        file.device = recorded.device;
        file.inode = recorded.inode;
        file.size = recorded.size;
        file.seconds = recorded.seconds;
        file.nanoseconds = recorded.nanoseconds;
        target->notice = DISK_CONFLICT;
    }
    file_close(&target->file);
    target->file = file;
    const editor_view view = {
        .anchor = (size_t)yyjson_get_uint(yyjson_obj_get(entry, "anchor")),
        .cursor = (size_t)yyjson_get_uint(yyjson_obj_get(entry, "cursor")),
        .scroll = yyjson_get_num(yyjson_obj_get(entry, "scroll")),
        .scroll_x = yyjson_get_num(yyjson_obj_get(entry, "scroll_x"))};
    editor_set_view(target->ed, view);
    return true;
}

/* The file list names folders with a slash at the end, other callers without. */
static bool same_folder(const char *a, const char *b)
{
    size_t m = strlen(a), n = strlen(b);
    while (m > 1 && a[m - 1] == '/') --m;
    while (n > 1 && b[n - 1] == '/') --n;
    return m == n && !memcmp(a, b, m);
}

size_t session_restore(session *s, tabs *list, tab *(*add)(void *context), void *context,
                       const char *asked_folder, char **folder)
{
    *folder = NULL;
    adopt(s);
    size_t latest = s->adopted_count;
    for (size_t i = 0; i < s->adopted_count; ++i) {
        if (!s->adopted[i].failed) latest = i;
    }
    bool everything = false;
    if (latest < s->adopted_count) {
        yyjson_val *root = yyjson_doc_get_root(s->adopted[latest].manifest);
        const char *remembered = yyjson_get_str(yyjson_obj_get(root, "folder"));
        everything = !asked_folder || (remembered && same_folder(remembered, asked_folder));
        if (everything && remembered) *folder = strdup(remembered);
    }
    size_t made = 0;
    tab *active = NULL;
    for (size_t i = 0; i < s->adopted_count; ++i) {
        orphan *from = &s->adopted[i];
        if (from->failed) continue;
        yyjson_val *root = yyjson_doc_get_root(from->manifest);
        yyjson_val *entries = yyjson_obj_get(root, "tabs"), *chosen = yyjson_obj_get(root, "active");
        size_t index, count;
        yyjson_val *entry;
        yyjson_arr_foreach(entries, index, count, entry) {
            const char *path = yyjson_get_str(yyjson_obj_get(entry, "path"));
            const char *name = yyjson_get_str(yyjson_obj_get(entry, "backup"));
            const bool wanted = everything && i == latest;
            if (!name && !wanted) continue;
            char *backup = NULL;
            size_t length = 0;
            if (name) {
                char file[PATH_MAX];
                backup = !strchr(name, '/') && join(file, from->path, name) ? read_text(file, &length) : NULL;
                if (!backup) {
                    from->failed = true;
                    continue;
                }
            }
            /* A path already open keeps its tab. Other unsaved text of it
             * returns untitled rather than being dropped. */
            const bool taken = path && tabs_find(list, path);
            if (taken && !name) continue;
            struct stat info;
            if (!name && (!path || stat(path, &info))) continue; /* Nothing left to show. */
            tab *target = add(context);
            if (target && fill(target, entry, taken ? NULL : path, backup, length)) {
                tabs_activate(list, target); /* The next one follows it. */
                ++made;
                if (i == latest && yyjson_is_uint(chosen) && yyjson_get_uint(chosen) == index) active = target;
            } else {
                if (target) tabs_close(list, target);
                /* A file without unsaved text may have become unreadable. */
                if (name) from->failed = true;
            }
            free(backup);
        }
    }
    if (active) tabs_activate(list, active);
    return made;
}
