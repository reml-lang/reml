#ifndef LIBCOCOA_APPKIT_MODAL_H
#define LIBCOCOA_APPKIT_MODAL_H

#include "../common/types.h"

#ifndef __OBJC__
typedef NSInteger NSModalResponse;

enum {
    NSModalResponseCancel = 0,
    NSModalResponseOK = 1
};
#endif

#endif
