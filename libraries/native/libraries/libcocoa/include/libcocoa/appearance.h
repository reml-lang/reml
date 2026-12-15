#ifndef LIBCOCOA_APPEARANCE_H
#define LIBCOCOA_APPEARANCE_H

#include "windows.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Main thread, macOS 10.14+. The appearance of every window of the
 * application, including alerts and panels. System removes the override.
 * Returns false before an application exists or for an unknown value. */
bool libcocoa_application_set_appearance(libcocoa_window_appearance appearance);
/* Whether the application is drawn dark now. */
bool libcocoa_application_is_dark(void);
/* Calls back when the application turns dark or light, whether the system or
 * the override changed it. One observer; NULL removes it. */
bool libcocoa_application_observe_appearance(void (*changed)(void *context, bool dark), void *context);

#ifdef __cplusplus
}
#endif

#endif
