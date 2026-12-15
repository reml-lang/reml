#include "libcocoa/secure_entry.h"
#include "libcocoa/appkit/control.h"

#include <math.h>

static bool is_secure_field(libcocoa_ref field)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)(
        (id)field, sel_registerName("isKindOfClass:"), objc_getClass("NSSecureTextField"));
}

bool libcocoa_secure_entry_set_placeholder(libcocoa_ref field, const char *placeholder)
{
    SEL set = sel_registerName("setPlaceholderString:");
    if (!is_secure_field(field) || !class_getInstanceMethod(object_getClass((id)field), set)) return false;
    libcocoa_ref prompt = placeholder ? libcocoa_string_from_utf8(placeholder) : NULL;
    if (placeholder && !prompt) return false;
    ((void (*)(id, SEL, id))objc_msgSend)((id)field, set, (id)prompt);
    return true;
}

libcocoa_ref libcocoa_secure_entry_create(const char *placeholder, double width)
{
    if (!isfinite(width) || width <= 0) {
        return NULL;
    }
    Class cls = objc_getClass("NSSecureTextField");
    SEL width_anchor = sel_registerName("widthAnchor");
    if (!class_getInstanceMethod(cls, width_anchor)) {
        return NULL;
    }
    id field = ((id (*)(Class, SEL))objc_msgSend)(cls, sel_registerName("alloc"));
    field = ((id (*)(id, SEL, CGRect))objc_msgSend)(field, sel_registerName("initWithFrame:"),
        CGRectMake(0, 0, width, 24));
    if (!libcocoa_secure_entry_set_placeholder((libcocoa_ref)field, placeholder)) {
        libcocoa_release((libcocoa_ref)field);
        return NULL;
    }
    id anchor = ((id (*)(id, SEL))objc_msgSend)(field, width_anchor);
    id constraint = ((id (*)(id, SEL, CGFloat))objc_msgSend)(
        anchor, sel_registerName("constraintEqualToConstant:"), width);
    ((void (*)(id, SEL, BOOL))objc_msgSend)(constraint, sel_registerName("setActive:"), YES);
    return (libcocoa_ref)field;
}

libcocoa_ref libcocoa_secure_entry_value(libcocoa_ref field)
{
    if (!is_secure_field(field)) {
        return NULL;
    }
    ((void (*)(id, SEL))objc_msgSend)((id)field, sel_registerName("validateEditing"));
    return (libcocoa_ref)NSControl_stringValue((id)field);
}

bool libcocoa_secure_entry_clear(libcocoa_ref field)
{
    if (!is_secure_field(field)) {
        return false;
    }
    NSControl_setStringValue((id)field, (id)CFSTR(""));
    return true;
}
