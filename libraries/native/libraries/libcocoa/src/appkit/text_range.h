#ifndef LIBCOCOA_TEXT_RANGE_INTERNAL_H
#define LIBCOCOA_TEXT_RANGE_INTERNAL_H

#include "libcocoa/common/types.h"
#include "libcocoa/text_input.h"

static inline bool text_range_is_boundary(CFStringRef text, size_t index, size_t length)
{
    return index == length ||
        CFStringGetRangeOfComposedCharactersAtIndex(text, (CFIndex)index).location == (CFIndex)index;
}

static inline bool text_range_valid(CFStringRef text, libcocoa_text_range range)
{
    if (!text) return false;
    size_t length = (size_t)CFStringGetLength(text);
    return range.location <= length && range.length <= length - range.location &&
        text_range_is_boundary(text, range.location, length) &&
        text_range_is_boundary(text, range.location + range.length, length);
}

#endif
