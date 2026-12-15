#ifndef LIBCOCOA_TEXT_FONT_INTERNAL_H
#define LIBCOCOA_TEXT_FONT_INTERNAL_H

#include "libcocoa/common/types.h"

#include <math.h>

static inline CGFloat text_font_point_size(id font)
{
    return ((CGFloat (*)(id, SEL))objc_msgSend)(font, sel_registerName("pointSize"));
}

static inline id text_font_at_size(id font, CGFloat points)
{
    if (!font || !isfinite(points) || points <= 0) {
        return nil;
    }
    id manager = ((id (*)(Class, SEL))objc_msgSend)(
        objc_getClass("NSFontManager"), sel_registerName("sharedFontManager"));
    id resized = ((id (*)(id, SEL, id, CGFloat))objc_msgSend)(
        manager, sel_registerName("convertFont:toSize:"), font, points);
    return resized && text_font_point_size(resized) == points ? resized : nil;
}

#endif
