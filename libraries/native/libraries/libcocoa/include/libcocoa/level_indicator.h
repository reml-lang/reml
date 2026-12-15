#ifndef LIBCOCOA_LEVEL_INDICATOR_H
#define LIBCOCOA_LEVEL_INDICATOR_H

#include "native.h"
#include "color_well.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Main thread, macOS 10.10+. Creates an owned read-only capacity indicator.
 * Set warning and critical thresholds in increasing order from 0 through 1. */
libcocoa_ref libcocoa_capacity_indicator_create(double warning, double critical);
/* Accepts finite fractions from 0 through 1. Returns false on invalid input. */
bool libcocoa_capacity_indicator_set_fraction(libcocoa_ref indicator, double fraction);
/* Updates the warning and critical thresholds from 0 through 1, in
 * nondecreasing order, while keeping the current usage value. */
bool libcocoa_capacity_indicator_set_thresholds(libcocoa_ref indicator, double warning, double critical);
/* Sets the total and major tick counts for the capacity scale. Major
 * ticks count toward the total. Pass zero for both to remove all ticks. */
bool libcocoa_capacity_indicator_set_ticks(libcocoa_ref indicator, size_t count, size_t major);
/* Copies sRGB fill colors for the three usage states (macOS 10.13+).
 * Pass NULL for any state to restore its system color. Invalid input
 * leaves all three colors in place. */
bool libcocoa_capacity_indicator_set_colors(libcocoa_ref indicator, const libcocoa_rgba *normal,
                                            const libcocoa_rgba *warning, const libcocoa_rgba *critical);

#ifdef __cplusplus
}
#endif

#endif
