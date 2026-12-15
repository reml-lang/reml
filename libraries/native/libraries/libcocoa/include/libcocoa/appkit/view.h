#ifndef LIBCOCOA_APPKIT_VIEW_H
#define LIBCOCOA_APPKIT_VIEW_H

#include "../common/types.h"

#ifdef __cplusplus
extern "C" {
#endif

/* The parent view retains the subview. */
void NSView_addSubview(id view, id subview);
void NSView_setFrame(id view, CGRect frame);

#ifdef __cplusplus
}
#endif

#endif
