#include "libcocoa/context_menu.h"
#include "libcocoa/appkit/menu.h"
#include "libcocoa/common/objc_utils.h"
#include "control_action.h"

#include <CoreGraphics/CoreGraphics.h>

static bool is_kind_of(libcocoa_ref object, const char *class_name)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)(
        (id)object, sel_registerName("isKindOfClass:"), objc_getClass(class_name));
}

static id context_menu_item_at(libcocoa_ref menu, size_t index)
{
    if (!is_kind_of(menu, "NSMenu")) return nil;
    NSInteger count = ((NSInteger (*)(id, SEL))objc_msgSend)((id)menu, sel_registerName("numberOfItems"));
    if (index >= (size_t)count) return nil;
    return ((id (*)(id, SEL, NSInteger))objc_msgSend)((id)menu, sel_registerName("itemAtIndex:"), (NSInteger)index);
}

libcocoa_ref libcocoa_context_menu_create(const libcocoa_context_menu_item *items, size_t count)
{
    if (!items || !count) {
        return NULL;
    }
    id empty = (id)CFSTR("");
    id menu = NSMenu_initWithTitle(NSMenu_alloc(), empty);
    if (!menu) {
        return NULL;
    }
    ((void (*)(id, SEL, BOOL))objc_msgSend)(menu, sel_registerName("setAutoenablesItems:"), NO);
    for (size_t index = 0; index < count; ++index) {
        const libcocoa_context_menu_item *entry = &items[index];
        if (!entry->title && !entry->invoke) {
            id separator = ((id (*)(id, SEL))objc_msgSend)((id)objc_getClass("NSMenuItem"),
                                                           sel_registerName("separatorItem"));
            NSMenu_addItem(menu, separator);
            continue;
        }
        id title = entry->title ? NSString_stringWithUTF8String(entry->title) : nil;
        if (!title || !entry->invoke) {
            ObjC_release(menu);
            return NULL;
        }
        id item = NSMenuItem_initWithTitle(NSMenuItem_alloc(), title, NULL, empty);
        if (!item || !libcocoa_control_bind_action((libcocoa_ref)item, entry->invoke, entry->context)) {
            ObjC_release(item);
            ObjC_release(menu);
            return NULL;
        }
        NSMenu_addItem(menu, item);
        ObjC_release(item);
    }
    return (libcocoa_ref)menu;
}

bool libcocoa_context_menu_set_item_enabled(libcocoa_ref menu, size_t index, bool enabled)
{
    id item = context_menu_item_at(menu, index);
    if (!item || ((BOOL (*)(id, SEL))objc_msgSend)((id)menu, sel_registerName("autoenablesItems"))) {
        return false;
    }
    ((void (*)(id, SEL, BOOL))objc_msgSend)(item, sel_registerName("setEnabled:"), enabled);
    return true;
}

bool libcocoa_context_menu_set_item_title(libcocoa_ref menu, size_t index, const char *title)
{
    id item = context_menu_item_at(menu, index);
    id text = item && title ? NSString_stringWithUTF8String(title) : nil;
    if (!text) return false;
    ((void (*)(id, SEL, id))objc_msgSend)(item, sel_registerName("setTitle:"), text);
    return true;
}

bool libcocoa_view_set_context_menu(libcocoa_ref view, libcocoa_ref menu)
{
    if (!is_kind_of(view, "NSView") || (menu && !is_kind_of(menu, "NSMenu"))) {
        return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)((id)view, sel_registerName("setMenu:"), (id)menu);
    return true;
}

bool libcocoa_context_menu_popup(libcocoa_ref menu, libcocoa_ref view, double x, double y)
{
    if (!is_kind_of(menu, "NSMenu") || !is_kind_of(view, "NSView")) return false;
    ((BOOL (*)(id, SEL, id, CGPoint, id))objc_msgSend)((id)menu,
        sel_registerName("popUpMenuPositioningItem:atLocation:inView:"), nil, CGPointMake(x, y), (id)view);
    return true;
}
