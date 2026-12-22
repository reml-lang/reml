#ifndef IDE_PLATFORM_H
#define IDE_PLATFORM_H

/* What the application asks of the operating system. The implementations are in
 * platform/macos.c and platform/win32.c. Everything is called on the UI thread,
 * and every path and string is UTF-8. */

#include <stdbool.h>
#include <stddef.h>

typedef void (*platform_callback)(void *context);

/* A timer is created by platform_after, runs once, and is freed by
 * platform_cancel, which is also called after it ran. It may be called from the
 * callback, and with NULL. No callback runs after it. */
typedef struct platform_timer platform_timer;
platform_timer *platform_after(double seconds, platform_callback callback, void *context);
void platform_cancel(platform_timer *timer);

/* Runs the callback once from the event loop, after the current event. */
void platform_enqueue(platform_callback callback, void *context);

/* Watches a child process of processbridge from the event loop. The callbacks
 * run while there is something to do, and again until the watch is cancelled:
 * output can be read (stream is PB_STDOUT or PB_STDERR), input can take data, or
 * the process has exited. A callback may cancel any watch, its own included.
 * platform_watch_cancel accepts NULL and is called to release a watch. Where the
 * system cannot wait on a pipe, the watches ask again every few milliseconds, so
 * a callback must be harmless when nothing is ready. */
typedef struct platform_watch platform_watch;
typedef struct pb_process pb_process;
platform_watch *platform_watch_output(pb_process *process, int stream, platform_callback callback, void *context);
platform_watch *platform_watch_input(pb_process *process, platform_callback callback, void *context);
platform_watch *platform_watch_exit(pb_process *process, platform_callback callback, void *context);
void platform_watch_cancel(platform_watch *watch);

/* The clipboard as plain text. platform_clipboard_read returns a copy to free, or NULL. */
bool platform_clipboard_write(const char *text);
char *platform_clipboard_read(void);

/* Shows the files in the system's file manager, and moves a file to the trash. */
bool platform_reveal(const char *const *paths, size_t count);
bool platform_trash(const char *path);

/* Settings kept for the user between runs, as strings. platform_setting_get
 * returns a copy to free, or NULL when nothing is stored. `domain` names the
 * application's settings. */
char *platform_setting_get(const char *domain, const char *key);
bool platform_setting_set(const char *domain, const char *key, const char *value);

/* A question with up to three buttons. Returns the index of the one pressed, or
 * -1. The first button is the default. It waits for the answer. */
long platform_alert(const char *title, const char *detail, const char *const *buttons, size_t count);


/* The look of the application. The order matches the setting's. platform_is_dark
 * says whether it is drawn dark now: by the choice, or by the system's when that
 * is SYSTEM. The observer, one at a time (NULL removes it), is called when
 * that changes, whether by the system or by platform_set_appearance. */
typedef enum { PLATFORM_APPEARANCE_SYSTEM, PLATFORM_APPEARANCE_LIGHT, PLATFORM_APPEARANCE_DARK } platform_appearance;
bool platform_set_appearance(platform_appearance appearance);
bool platform_is_dark(void);
bool platform_observe_appearance(void (*changed)(void *context, bool dark), void *context);

/* Quitting. platform_quit asks the handler first, and ends the event loop only if
 * it returns true. The handler also does what must happen before the end. */
void platform_set_quit_handler(bool (*may_quit)(void *context), void *context);
void platform_quit(void);
/* Brings the application to the front where the system lets it. */
void platform_activate(void);

/* Writes premultiplied RGBA8, top row first, as a PNG file. */
bool platform_write_png(const unsigned char *rgba, int width, int height, size_t stride, const char *path);

#endif
