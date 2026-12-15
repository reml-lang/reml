#ifndef LIBCOCOA_APPKIT_STACK_VIEW_H
#define LIBCOCOA_APPKIT_STACK_VIEW_H

#include "../common/types.h"

#ifdef __cplusplus
extern "C" {
#endif

#ifndef __OBJC__
typedef NSInteger NSUserInterfaceLayoutOrientation;
enum {
    NSUserInterfaceLayoutOrientationHorizontal = 0,
    NSUserInterfaceLayoutOrientationVertical = 1
};
#endif

/* Use these functions on the main thread. Returns an owned stack with Fill
 * distribution, or nil if creation fails or the macOS 10.11+ API is unavailable.
 * Balance the owning reference with ObjC_release. */
id NSStackView_create(void);
/* These properties are available on NSStackView from macOS 10.9. Spacing
 * is the minimum distance in points between adjacent arranged views. */
void NSStackView_setOrientation(id stack, NSUserInterfaceLayoutOrientation orientation);
void NSStackView_setSpacing(id stack, CGFloat spacing);
/* macOS 10.11+. Adds a non-nil NSView at the end. The stack retains it as a subview. */
void NSStackView_addArrangedSubview(id stack, id view);

#ifdef __cplusplus
}
#endif

#endif
