#ifndef LIBCOCOA_TEXT_EDITOR_H
#define LIBCOCOA_TEXT_EDITOR_H

#include "text_input.h"
#include "panels.h"
#include "color_well.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Main thread, macOS 10.14+. Creates an owned scroll view containing a
 * plain-text editor with native undo enabled. If supplied, editor receives
 * the borrowed NSTextView, or NULL on failure. */
libcocoa_ref libcocoa_text_editor_create(libcocoa_ref *editor);

/* Main thread. Perform one undo or redo in the editor's native history.
 * Returns false when the command is unavailable. */
bool libcocoa_text_editor_undo(libcocoa_ref editor);
bool libcocoa_text_editor_redo(libcocoa_ref editor);

/* Main thread, macOS 10.7+. Requests the find bar for an editor in a
 * window's scroll view. Returns false when the editor cannot host it. */
bool libcocoa_text_editor_show_find_bar(libcocoa_ref editor);

/* Main thread. Reads the primary selection in UTF-16 code units.
 * A zero length represents the insertion point. */
bool libcocoa_text_editor_selection(libcocoa_ref editor, libcocoa_text_range *selection);
/* Selects a UTF-16 range bounded by composed characters. An invalid range
 * leaves the selection unchanged. */
bool libcocoa_text_editor_select(libcocoa_ref editor, libcocoa_text_range selection);

/* Main thread. Submits a UTF-8 replacement for the primary selection
 * through AppKit's normal editing and undo path. An empty string deletes
 * the selection. The editor's delegate can still reject the edit. */
bool libcocoa_text_editor_replace_selection(libcocoa_ref editor, const char *replacement);

/* Main thread. Reads a UTF-8 file URL and submits its contents as an edit
 * replacing the entire buffer. Read and decoding errors leave it untouched. */
bool libcocoa_text_editor_import_utf8_file(libcocoa_ref editor, libcocoa_ref file_url);
/* Main thread. Writes the current buffer as UTF-8 to a local file URL,
 * requesting an atomic replacement. Returns false if writing fails. */
bool libcocoa_text_editor_save_utf8_file(libcocoa_ref editor, libcocoa_ref file_url);

/* Main thread, macOS 10.11+. Wraps at the scroll view's width or allows
 * long lines to scroll horizontally. Requires an enclosing scroll view. */
bool libcocoa_text_editor_set_line_wrap(libcocoa_ref editor, bool wrap);

/* Main thread. Controls whether the user can edit text. The selection
 * remains available in a read-only editor created by this library. */
bool libcocoa_text_editor_set_editable(libcocoa_ref editor, bool editable);
bool libcocoa_text_editor_editable(libcocoa_ref editor);

/* Main thread. Sets the symmetric horizontal and vertical padding in points
 * between the text container and the view. Requires finite, nonnegative extents. */
bool libcocoa_text_editor_set_text_inset(libcocoa_ref editor, double horizontal, double vertical);

/* Main thread, macOS 10.6+. Controls AppKit substitution for future typing.
 * Quotes and dashes can be enabled independently. */
bool libcocoa_text_editor_set_smart_punctuation(libcocoa_ref editor, bool quotes, bool dashes);

/* Main thread, macOS 10.6+. Enables AppKit spelling correction for future input
 * independently of continuous checking. */
bool libcocoa_text_editor_set_spelling_correction(libcocoa_ref editor, bool enabled);

/* Main thread. Checks spelling as the user types. Accepts a borrowed NSTextView and sets only
 * its live checking policy. */
bool libcocoa_text_editor_set_spell_checking(libcocoa_ref editor, bool enabled);

/* Main thread. Reads the plain-text editor's point size, or NaN if it has
 * no font. The setter retains the current font's traits and changes its size. */
double libcocoa_text_editor_font_size(libcocoa_ref editor);
bool libcocoa_text_editor_set_font_size(libcocoa_ref editor, double points);

/* Main thread. Selects a UTF-8 PostScript font name at the current point size.
 * NULL selects the user's fixed-pitch font. Failed lookup preserves the font. */
bool libcocoa_text_editor_set_font_name(libcocoa_ref editor, const char *name);

/* Main thread, macOS 10.7+. Sets the plain-text editor's foreground for existing
 * and newly typed text. Pass NULL for the system's semantic text color. */
bool libcocoa_text_editor_set_foreground_color(libcocoa_ref editor, const libcocoa_rgba *color);

/* Main thread, macOS 10.11+. Replaces the callback for committed selection
 * changes. Pass NULL to remove it. Keep context alive until removal or
 * editor destruction and until any active callback returns. */
bool libcocoa_text_editor_set_selection_callback(libcocoa_ref editor, libcocoa_callback callback, void *context);

/* Main thread, macOS 10.11+. Observes AppKit text-change notifications.
 * Independent of the selection callback, with the same lifetime rules. */
bool libcocoa_text_editor_set_change_callback(libcocoa_ref editor, libcocoa_callback callback, void *context);
/* Main thread. Returns an owned, immutable copy of the current string. */
libcocoa_ref libcocoa_text_editor_copy_text(libcocoa_ref editor);

/* Main thread, macOS 10.5+. Sets AppKit's grammar checking policy. Continuous spell checking is a separate setting. */
bool libcocoa_text_editor_set_grammar_checking(libcocoa_ref editor, bool enabled);

/* Main thread, macOS 10.6+. Controls automatic substitutions from the user's text replacements during typing. */
bool libcocoa_text_editor_set_text_replacement(libcocoa_ref editor, bool enabled);

/* Main thread. Controls AppKit's automatic adjustment of whitespace for editing commands. */
bool libcocoa_text_editor_set_smart_spacing(libcocoa_ref editor, bool enabled);

/* Main thread, macOS 10.12.2+. Controls AppKit's automatic text completion policy for the editor. */
bool libcocoa_text_editor_set_automatic_completion(libcocoa_ref editor, bool enabled);

/* Main thread. Sets an sRGB RGBA color for the insertion point.
 * Pass NULL to restore the system's semantic color. */
bool libcocoa_text_editor_set_caret_color(libcocoa_ref editor, const libcocoa_rgba *color);

/* Main thread. Sets an sRGB RGBA color for the editor background.
 * Pass NULL to restore the system's semantic color. */
bool libcocoa_text_editor_set_background_color(libcocoa_ref editor, const libcocoa_rgba *color);

typedef enum {
    LIBCOCOA_TEXT_EDITOR_ALIGN_LEFT,
    LIBCOCOA_TEXT_EDITOR_ALIGN_RIGHT,
    LIBCOCOA_TEXT_EDITOR_ALIGN_CENTER,
    LIBCOCOA_TEXT_EDITOR_ALIGN_JUSTIFIED,
    LIBCOCOA_TEXT_EDITOR_ALIGN_NATURAL,
} libcocoa_text_editor_alignment;

/* Main thread. Sets paragraph alignment for the whole plain-text editor. */
bool libcocoa_text_editor_set_alignment(libcocoa_ref editor, libcocoa_text_editor_alignment alignment);

/* Main thread. Scrolls a valid UTF-16 range into view without modifying
 * the selection. A zero length reveals the insertion point at that offset. */
bool libcocoa_text_editor_reveal_range(libcocoa_ref editor, libcocoa_text_range range);

/* Main thread. Returns an owned immutable copy of the primary selected
 * text. An empty selection returns an empty string. Release with libcocoa_release. */
libcocoa_ref libcocoa_text_editor_copy_selected_text(libcocoa_ref editor);

/* Main thread, macOS 10.7+. Controls incremental searching when the editor's find bar is in use. */
bool libcocoa_text_editor_set_incremental_search(libcocoa_ref editor, bool enabled);

#ifdef __cplusplus
}
#endif

#endif
