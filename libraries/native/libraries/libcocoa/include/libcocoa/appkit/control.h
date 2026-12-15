#ifndef LIBCOCOA_APPKIT_CONTROL_H
#define LIBCOCOA_APPKIT_CONTROL_H

#include "../common/types.h"

#ifdef __cplusplus
extern "C" {
#endif

/* AppKit copies the non-nil NSString value. */
void NSControl_setStringValue(id control, id value);
/* Returns an unowned NSString. An active edit is validated before reading it. */
id NSControl_stringValue(id control);

#ifdef __cplusplus
}
#endif

#endif
