#ifndef LIBCOCOA_ENTRY_H
#define LIBCOCOA_ENTRY_H

#include "panels.h"
#include "text_input.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Main thread. Copies the current text from an ordinary NSTextField, such
 * as one made by libcocoa_control_entry. Includes uncommitted edits from
 * that field's active editor. The returned string is owned. Invalid fields,
 * masked entries and search fields return NULL. */
libcocoa_ref libcocoa_entry_copy_text(libcocoa_ref field);
/* Main thread. Returns owned text from this entry's selection. A caret
 * or an inactive entry returns an owned empty string. Invalid fields
 * return NULL. */
libcocoa_ref libcocoa_entry_copy_selected_text(libcocoa_ref field);
/* Replaces the text with a copy of the given UTF-8 string. An empty string
 * clears the field. Invalid input leaves the previous text unchanged. */
bool libcocoa_entry_set_text(libcocoa_ref field, const char *text);
/* Reports AppKit edits to this field on the main thread. Direct C writes
 * don't notify. Keep context alive until clearing the registration or
 * destroying the field, and until any active callback returns. Pass NULL
 * to clear the callback, including from inside the callback. */
bool libcocoa_entry_set_change_callback(libcocoa_ref field, libcocoa_callback callback, void *context);
/* Registers the standard Return action for this entry. Losing focus merely
 * ends the edit. Keep context alive while registered and until any current
 * callback returns. Pass NULL to clear. */
bool libcocoa_entry_set_submit_callback(libcocoa_ref field, libcocoa_callback callback, void *context);
/* Changes whether the user can edit the text while keeping it selectable.
 * Switching to read-only ends a current edit and returns false if AppKit
 * refuses to end it. Programmatic writes remain available. */
bool libcocoa_entry_set_read_only(libcocoa_ref field, bool read_only);
/* macOS 10.10+. Copies a UTF-8 hint displayed when the field is empty.
 * Pass NULL to remove the hint. Leaves the current text in place. */
bool libcocoa_entry_set_placeholder(libcocoa_ref field, const char *placeholder);
/* Focuses a visible, enabled and selectable entry and selects all of its
 * text. Works in read-only mode. Returns false if AppKit cannot select it. */
bool libcocoa_entry_select_all(libcocoa_ref field);
/* Selects a UTF-16 range at composed-character boundaries, focusing the
 * field when needed. Zero length places the caret. An invalid range
 * leaves the current selection in place. */
bool libcocoa_entry_select_range(libcocoa_ref field, libcocoa_text_range range);
/* Submits UTF-8 text to the active editable field editor, replacing its
 * selection or inserting at the caret through the native edit path.
 * Empty text deletes the selection. Invalid text, including line breaks,
 * leaves the field untouched. AppKit may reject the edit. */
bool libcocoa_entry_replace_selection(libcocoa_ref field, const char *replacement);
/* A key the field's editor is about to act on, named as an AppKit selector such
 * as "insertNewline:", "cancelOperation:" or "insertTab:", with the
 * LIBCOCOA_MODIFIER_ bits of the current event. Keys an input method uses while
 * composing do not arrive. Return true to replace the standard behaviour. The
 * name is borrowed. */
typedef bool (*libcocoa_entry_command_callback)(void *context, const char *selector, unsigned modifiers);
/* Main thread. Uses the field's delegate, so returns false for a field that
 * already has another one. Keep context alive while registered. Pass NULL to
 * clear. */
bool libcocoa_entry_set_command_callback(libcocoa_ref field, libcocoa_entry_command_callback callback,
                                         void *context);
typedef enum {
    LIBCOCOA_ENTRY_ALIGN_LEFT,
    LIBCOCOA_ENTRY_ALIGN_RIGHT,
    LIBCOCOA_ENTRY_ALIGN_CENTER,
    LIBCOCOA_ENTRY_ALIGN_JUSTIFIED,
    LIBCOCOA_ENTRY_ALIGN_NATURAL
} libcocoa_entry_alignment;
/* Sets the text alignment. A change commits the current field edit first.
 * An invalid alignment or an edit that cannot end returns false. */
bool libcocoa_entry_set_alignment(libcocoa_ref field, libcocoa_entry_alignment alignment);

#ifdef __cplusplus
}
#endif

#endif
