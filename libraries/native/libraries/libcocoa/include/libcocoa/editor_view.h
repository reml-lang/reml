#ifndef LIBCOCOA_EDITOR_VIEW_H
#define LIBCOCOA_EDITOR_VIEW_H

#include "text_input.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef enum {
    LIBCOCOA_EDIT_LEFT, LIBCOCOA_EDIT_RIGHT, LIBCOCOA_EDIT_EXTEND_LEFT, LIBCOCOA_EDIT_EXTEND_RIGHT,
    LIBCOCOA_EDIT_SELECT_ALL, LIBCOCOA_EDIT_CANCEL, LIBCOCOA_EDIT_NEWLINE, LIBCOCOA_EDIT_DELETE_BACKWARD
} libcocoa_edit_command;

typedef struct {
    double (*resize)(void *context, double width);
    void (*draw)(void *context, libcocoa_text_rect dirty);
    bool (*focus)(void *context, bool gained);
    void (*geometry_changed)(void *context);
    void (*click)(void *context, double x, double y, bool extend);
    void (*command)(void *context, libcocoa_edit_command command);
} libcocoa_editor_view_callbacks;

/* Main-thread functions. Supply every callback and a non-NULL context.
 * The returned scroll view is owned and retains its flipped document view.
 * The document view is borrowed. Invalidate it before freeing context. */
libcocoa_ref libcocoa_editor_scroll_create(double width, double height, const libcocoa_editor_view_callbacks *callbacks,
                                          void *context, libcocoa_ref *view);
/* The input client is held weakly. NULL removes it. */
void libcocoa_editor_view_input(libcocoa_ref view, libcocoa_ref input);
void libcocoa_editor_view_invalidate(libcocoa_ref view);
void libcocoa_editor_view_update(libcocoa_ref view, bool layout_changed);
void libcocoa_editor_view_layout(libcocoa_ref view);
bool libcocoa_editor_view_focused(libcocoa_ref view, bool require_key_window);
void libcocoa_editor_view_set_identifier(libcocoa_ref view, const char *identifier);
void libcocoa_editor_view_next_focus(libcocoa_ref view, libcocoa_ref next);
void libcocoa_editor_scroll_to(libcocoa_ref scroll, double x, double y);

/* Convert between the flipped document view and top-left root coordinates.
 * A rectangle outside the current visible area cannot be used for an IME candidate. */
bool libcocoa_editor_view_rect_in_root(libcocoa_ref view, libcocoa_ref root, libcocoa_text_rect local,
                                       libcocoa_text_rect *out);
bool libcocoa_editor_view_point_from_root(libcocoa_ref view, libcocoa_ref root, double x, double y,
                                          double *local_x, double *local_y);

/* Native undo owns context and calls dispose once, even if the undo action
 * is discarded. Invalidation prevents undo from calling the editor again. */
void libcocoa_editor_view_register_undo(libcocoa_ref view, void (*restore)(void *), void (*dispose)(void *), void *context);
bool libcocoa_editor_view_can_undo(libcocoa_ref view);
void libcocoa_editor_view_undo(libcocoa_ref view);

#ifdef __cplusplus
}
#endif

#endif
