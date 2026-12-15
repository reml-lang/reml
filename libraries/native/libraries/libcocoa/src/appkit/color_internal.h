#ifndef LIBCOCOA_COLOR_INTERNAL_H
#define LIBCOCOA_COLOR_INTERNAL_H

#include "libcocoa/color_well.h"
#include "libcocoa/common/types.h"

/* Returns the autoreleased sRGB color or nil for invalid input. */
__attribute__((visibility("hidden"))) id libcocoa_color_make_srgb(libcocoa_rgba color);

#endif
