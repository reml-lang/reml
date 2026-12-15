#ifndef LIBCOCOA_PANELS_H
#define LIBCOCOA_PANELS_H

#include "native.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef void (*libcocoa_callback)(void *context);
typedef void (*libcocoa_panel_callback)(void *context, long response);

enum {
    LIBCOCOA_PANEL_CANCEL = 0,
    LIBCOCOA_PANEL_ACCEPT = 1
};

/* Weak handles and close subscriptions are owned. A successful lock returns
 * an owned native reference, or NULL. All window and panel calls use the UI thread. */
libcocoa_ref libcocoa_weak_create(libcocoa_ref object);
libcocoa_ref libcocoa_weak_lock(libcocoa_ref weak);
libcocoa_ref libcocoa_window_observe_close(libcocoa_ref window, libcocoa_callback callback, void *context);
void libcocoa_window_remove_observer(libcocoa_ref observer);
bool libcocoa_window_is_visible_parent(libcocoa_ref window);
bool libcocoa_window_has_sheet(libcocoa_ref window);
void *libcocoa_associated_context(libcocoa_ref object, const void *key);
void libcocoa_set_associated_context(libcocoa_ref object, const void *key, void *context);
void libcocoa_enqueue_main(libcocoa_callback callback, void *context);

/* Runs an application modal alert and returns the index of the pressed button,
 * or -1 for invalid input. The first button is the default. At most three. */
long libcocoa_alert_choose(const char *message, const char *detail,
                           const char *const *buttons, size_t count);

/* Release returned types, directory URLs, panels and URL lists with libcocoa_release.
 * The native path is borrowed from its URL. */
libcocoa_ref libcocoa_file_types(const char *const *extensions, size_t count);
libcocoa_ref libcocoa_directory_url(libcocoa_ref path);
const char *libcocoa_url_native_path(libcocoa_ref url);
libcocoa_ref libcocoa_file_panel(bool open, bool multiple);
/* Makes an open panel choose directories instead of files. */
void libcocoa_file_panel_choose_directories(libcocoa_ref panel);
typedef enum {
    LIBCOCOA_OPEN_PANEL_FILES,
    LIBCOCOA_OPEN_PANEL_DIRECTORIES,
    LIBCOCOA_OPEN_PANEL_FILES_AND_DIRECTORIES
} libcocoa_open_panel_selection;
/* Configures what an NSOpenPanel can select. Set before presentation on
 * the main thread. Results use libcocoa_file_panel_urls(panel, true). */
bool libcocoa_file_panel_set_open_selection(libcocoa_ref panel, libcocoa_open_panel_selection selection);
/* Sets the initial visibility of hidden entries in an open or save
 * panel before presentation (macOS 10.6+). Uses the main thread. */
bool libcocoa_file_panel_set_shows_hidden_files(libcocoa_ref panel, bool shows_hidden_files);
void libcocoa_file_panel_configure(libcocoa_ref panel, libcocoa_ref title, libcocoa_ref directory,
                                   libcocoa_ref filename, libcocoa_ref types);
libcocoa_ref libcocoa_file_panel_urls(libcocoa_ref panel, bool open);
void libcocoa_file_panel_cancel(libcocoa_ref panel);

/* On success the native block owns the context until it is released and calls
 * dispose exactly once, even if AppKit does not deliver a response. */
bool libcocoa_file_panel_begin(libcocoa_ref panel, libcocoa_ref parent,
                               libcocoa_panel_callback callback, libcocoa_callback dispose,
                               void *context);

#ifdef __cplusplus
}
#endif

#endif
