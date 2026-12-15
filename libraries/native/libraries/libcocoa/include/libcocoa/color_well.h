#ifndef LIBCOCOA_COLOR_WELL_H
#define LIBCOCOA_COLOR_WELL_H

#include "panels.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef struct {
    double red, green, blue, alpha;
} libcocoa_rgba;

/* Main thread, macOS 10.7+. Creates an owned NSColorWell. Write components
 * as finite fractions in standard sRGB from 0 to 1, including alpha. */
libcocoa_ref libcocoa_color_well_create(libcocoa_rgba initial);
bool libcocoa_color_well_set_rgba(libcocoa_ref well, libcocoa_rgba color);
/* Allows partial opacity in the color picker (macOS 14+). Returns false
 * when unavailable. AppKit also applies the application's global alpha
 * setting. This function doesn't change that setting. */
bool libcocoa_color_well_set_supports_alpha(libcocoa_ref well, bool supports_alpha);
/* Converts the current color to sRGB. Returns false and leaves the output
 * untouched if the current color cannot be represented in that space. */
bool libcocoa_color_well_get_rgba(libcocoa_ref well, libcocoa_rgba *color);
/* Sends the color well's user action to C. Keep context alive while
 * registered. Pass NULL to clear. Setting a color directly sends no action. */
bool libcocoa_color_well_set_callback(libcocoa_ref well, libcocoa_callback callback, void *context);

#ifdef __cplusplus
}
#endif

#endif
