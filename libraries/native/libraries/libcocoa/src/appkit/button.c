#include "libcocoa/appkit/button.h"
#include "libcocoa/interface.h"
#include "libcocoa/common/objc_utils.h"

id NSButton_alloc(void) {
    id buttonClass = (id)objc_getClass("NSButton");
    return ((id (*)(id, SEL))objc_msgSend)(buttonClass, sel_registerName("alloc"));
}

id NSButton_initWithFrame(id button, CGRect frame) {
    return ((id (*)(id, SEL, CGRect))objc_msgSend)(button, sel_registerName("initWithFrame:"), frame);
}

void NSButton_setTitle(id button, id title) {
    ((void (*)(id, SEL, id))objc_msgSend)(button, sel_registerName("setTitle:"), title);
}

void NSButton_setBezelStyle(id button, NSInteger style) {
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)(button, sel_registerName("setBezelStyle:"), (NSUInteger)style);
}

void NSButton_setTarget(id button, id target) {
    ((void (*)(id, SEL, id))objc_msgSend)(button, sel_registerName("setTarget:"), target);
}

void NSButton_setAction(id button, SEL action) {
    ((void (*)(id, SEL, SEL))objc_msgSend)(button, sel_registerName("setAction:"), action);
}

static void ignore_check(void *context)
{
    (void)context;
}

libcocoa_ref libcocoa_control_checkbox(const char *title, bool checked, libcocoa_callback invoke, void *context)
{
    SEL create_button = sel_registerName("buttonWithTitle:target:action:");
    if (!class_getClassMethod(objc_getClass("NSButton"), create_button) ||
        !title || !libcocoa_string_from_utf8(title)) {
        return NULL;
    }
    libcocoa_ref button = libcocoa_control_button(title, invoke ? invoke : ignore_check, context);
    const NSUInteger switch_type = 3; /* NSButtonTypeSwitch */
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)((id)button, sel_registerName("setButtonType:"), switch_type);
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)button, sel_registerName("setAllowsMixedState:"), NO);
    libcocoa_checkbox_set_checked(button, checked);
    return button;
}

bool libcocoa_checkbox_checked(libcocoa_ref checkbox)
{
    return ((NSInteger (*)(id, SEL))objc_msgSend)((id)checkbox, sel_registerName("state")) == 1;
}

void libcocoa_checkbox_set_checked(libcocoa_ref checkbox, bool checked)
{
    ((void (*)(id, SEL, NSInteger))objc_msgSend)((id)checkbox, sel_registerName("setState:"), checked ? 1 : 0);
}

void libcocoa_checkbox_clear_callback(libcocoa_ref checkbox)
{
    NSButton_setAction((id)checkbox, NULL);
    NSButton_setTarget((id)checkbox, nil);
}

libcocoa_ref libcocoa_control_toggle_button(const char *off_title, const char *on_title, bool on,
                                           libcocoa_callback invoke, void *context)
{
    libcocoa_ref alternate = on_title ? libcocoa_string_from_utf8(on_title) : NULL;
    if (!off_title || !libcocoa_string_from_utf8(off_title) || !alternate) {
        return NULL;
    }
    libcocoa_ref button = libcocoa_control_button(off_title, invoke ? invoke : ignore_check, context);
    const NSUInteger toggle_type = 2; /* NSButtonTypeToggle */
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)((id)button, sel_registerName("setButtonType:"), toggle_type);
    ((void (*)(id, SEL, id))objc_msgSend)((id)button, sel_registerName("setAlternateTitle:"), (id)alternate);
    libcocoa_checkbox_set_checked(button, on);
    return button;
}
