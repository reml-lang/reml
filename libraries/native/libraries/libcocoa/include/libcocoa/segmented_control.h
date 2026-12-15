#ifndef LIBCOCOA_SEGMENTED_CONTROL_H
#define LIBCOCOA_SEGMENTED_CONTROL_H

#include "panels.h"
#include "color_well.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Main thread, macOS 10.12+. Creates an owned single-selection control
 * with copied UTF-8 labels and the first segment selected. */
libcocoa_ref libcocoa_segmented_control_create(const char *const *labels, size_t count);
/* Returns the zero-based selection, or -1 if no segment is selected. */
long libcocoa_segmented_control_selection(libcocoa_ref control);
/* Invalid indexes leave the selection unchanged. Sends no action. */
bool libcocoa_segmented_control_select(libcocoa_ref control, size_t index);
/* Switches between single selection and momentary actions. In momentary
 * mode use the selection index during the action callback. AppKit removes
 * the highlight after the click (macOS 10.10.3+). */
bool libcocoa_segmented_control_set_momentary(libcocoa_ref control, bool momentary);
/* Copies the UTF-8 label for a zero-based segment, retaining its
 * selection, availability and tooltip. */
bool libcocoa_segmented_control_set_label(libcocoa_ref control, size_t index, const char *label);
/* Sets a segment's nonnegative finite width in points. Zero restores
 * automatic sizing. Keeps the current selection. */
bool libcocoa_segmented_control_set_width(libcocoa_ref control, size_t index, double width);
/* Controls whether the user can choose a segment. Invalid indexes leave
 * all segments unchanged. Changing availability does not send an action. */
bool libcocoa_segmented_control_set_enabled(libcocoa_ref control, size_t index, bool enabled);
/* macOS 10.13+. Copies a UTF-8 tooltip onto the segment. Pass NULL to
 * remove it. Invalid text or index leaves existing tooltips in place. */
bool libcocoa_segmented_control_set_tooltip(libcocoa_ref control, size_t index, const char *tooltip);
/* The callback runs on user action. NULL clears it. Keep context alive
 * while registered and until any current callback returns. */
bool libcocoa_segmented_control_set_callback(libcocoa_ref control, libcocoa_callback callback, void *context);

typedef enum {
    LIBCOCOA_SEGMENT_DISTRIBUTION_FIT = 0,
    LIBCOCOA_SEGMENT_DISTRIBUTION_FILL = 1,
    LIBCOCOA_SEGMENT_DISTRIBUTION_EQUAL = 2,
    LIBCOCOA_SEGMENT_DISTRIBUTION_PROPORTIONAL = 3,
} libcocoa_segment_distribution;

/* Main thread, macOS 10.13+. Adjusts the widths of automatically sized segments. */
bool libcocoa_segmented_control_set_distribution(libcocoa_ref control, libcocoa_segment_distribution distribution);

typedef enum {
    LIBCOCOA_SEGMENT_STYLE_AUTOMATIC = 0,
    LIBCOCOA_SEGMENT_STYLE_ROUNDED = 1,
    LIBCOCOA_SEGMENT_STYLE_ROUND_RECT = 3,
    LIBCOCOA_SEGMENT_STYLE_TEXTURED_SQUARE = 4,
    LIBCOCOA_SEGMENT_STYLE_SMALL_SQUARE = 6,
    LIBCOCOA_SEGMENT_STYLE_SEPARATED = 8,
} libcocoa_segment_style;

/* Main thread, macOS 10.12+ with libcocoa-created controls. Changes the native bezel style. */
bool libcocoa_segmented_control_set_style(libcocoa_ref control, libcocoa_segment_style style);

/* Main thread, macOS 10.12.2+. Tints the active segment in appearances
 * that support it. Pass NULL to restore the default appearance. */
bool libcocoa_segmented_control_set_selected_color(libcocoa_ref control, const libcocoa_rgba *color);

/* Main thread. Associates a borrowed NSMenu with a zero-based segment.
 * AppKit retains it. Pass NULL to remove it. */
bool libcocoa_segmented_control_set_menu(libcocoa_ref control, size_t index, libcocoa_ref menu);

/* Main thread, macOS 10.13+. Shows the menu indicator for a zero-based
 * segment. Attach the menu separately with libcocoa_segmented_control_set_menu. */
bool libcocoa_segmented_control_set_menu_indicator(libcocoa_ref control, size_t index, bool shown);

#ifdef __cplusplus
}
#endif

#endif
