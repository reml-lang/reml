#ifndef LIBCOCOA_WINDOWS_H
#define LIBCOCOA_WINDOWS_H

#include "native.h"
#include "color_well.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef enum {
    LIBCOCOA_WINDOW_STANDARD,
    LIBCOCOA_WINDOW_PALETTE,
    LIBCOCOA_WINDOW_BORDERLESS_PALETTE
} libcocoa_window_kind;

typedef enum {
    LIBCOCOA_WINDOW_METRICS,
    LIBCOCOA_WINDOW_FOCUS_GAINED,
    LIBCOCOA_WINDOW_FOCUS_LOST,
    LIBCOCOA_WINDOW_MINIMIZED,
    LIBCOCOA_WINDOW_RESTORED,
    LIBCOCOA_WINDOW_WILL_CLOSE
} libcocoa_window_event;

typedef struct {
    double width, height, pixel_width, pixel_height, scale;
} libcocoa_window_metrics;

typedef void (*libcocoa_window_callback)(void *context, libcocoa_window_event event);
typedef bool (*libcocoa_close_request)(void *context);

/* Main-thread functions. The caller owns created windows and clears a
 * delegate or observers before releasing their callback context. */
bool libcocoa_application_initialize(void);
bool libcocoa_application_ready(void);
libcocoa_ref libcocoa_window_create(libcocoa_window_kind kind, double width, double height, const char *title);
libcocoa_ref libcocoa_window_delegate(libcocoa_ref window, libcocoa_close_request close_request,
                                     libcocoa_window_callback callback, void *context);
void libcocoa_window_clear_delegate(libcocoa_ref window, libcocoa_ref delegate);
libcocoa_ref libcocoa_window_observe(libcocoa_ref window, libcocoa_window_callback callback, void *context);
void libcocoa_window_unobserve(libcocoa_ref observers);
bool libcocoa_window_minimized(libcocoa_ref window);
/* Requests miniaturization or restoration. Observe the window event for completion. */
void libcocoa_window_set_minimized(libcocoa_ref window, bool minimized);
/* Reads AppKit's standard zoom state. Invalid windows return false. */
bool libcocoa_window_zoomed(libcocoa_ref window);
/* Switches a visible, resizable window between its standard and user frames.
 * Returns whether the requested state was reached. Full-screen and minimized
 * windows and windows with an attached sheet are ineligible. */
bool libcocoa_window_set_zoomed(libcocoa_ref window, bool zoomed);
bool libcocoa_window_visible(libcocoa_ref window);
bool libcocoa_window_is_key(libcocoa_ref window);
bool libcocoa_window_attachable(libcocoa_ref window);
void libcocoa_window_set_opacity(libcocoa_ref window, double opacity);
void libcocoa_window_present(libcocoa_ref window, libcocoa_ref parent, bool shown);
void libcocoa_window_detach(libcocoa_ref window);
/* Requests a close via the same delegate path as the window's close button. */
void libcocoa_window_request_close(libcocoa_ref window);
void libcocoa_window_close(libcocoa_ref window);
void libcocoa_window_focus(libcocoa_ref window);
/* Sets the first responder when a window first opens. Attach the view to
 * the window before registering it. NULL clears the preference. */
bool libcocoa_window_set_initial_focus(libcocoa_ref window, libcocoa_ref view);
/* Makes an attached NSButton the window's default Return action.
 * Pass NULL to remove the default action. */
bool libcocoa_window_set_default_button(libcocoa_ref window, libcocoa_ref button);
/* Copies a UTF-8 window title. Invalid input leaves the title unchanged. */
bool libcocoa_window_set_title(libcocoa_ref window, const char *title);
/* Enables or disables the shadow drawn around the window. */
bool libcocoa_window_set_shadow(libcocoa_ref window, bool has_shadow);
/* Copies an sRGB background color (macOS 10.7+). Components must be
 * finite and in [0, 1]. Pass NULL to restore AppKit's default background. */
bool libcocoa_window_set_background_color(libcocoa_ref window, const libcocoa_rgba *color);
/* Shows or hides the title without changing its text (macOS 10.10+). */
bool libcocoa_window_set_title_visible(libcocoa_ref window, bool visible);
/* Sets the content size increments in points for live user resizing.
 * Use finite positive values. Pass 1 and 1 for AppKit's default increments. */
bool libcocoa_window_set_content_resize_increments(libcocoa_ref window, double width, double height);
void libcocoa_window_offset(libcocoa_ref window, double x, double y);
long libcocoa_window_set_floating_level(libcocoa_ref window, long offset);
void libcocoa_window_size(libcocoa_ref window, double width, double height);
/* Sets the maximum content dimensions for interactive resizing. Each
 * dimension must be finite and at least the current minimum. Pass zero on
 * either axis to restore AppKit's default maximum for that axis. */
bool libcocoa_window_set_content_maximum(libcocoa_ref window, double width, double height);
/* Resizes the content, clamping each requested positive, finite dimension
 * to its current minimum and maximum. Invalid limits or input return false. */
bool libcocoa_window_size_within_limits(libcocoa_ref window, double width, double height);
/* Constrains user resizing to the given content width-to-height ratio.
 * Use finite positive dimensions, or two zeros to clear the constraint.
 * Invalid input leaves the current constraint unchanged. */
bool libcocoa_window_set_content_aspect_ratio(libcocoa_ref window, double width, double height);
/* Main thread. Restores the stored frame and enables automatic frame saving
 * under a unique UTF-8 name in this app's preferences. Call after applying
 * initial positioning. NULL or an empty name disables automatic saving.
 * Returns false for an invalid window, invalid UTF-8 or a name in use. */
bool libcocoa_window_set_frame_autosave_name(libcocoa_ref window, const char *name);
/* Main thread, macOS 10.5+. Associates the window's document icon and path
 * menu with a file NSURL retained by AppKit. NULL clears the association.
 * Invalid input returns false without changing the association. */
bool libcocoa_window_set_represented_file(libcocoa_ref window, libcocoa_ref file_url);
/* Main thread. Reads or updates AppKit's unsaved-document indication.
 * The setter returns false for an invalid window. */
bool libcocoa_window_document_edited(libcocoa_ref window);
bool libcocoa_window_set_document_edited(libcocoa_ref window, bool edited);
typedef enum {
    LIBCOCOA_APPEARANCE_SYSTEM,
    LIBCOCOA_APPEARANCE_LIGHT,
    LIBCOCOA_APPEARANCE_DARK,
} libcocoa_window_appearance;

/* Main thread, macOS 10.9+ for system and light, 10.14+ for dark.
 * System clears the override so the window inherits its appearance.
 * An unavailable mode leaves the current appearance in place. */
bool libcocoa_window_set_appearance(libcocoa_ref window, libcocoa_window_appearance appearance);
/* Main thread, macOS 11+. Copies a UTF-8 title-bar subtitle. NULL or an
 * empty string clears it. Invalid input leaves the subtitle unchanged. */
bool libcocoa_window_set_subtitle(libcocoa_ref window, const char *subtitle);
void libcocoa_window_content_origin(libcocoa_ref window, double x, double y);
libcocoa_window_metrics libcocoa_window_get_metrics(libcocoa_ref window);
/* Main thread. Draws invalidated views now and commits the pending layer
 * transaction. The display server still composites on its own schedule.
 * Returns false for an invalid window. */
bool libcocoa_window_flush_display(libcocoa_ref window);
/* Main thread. Dispatches an NSEvent through the window, as AppKit does for
 * queued input. Intended for tests that construct their own events. */
bool libcocoa_window_send_event(libcocoa_ref window, libcocoa_ref event);
/* A left button press or release at a point in logical content units from
 * the top left. The caller owns the event. */
libcocoa_ref libcocoa_mouse_button_event(libcocoa_ref window, double x, double y, bool down);
/* The parent window and content view are borrowed. */
libcocoa_ref libcocoa_window_parent(libcocoa_ref window);
libcocoa_ref libcocoa_window_content(libcocoa_ref window);

/* Main thread. Lets the user drag a movable window by its background. */
bool libcocoa_window_set_movable_by_background(libcocoa_ref window, bool movable);

/* Main thread, macOS 10.6+. Enables or disables user dragging via the
 * title bar or background. Programmatic movement is still possible. */
bool libcocoa_window_set_movable(libcocoa_ref window, bool movable);

typedef enum {
    LIBCOCOA_TITLEBAR_SEPARATOR_AUTOMATIC,
    LIBCOCOA_TITLEBAR_SEPARATOR_NONE,
    LIBCOCOA_TITLEBAR_SEPARATOR_LINE,
    LIBCOCOA_TITLEBAR_SEPARATOR_SHADOW,
} libcocoa_titlebar_separator;

/* Main thread, macOS 11+. Sets the transition between the title bar and content. */
bool libcocoa_window_set_titlebar_separator(libcocoa_ref window, libcocoa_titlebar_separator separator);

/* Main thread, macOS 10.10+. Lets content or window color show through
 * the title bar. This leaves the window style mask and controls in place. */
bool libcocoa_window_set_titlebar_transparent(libcocoa_ref window, bool transparent);

/* Main thread, macOS 10.10+. Extends a titled window's content view
 * under the title bar. Keep interactive items outside the title bar area. */
bool libcocoa_window_set_full_size_content(libcocoa_ref window, bool full_size);

#ifdef __cplusplus
}
#endif

#endif
