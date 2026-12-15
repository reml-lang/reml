#ifndef LIBCOCOA_PROGRESS_INDICATOR_H
#define LIBCOCOA_PROGRESS_INDICATOR_H

#include "interface.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Main thread. Returns an owned determinate progress bar starting at zero. */
libcocoa_ref libcocoa_progress_indicator_create(void);
/* Main thread. Starts indeterminate animation in a progress bar, or
 * stops it and restores the determinate display at its current fraction.
 * Returns false for spinners and other view types. */
bool libcocoa_progress_indicator_set_indeterminate(libcocoa_ref indicator, bool indeterminate);
/* Sets regular, small or mini size for a native progress indicator.
 * Keeps its current progress or animation state. */
bool libcocoa_progress_indicator_set_size(libcocoa_ref indicator, libcocoa_control_size size);
/* Finite fractions from 0 through 1 are accepted. Invalid values leave
 * the bar unchanged and return false. */
bool libcocoa_progress_indicator_set_fraction(libcocoa_ref indicator, double fraction);
/* Returns NaN for NULL. */
double libcocoa_progress_indicator_fraction(libcocoa_ref indicator);

/* Main thread. Creates an owned, initially hidden indeterminate spinner. */
libcocoa_ref libcocoa_progress_spinner_create(void);
/* A running spinner is visible. By default stopping it hides it.
 * Returns false for an object that is not an indeterminate spinner. */
bool libcocoa_progress_spinner_set_running(libcocoa_ref spinner, bool running);
/* Changes the visibility of the spinner when stopped, without starting
 * or stopping its animation. Running spinners stay visible. */
bool libcocoa_progress_spinner_set_visible_when_stopped(libcocoa_ref spinner, bool visible);

#ifdef __cplusplus
}
#endif

#endif
