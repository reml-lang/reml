#ifndef LIBCOCOA_TEXT_ALIGNMENT_INTERNAL_H
#define LIBCOCOA_TEXT_ALIGNMENT_INTERNAL_H

#include "libcocoa/common/types.h"

#include <TargetConditionals.h>

static inline NSInteger text_alignment_to_native(NSInteger alignment)
{
#if TARGET_ABI_USES_IOS_VALUES
    /* The C enums use right = 1 and center = 2 on every architecture. */
    if (alignment == 1) return 2;
    if (alignment == 2) return 1;
#endif
    return alignment;
}

#endif
