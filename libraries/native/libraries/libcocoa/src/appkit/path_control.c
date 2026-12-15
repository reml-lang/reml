#include "libcocoa/path_control.h"
#include "libcocoa/common/types.h"
#include "control_action.h"

static bool is_kind_of(libcocoa_ref value, const char *class_name)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)(
        (id)value, sel_registerName("isKindOfClass:"), objc_getClass(class_name));
}

libcocoa_ref libcocoa_path_control_create(libcocoa_ref file_url)
{
    Class cls = objc_getClass("NSPathControl");
    SEL set_editable = sel_registerName("setEditable:");
    if (!class_getInstanceMethod(cls, set_editable)) {
        return NULL;
    }
    id path = ((id (*)(Class, SEL))objc_msgSend)(cls, sel_registerName("alloc"));
    path = ((id (*)(id, SEL, CGRect))objc_msgSend)(path, sel_registerName("initWithFrame:"),
        CGRectMake(0, 0, 240, 26));
    ((void (*)(id, SEL, BOOL))objc_msgSend)(path, set_editable, NO);
    if (!libcocoa_path_control_set_file((libcocoa_ref)path, file_url)) {
        libcocoa_release((libcocoa_ref)path);
        return NULL;
    }
    return (libcocoa_ref)path;
}

bool libcocoa_path_control_set_file(libcocoa_ref control, libcocoa_ref file_url)
{
    if (!is_kind_of(control, "NSPathControl") ||
        (file_url && (!is_kind_of(file_url, "NSURL") || !libcocoa_url_is_file(file_url)))) {
        return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)((id)control, sel_registerName("setURL:"), (id)file_url);
    return true;
}

bool libcocoa_path_control_set_placeholder(libcocoa_ref control, const char *placeholder)
{
    SEL set = sel_registerName("setPlaceholderString:");
    if (!is_kind_of(control, "NSPathControl") || !class_getInstanceMethod(object_getClass((id)control), set)) {
        return false;
    }
    libcocoa_ref text = placeholder ? libcocoa_string_from_utf8(placeholder) : NULL;
    if (placeholder && !text) return false;
    ((void (*)(id, SEL, id))objc_msgSend)((id)control, set, (id)text);
    return true;
}

bool libcocoa_path_control_set_style(libcocoa_ref control, libcocoa_path_style style)
{
    if (!is_kind_of(control, "NSPathControl") ||
        (style != LIBCOCOA_PATH_STYLE_COMPONENTS && style != LIBCOCOA_PATH_STYLE_POPUP)) {
        return false;
    }
    enum { native_standard = 0, native_popup = 2 };
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)((id)control, sel_registerName("setPathStyle:"),
        style == LIBCOCOA_PATH_STYLE_POPUP ? native_popup : native_standard);
    return true;
}

bool libcocoa_path_control_set_callback(libcocoa_ref control, libcocoa_callback callback, void *context)
{
    return is_kind_of(control, "NSPathControl") && libcocoa_control_bind_action(control, callback, context);
}

libcocoa_ref libcocoa_path_control_clicked_file(libcocoa_ref control)
{
    SEL clicked_item = sel_registerName("clickedPathItem");
    if (!is_kind_of(control, "NSPathControl") ||
        !class_getInstanceMethod(objc_getClass("NSPathControl"), clicked_item)) {
        return NULL;
    }
    id item = ((id (*)(id, SEL))objc_msgSend)((id)control, clicked_item);
    libcocoa_ref url = (libcocoa_ref)((id (*)(id, SEL))objc_msgSend)(item, sel_registerName("URL"));
    return libcocoa_url_is_file(url) ? url : NULL;
}
