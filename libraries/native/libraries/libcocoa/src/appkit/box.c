#include "libcocoa/box.h"
#include "libcocoa/common/types.h"
#include "libcocoa/views.h"

#include <math.h>

static bool is_kind_of(libcocoa_ref object, const char *class_name)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)(
        (id)object, sel_registerName("isKindOfClass:"), objc_getClass(class_name));
}

libcocoa_ref libcocoa_box_create(const char *title, libcocoa_ref content)
{
    if (!title || (content && (!is_kind_of(content, "NSView") || libcocoa_view_parent(content)))) {
        return NULL;
    }
    libcocoa_ref text = libcocoa_string_from_utf8(title);
    if (!text) {
        return NULL;
    }
    id box = ((id (*)(Class, SEL))objc_msgSend)(objc_getClass("NSBox"), sel_registerName("alloc"));
    box = ((id (*)(id, SEL, CGRect))objc_msgSend)(box, sel_registerName("initWithFrame:"),
        CGRectMake(0, 0, 240, 100));
    ((void (*)(id, SEL, id))objc_msgSend)(box, sel_registerName("setTitle:"), (id)text);
    libcocoa_box_set_title_position((libcocoa_ref)box,
        *title ? LIBCOCOA_BOX_TITLE_AT_TOP : LIBCOCOA_BOX_TITLE_HIDDEN);
    if (content) {
        ((void (*)(id, SEL, id))objc_msgSend)(box, sel_registerName("setContentView:"), (id)content);
    }
    return (libcocoa_ref)box;
}

bool libcocoa_box_set_title(libcocoa_ref box, const char *title)
{
    if (!is_kind_of(box, "NSBox") || !title) {
        return false;
    }
    libcocoa_ref text = libcocoa_string_from_utf8(title);
    if (!text) {
        return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)((id)box, sel_registerName("setTitle:"), (id)text);
    return true;
}

bool libcocoa_box_set_content_margins(libcocoa_ref box, double horizontal, double vertical)
{
    if (!is_kind_of(box, "NSBox") || !isfinite(horizontal) || !isfinite(vertical) ||
        horizontal < 0 || vertical < 0) {
        return false;
    }
    ((void (*)(id, SEL, CGSize))objc_msgSend)(
        (id)box, sel_registerName("setContentViewMargins:"), CGSizeMake(horizontal, vertical));
    return true;
}

bool libcocoa_box_set_title_position(libcocoa_ref box, libcocoa_box_title_position position)
{
    if (!is_kind_of(box, "NSBox") || position < LIBCOCOA_BOX_TITLE_HIDDEN ||
        position > LIBCOCOA_BOX_TITLE_BELOW_BOTTOM) {
        return false;
    }
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)(
        (id)box, sel_registerName("setTitlePosition:"), (NSUInteger)position);
    return true;
}

libcocoa_ref libcocoa_box_content(libcocoa_ref box)
{
    return is_kind_of(box, "NSBox")
        ? (libcocoa_ref)((id (*)(id, SEL))objc_msgSend)((id)box, sel_registerName("contentView")) : NULL;
}
