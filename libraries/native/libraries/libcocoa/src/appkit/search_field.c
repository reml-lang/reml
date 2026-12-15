#include "libcocoa/search_field.h"
#include "libcocoa/appkit/menu.h"
#include "libcocoa/appkit/control.h"
#include "libcocoa/common/objc_utils.h"

typedef struct {
    libcocoa_search_callback callback;
    void *context;
} SearchRegistration;

static void search_action(id field, SEL command, id sender)
{
    (void)command;
    (void)sender;
    SearchRegistration registration = *(SearchRegistration *)object_getIndexedIvars(field);
    if (!registration.callback) {
        return;
    }

    id editor = ((id (*)(id, SEL))objc_msgSend)(field, sel_registerName("currentEditor"));
    id text = editor ? ((id (*)(id, SEL))objc_msgSend)(editor, sel_registerName("string"))
                     : NSControl_stringValue(field);
    id snapshot = ((id (*)(id, SEL))objc_msgSend)(text, sel_registerName("copy"));
    const char *query = NSString_UTF8String(snapshot);
    registration.callback(registration.context, query ? query : "");
    ObjC_release(snapshot);
}

static Class search_field_class(void)
{
    static Class cls;
    if (cls) {
        return cls;
    }
    Class parent = objc_getClass("NSSearchField");
    if (!class_getInstanceMethod(parent, sel_registerName("setSendsSearchStringImmediately:"))) {
        return Nil;
    }
    Class candidate = objc_allocateClassPair(parent, "LibcocoaSearchField", 0);
    if (!candidate) {
        return Nil;
    }
    if (!class_addMethod(candidate, sel_registerName("libcocoaSearchAction:"), (IMP)search_action, "v@:@")) {
        objc_disposeClassPair(candidate);
        return Nil;
    }
    objc_registerClassPair(candidate);
    cls = candidate;
    return cls;
}

libcocoa_ref libcocoa_search_field_create(const char *placeholder)
{
    id text = placeholder ? NSString_stringWithUTF8String(placeholder) : nil;
    if (placeholder && !text) {
        return NULL;
    }
    Class cls = search_field_class();
    if (!cls) {
        return NULL;
    }
    id field = class_createInstance(cls, sizeof(SearchRegistration));
    field = ((id (*)(id, SEL, CGRect))objc_msgSend)(field, sel_registerName("initWithFrame:"), CGRectZero);
    ((void (*)(id, SEL, id))objc_msgSend)(field, sel_registerName("setPlaceholderString:"), text);
    ((void (*)(id, SEL, id))objc_msgSend)(field, sel_registerName("setTarget:"), field);
    ((void (*)(id, SEL, SEL))objc_msgSend)(field, sel_registerName("setAction:"), sel_registerName("libcocoaSearchAction:"));
    ((void (*)(id, SEL, BOOL))objc_msgSend)(field, sel_registerName("setSendsWholeSearchString:"), NO);
    ((void (*)(id, SEL, BOOL))objc_msgSend)(field, sel_registerName("setSendsSearchStringImmediately:"), YES);
    return (libcocoa_ref)field;
}

static bool is_search_field(libcocoa_ref field)
{
    return field && ((BOOL (*)(id, SEL, Class))objc_msgSend)((id)field,
        sel_registerName("isKindOfClass:"), search_field_class());
}

bool libcocoa_search_field_set_callback(libcocoa_ref field, libcocoa_search_callback callback, void *context)
{
    if (!is_search_field(field)) return false;
    SearchRegistration *registration = object_getIndexedIvars((id)field);
    *registration = (SearchRegistration){callback, callback ? context : NULL};
    return true;
}

static id make_recent_menu(const libcocoa_recent_search_menu *menu)
{
    enum { heading = 1000, recents = 1001, clear = 1002, empty = 1003 };
    const char *titles[] = {menu->heading, "", menu->empty_title, menu->clear_title};
    const NSInteger tags[] = {heading, recents, empty, clear};
    id native = NSMenu_initWithTitle(NSMenu_alloc(), (id)CFSTR(""));
    if (!native) return nil;
    for (size_t index = 0; index < sizeof(tags) / sizeof(tags[0]); ++index) {
        id title = titles[index] ? NSString_stringWithUTF8String(titles[index]) : nil;
        id item = title ? NSMenuItem_initWithTitle(NSMenuItem_alloc(), title, NULL, (id)CFSTR("")) : nil;
        if (!item) {
            ObjC_release(native);
            return nil;
        }
        ((void (*)(id, SEL, NSInteger))objc_msgSend)(item, sel_registerName("setTag:"), tags[index]);
        NSMenu_addItem(native, item);
        ObjC_release(item);
    }
    return native;
}

bool libcocoa_search_field_set_recent_menu(libcocoa_ref field, const libcocoa_recent_search_menu *menu)
{
    if (!is_search_field(field)) return false;
    SEL set = sel_registerName("setSearchMenuTemplate:");
    if (!class_getInstanceMethod(object_getClass((id)field), set)) return false;
    id native = menu ? make_recent_menu(menu) : nil;
    if (menu && !native) return false;
    ((void (*)(id, SEL, id))objc_msgSend)((id)field, set, native);
    ObjC_release(native);
    return true;
}

bool libcocoa_search_field_set_maximum_recents(libcocoa_ref field, long maximum)
{
    SEL set = sel_registerName("setMaximumRecents:");
    if (maximum < -1 || maximum > 254 || !is_search_field(field) ||
        !class_getInstanceMethod(object_getClass((id)field), set)) {
        return false;
    }
    const NSInteger default_recents = 10;
    ((void (*)(id, SEL, NSInteger))objc_msgSend)((id)field, set, maximum < 0 ? default_recents : maximum);
    return true;
}

bool libcocoa_search_field_set_submit_only(libcocoa_ref field, bool submit_only)
{
    if (!is_search_field(field)) return false;
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)field, sel_registerName("setSendsWholeSearchString:"), submit_only);
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)field, sel_registerName("setSendsSearchStringImmediately:"), !submit_only);
    return true;
}
