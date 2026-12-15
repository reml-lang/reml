#ifndef LIBCOCOA_STEPPER_H
#define LIBCOCOA_STEPPER_H

#include "panels.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Main thread. Creates an owned NSStepper with finite values and a positive
 * increment. By default stepping past either limit pins the value there. */
libcocoa_ref libcocoa_stepper_create(double minimum, double maximum, double value, double increment);
/* Returns NaN for an invalid stepper. */
double libcocoa_stepper_value(libcocoa_ref stepper);
/* Returns false for invalid values. A programmatic change sends no action. */
bool libcocoa_stepper_set_value(libcocoa_ref stepper, double value);
/* Main thread. Sets finite, increasing bounds and clamps the current
 * value to them. Keeps the step settings and sends no action. */
bool libcocoa_stepper_set_range(libcocoa_ref stepper, double minimum, double maximum);
/* Sets a positive, finite amount for subsequent arrow actions. The
 * current value is preserved, and no action is sent. */
bool libcocoa_stepper_set_increment(libcocoa_ref stepper, double increment);
/* Lets the arrows continue at the opposite end of the range. Directly
 * setting a value still requires a value inside the range. */
bool libcocoa_stepper_set_wraps(libcocoa_ref stepper, bool wraps);
/* Enables repeated steps while an arrow is held. When disabled, a press
 * changes the value once, on release. */
bool libcocoa_stepper_set_autorepeat(libcocoa_ref stepper, bool enabled);
/* Registers a callback for user actions. NULL clears it. Keep context
 * alive while registered and until any current callback returns. */
bool libcocoa_stepper_set_callback(libcocoa_ref stepper, libcocoa_callback callback, void *context);

#ifdef __cplusplus
}
#endif

#endif
