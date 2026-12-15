#ifndef LIBCOCOA_APPKIT_ALERT_H
#define LIBCOCOA_APPKIT_ALERT_H

#include "modal.h"

#ifdef __cplusplus
extern "C" {
#endif

#ifndef __OBJC__
typedef NSUInteger NSAlertStyle;
enum {
    NSAlertStyleWarning       = 0,
    NSAlertStyleInformational = 1,
    NSAlertStyleCritical      = 2
};

enum {
    NSAlertFirstButtonReturn  = 1000,
    NSAlertSecondButtonReturn = 1001,
    NSAlertThirdButtonReturn  = 1002
};
#endif

/* The caller owns the initialized alert and releases it with NSAlert_release. */
id NSAlert_alloc(void);
id NSAlert_init(id alert);
void NSAlert_setAlertStyle(id alert, NSInteger style);
void NSAlert_setMessageText(id alert, id text);
void NSAlert_setInformativeText(id alert, id text);
/* The alert owns the returned button. */
id NSAlert_addButtonWithTitle(id alert, id title);
/* Returns the AppKit modal response, such as NSAlertFirstButtonReturn. */
NSModalResponse NSAlert_runModal(id alert);
void NSAlert_release(id alert);

#ifdef __cplusplus
}
#endif

#endif
