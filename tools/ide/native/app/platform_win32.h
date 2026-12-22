#ifndef IDE_PLATFORM_WIN32_H
#define IDE_PLATFORM_WIN32_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/* What the Windows side of the file modules shares. Paths inside the
 * application are UTF-8 and use '/' as the separator. */

/* PATH_MAX is a POSIX name. This is the size of the path buffers, in bytes. */
enum { PATH_MAX = 4096 };

/* A UTF-8 path as UTF-16, or NULL with errno set. The caller frees it. */
wchar_t *win_wide(const char *path);
/* UTF-16 as UTF-8 with '/' separators and without the "\\?\" prefix, or NULL. */
char *win_utf8(const wchar_t *path);
/* The errno value closest to a GetLastError() value. */
int win_errno(unsigned long error);

/* Which file a path names, following links. */
typedef struct {
    uint64_t device, inode, size;
    int64_t seconds, nanoseconds; /* Last write, since 1601. */
    bool folder, read_only;
} win_info;

/* 0, or an errno value. */
int win_stat(const char *path, win_info *out);

/* The resolved path of an existing file, with '/' separators. False when it names nothing. */
bool win_resolve(const char *path, char out[PATH_MAX]);

/* The part of <dirent.h> the application uses. Names are UTF-8. A link or
 * junction is reported as DT_UNKNOWN, so callers ask win_stat about it. */
typedef struct win_dir DIR;
struct dirent {
    char d_name[1024];
    unsigned char d_type;
};
enum { DT_UNKNOWN = 0, DT_DIR = 4, DT_REG = 8, DT_LNK = 10 };
DIR *opendir(const char *path);
struct dirent *readdir(DIR *dir);
int closedir(DIR *dir);

/* The event loop's side of platform.h. platform_wait_ms is how long to wait for
 * the next timer or queued call, in milliseconds: 0 when one is due, -1 when
 * there is none. platform_run_due runs what is due and returns how many ran. */
int platform_wait_ms(void);
size_t platform_run_due(void);

/* Call when the system's settings changed (WM_SETTINGCHANGE), so that an
 * appearance observer hears of a change of the system's light or dark. */
void platform_system_theme_changed(void);

#define strcasecmp _stricmp
#define strncasecmp _strnicmp

#endif
