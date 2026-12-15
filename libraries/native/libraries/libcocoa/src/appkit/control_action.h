#ifndef LIBCOCOA_CONTROL_ACTION_H
#define LIBCOCOA_CONTROL_ACTION_H

#include "libcocoa/panels.h"

/* Main-thread target/action support for library-owned controls and menu items. */
bool libcocoa_control_bind_action(libcocoa_ref control, libcocoa_callback callback, void *context);

#endif
