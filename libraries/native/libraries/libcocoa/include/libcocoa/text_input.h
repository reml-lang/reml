#ifndef LIBCOCOA_TEXT_INPUT_H
#define LIBCOCOA_TEXT_INPUT_H

#include "native.h"
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define LIBCOCOA_TEXT_NOT_FOUND ((size_t)INTPTR_MAX)

typedef struct { size_t location, length; } libcocoa_text_range;
typedef struct { double x, y, width, height; } libcocoa_text_rect;

typedef struct {
    bool (*active)(void *context);
    bool (*has_mark)(void *context);
    libcocoa_text_range (*marked_range)(void *context);
    libcocoa_text_range (*selected_range)(void *context);
    void (*set_mark)(void *context, const char *bytes, size_t size,
                     libcocoa_text_range selection, libcocoa_text_range replacement);
    void (*insert)(void *context, const char *bytes, size_t size, libcocoa_text_range replacement);
    void (*unmark)(void *context);
    libcocoa_ref (*substring)(void *context, libcocoa_text_range proposed, libcocoa_text_range *actual);
    bool (*rect)(void *context, libcocoa_text_range requested, libcocoa_text_range *actual,
                 libcocoa_text_rect *rect);
    size_t (*index)(void *context, double logical_x, double logical_y);
} libcocoa_text_client;

bool libcocoa_view_contains(libcocoa_ref root, libcocoa_ref view);
/* The client holds root and view weakly. Detach invalidates its callbacks and
 * the input context before the caller releases its own context. byte spans are
 * borrowed while an input callback runs. Geometry is top-left logical points. */
libcocoa_ref libcocoa_text_input_create(libcocoa_ref client_class, libcocoa_ref root, libcocoa_ref view,
                                       const libcocoa_text_client *client, void *context);
void libcocoa_text_input_detach(libcocoa_ref input);
void libcocoa_text_input_discard(libcocoa_ref input);
void libcocoa_text_input_layout_changed(libcocoa_ref input);

/* The native text input protocol can also be invoked by a C host. Requests
 * pass through the same focus and lifetime checks as platform input. */
bool libcocoa_text_input_attached(libcocoa_ref input);
bool libcocoa_text_input_current(libcocoa_ref input);
bool libcocoa_text_input_has_mark(libcocoa_ref input);
libcocoa_text_range libcocoa_text_input_marked_range(libcocoa_ref input);
libcocoa_text_range libcocoa_text_input_selected_range(libcocoa_ref input);
void libcocoa_text_input_mark(libcocoa_ref input, libcocoa_ref string, bool attributed,
                              libcocoa_text_range selection, libcocoa_text_range replacement);
void libcocoa_text_input_insert(libcocoa_ref input, libcocoa_ref string, libcocoa_text_range replacement);
void libcocoa_text_input_unmark(libcocoa_ref input);
void libcocoa_text_input_cancel(libcocoa_ref input);
/* Selected text and keyboard source are owned references. */
libcocoa_ref libcocoa_text_input_copy_substring(libcocoa_ref input, libcocoa_text_range requested, libcocoa_text_range *actual);
libcocoa_ref libcocoa_text_input_copy_source(libcocoa_ref input);
/* Screen coordinates use the native bottom-left origin and logical points. */
libcocoa_text_rect libcocoa_text_input_screen_rect(libcocoa_ref input, libcocoa_text_range range, libcocoa_text_range *actual);
size_t libcocoa_text_input_screen_index(libcocoa_ref input, double x, double y);
long libcocoa_text_input_window_level(libcocoa_ref input);
/* A constructed key event is owned by the caller. */
libcocoa_ref libcocoa_key_down_event(libcocoa_ref window, const char *characters, uint16_t key_code);
/* A press or release, optionally marked as the system's repeat. */
libcocoa_ref libcocoa_key_event(libcocoa_ref window, const char *characters, uint16_t key_code, bool down,
                                bool repeat);
bool libcocoa_text_input_handle_event(libcocoa_ref input, libcocoa_ref event);

#ifdef __cplusplus
}
#endif

#endif
