#include "platform.h"

#include <libcocoa/appearance.h>
#include <libcocoa/interface.h>
#include <libcocoa/native.h>
#include <libcocoa/panels.h>
#include <libcocoa/pasteboard.h>
#include <libcocoa/preferences.h>
#include <libcocoa/watch.h>
#include <libcocoa/workspace.h>
#include <processbridge/processbridge.h>

#include <stdlib.h>
#include <string.h>

platform_timer *platform_after(double seconds, platform_callback callback, void *context)
{
    return (platform_timer *)libcocoa_watch_after(seconds, callback, context);
}

void platform_cancel(platform_timer *timer) { libcocoa_watch_cancel((libcocoa_watch *)timer); }

void platform_enqueue(platform_callback callback, void *context) { libcocoa_enqueue_main(callback, context); }

platform_watch *platform_watch_output(pb_process *process, int stream, platform_callback callback, void *context)
{
    return (platform_watch *)libcocoa_watch_readable(pb_descriptor(process, (pb_stream)stream), callback, context);
}

platform_watch *platform_watch_input(pb_process *process, platform_callback callback, void *context)
{
    return (platform_watch *)libcocoa_watch_writable(pb_input_descriptor(process), callback, context);
}

platform_watch *platform_watch_exit(pb_process *process, platform_callback callback, void *context)
{
    return (platform_watch *)libcocoa_watch_exit(pb_id(process), callback, context);
}

void platform_watch_cancel(platform_watch *watch) { libcocoa_watch_cancel((libcocoa_watch *)watch); }

bool platform_clipboard_write(const char *text)
{
    return libcocoa_pasteboard_write_text(libcocoa_pasteboard_general(), text);
}

char *platform_clipboard_read(void)
{
    libcocoa_ref string = libcocoa_pasteboard_read_text(libcocoa_pasteboard_general());
    const char *text = string ? libcocoa_string_utf8(string) : NULL;
    return text ? strdup(text) : NULL;
}

bool platform_reveal(const char *const *paths, size_t count)
{
    libcocoa_ref *urls = count ? malloc(count * sizeof(*urls)) : NULL;
    size_t used = 0;
    for (size_t i = 0; urls && i < count; ++i) {
        libcocoa_ref url = libcocoa_url_from_path(libcocoa_string_from_utf8(paths[i]));
        if (url) urls[used++] = url;
    }
    bool shown = false;
    if (used) {
        libcocoa_ref list = libcocoa_array_create(urls, used);
        if (list) shown = libcocoa_workspace_reveal_file_urls(list);
    }
    free(urls);
    return shown;
}

bool platform_trash(const char *path)
{
    return libcocoa_workspace_trash_file_url(libcocoa_url_from_path(libcocoa_string_from_utf8(path)));
}

char *platform_setting_get(const char *domain, const char *key)
{
    libcocoa_ref value = libcocoa_preferences_copy_string(domain, key);
    const char *text = value ? libcocoa_string_utf8(value) : NULL;
    char *copy = text ? strdup(text) : NULL;
    if (value) libcocoa_release(value);
    return copy;
}

bool platform_setting_set(const char *domain, const char *key, const char *value)
{
    return libcocoa_preferences_set_string(domain, key, value);
}

long platform_alert(const char *title, const char *detail, const char *const *buttons, size_t count)
{
    return libcocoa_alert_choose(title, detail, buttons, count);
}

bool platform_set_appearance(platform_appearance appearance)
{
    static const libcocoa_window_appearance appearances[] = {
        LIBCOCOA_APPEARANCE_SYSTEM, LIBCOCOA_APPEARANCE_LIGHT, LIBCOCOA_APPEARANCE_DARK};
    return libcocoa_application_set_appearance(appearances[appearance]);
}

bool platform_is_dark(void) { return libcocoa_application_is_dark(); }

bool platform_observe_appearance(void (*changed)(void *context, bool dark), void *context)
{
    return libcocoa_application_observe_appearance(changed, context);
}

static bool (*quit_handler)(void *context);

static libcocoa_termination_decision decide(void *context)
{
    return quit_handler(context) ? LIBCOCOA_TERMINATE_NOW : LIBCOCOA_TERMINATE_CANCEL;
}

void platform_set_quit_handler(bool (*may_quit)(void *context), void *context)
{
    quit_handler = may_quit;
    libcocoa_application_set_termination_callback(may_quit ? decide : NULL, context);
}

void platform_quit(void) { libcocoa_application_terminate(NULL); }

void platform_activate(void) { libcocoa_application_activate(); }
