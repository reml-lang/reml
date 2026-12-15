#ifndef LIBCOCOA_SLIDER_H
#define LIBCOCOA_SLIDER_H

#include "panels.h"
#include "color_well.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Main thread, macOS 10.12+. Returns an owned horizontal slider. The
 * bounds must be increasing, their span finite, and value must be in range. */
libcocoa_ref libcocoa_slider_create(double minimum, double maximum, double value);
/* Returns the slider value, or NaN for NULL. */
double libcocoa_slider_value(libcocoa_ref slider);
/* Rejects non-finite and out-of-range values without moving the slider. */
bool libcocoa_slider_set_value(libcocoa_ref slider, double value);
/* Changes finite, increasing bounds with a finite span, then clamps the
 * value to the new range. AppKit applies any existing tick snapping.
 * This programmatic change sends no action. */
bool libcocoa_slider_set_range(libcocoa_ref slider, double minimum, double maximum);
/* Sets the number of tick marks, including both endpoints. Use zero to
 * remove the marks and disable snapping, or at least two to show marks.
 * When snap is true, AppKit restricts the slider to the marked values.
 * Invalid input leaves the slider unchanged. */
bool libcocoa_slider_set_ticks(libcocoa_ref slider, size_t count, bool snap);
/* Returns the number of tick marks and copies up to capacity values in
 * tick index order. Pass NULL to read only the count. */
size_t libcocoa_slider_tick_values(libcocoa_ref slider, double *values, size_t capacity);
typedef enum {
    LIBCOCOA_SLIDER_TICKS_BELOW_OR_TRAILING = 0,
    LIBCOCOA_SLIDER_TICKS_ABOVE_OR_LEADING = 1
} libcocoa_slider_tick_position;
/* Main thread. Sets AppKit's tick position for a linear slider: below
 * or above the horizontal track, or trailing or leading on a vertical track.
 * Keeps the current value. With zero ticks the setting has no visible effect. */
bool libcocoa_slider_set_tick_position(libcocoa_ref slider, libcocoa_slider_tick_position position);
/* Sets the track orientation on macOS 10.12+. Supply a view size that
 * fits the chosen orientation. Keeps the value and tick settings. */
bool libcocoa_slider_set_vertical(libcocoa_ref slider, bool vertical);
/* Main thread, macOS 10.12.2+. Sets the filled track's sRGB color in
 * appearances that support it. Pass NULL for AppKit's default color. */
bool libcocoa_slider_set_track_fill_color(libcocoa_ref slider, const libcocoa_rgba *color);
/* Registers an action callback on the main thread. When continuous is true,
 * it also fires while dragging the knob. Keep context alive while registered.
 * Pass NULL to clear. Setting the value directly does not send an action. */
bool libcocoa_slider_set_callback(libcocoa_ref slider, bool continuous, libcocoa_callback callback, void *context);

#ifdef __cplusplus
}
#endif

#endif
