#ifndef LIBCOCOA_APPKIT_WINDOW_H
#define LIBCOCOA_APPKIT_WINDOW_H

#include "../common/types.h"

#ifdef __cplusplus
extern "C" {
#endif

#ifndef __OBJC__
typedef NSUInteger NSWindowStyleMask;
enum {
    NSWindowStyleMaskBorderless          = 0,
    NSWindowStyleMaskTitled              = (1 << 0),
    NSWindowStyleMaskClosable            = (1 << 1),
    NSWindowStyleMaskMiniaturizable      = (1 << 2),
    NSWindowStyleMaskResizable           = (1 << 3),
    NSWindowStyleMaskTexturedBackground  = (1 << 8),
    NSWindowStyleMaskUnifiedTitleAndToolbar = (1 << 12),
    NSWindowStyleMaskFullScreen          = (1 << 14),
    NSWindowStyleMaskFullSizeContentView = (1 << 15),
    NSWindowStyleMaskUtilityWindow       = (1 << 4),
    NSWindowStyleMaskDocModalWindow      = (1 << 6),
    NSWindowStyleMaskHUDWindow           = (1 << 13)
};

typedef NSUInteger NSBackingStoreType;
enum {
    NSBackingStoreRetained    = 0,
    NSBackingStoreNonretained = 1,
    NSBackingStoreBuffered    = 2
};
#endif

typedef void (*NSWindowWillCloseCallback)(id window, void* context);

id NSWindow_alloc(void);
/* By default, AppKit releases this window when it closes. */
id NSWindow_initWithContentRect(id window, CGRect contentRect, NSUInteger styleMask, NSInteger backing, BOOL defer);
void NSWindow_setTitle(id window, id title);
void NSWindow_makeKeyAndOrderFront(id window, id sender);
/* Close may release the window, depending on its AppKit release-on-close setting. */
void NSWindow_close(id window);
/* Register on the main thread. Pass NULL to remove, including from the callback.
 * A second registration replaces the prior libcocoa callback. The window is
 * borrowed during the callback. Keep context valid while registered. Returns NO
 * for a nil window, a delegate already set by the caller, or allocation failure. */
BOOL NSWindow_setWillCloseCallback(id window, NSWindowWillCloseCallback callback, void* context);
/* Returns a view owned by the window. */
id NSWindow_contentView(id window);

#ifdef __cplusplus
}
#endif

#endif
