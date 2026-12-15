#include "libcocoa/popup_button.h"
#include "libcocoa/appkit/menu.h"
#include "libcocoa/common/objc_utils.h"
#include "control_action.h"

#include <limits.h>

static bool is_popup_button(libcocoa_ref button)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)(
        (id)button, sel_registerName("isKindOfClass:"), objc_getClass("NSPopUpButton"));
}

static bool insert_choice(id menu, NSInteger index, const char *title)
{
    id text = title ? NSString_stringWithUTF8String(title) : nil;
    id item = text ? NSMenuItem_initWithTitle(NSMenuItem_alloc(), text, NULL, (id)CFSTR("")) : nil;
    if (!item) return false;
    ((void (*)(id, SEL, id, NSInteger))objc_msgSend)(menu, sel_registerName("insertItem:atIndex:"), item, index);
    ObjC_release(item);
    return true;
}

libcocoa_ref libcocoa_popup_button_create(const char *const *titles, size_t count)
{
    if ((!titles && count) || count > LONG_MAX) {
        return NULL;
    }
    id button = ((id (*)(Class, SEL))objc_msgSend)(objc_getClass("NSPopUpButton"), sel_registerName("alloc"));
    button = ((id (*)(id, SEL, CGRect, BOOL))objc_msgSend)(button, sel_registerName("initWithFrame:pullsDown:"),
        CGRectZero, NO);
    if (!button) {
        return NULL;
    }

    id menu = ((id (*)(id, SEL))objc_msgSend)(button, sel_registerName("menu"));
    ((void (*)(id, SEL, BOOL))objc_msgSend)(button, sel_registerName("setAutoenablesItems:"), NO);
    for (size_t index = 0; index < count; ++index) {
        if (!insert_choice(menu, (NSInteger)index, titles[index])) {
            ObjC_release(button);
            return NULL;
        }
    }
    if (count > 0) {
        libcocoa_popup_button_select((libcocoa_ref)button, 0);
    }
    return (libcocoa_ref)button;
}

static bool insert_item(libcocoa_ref button, size_t index, NSInteger count, const char *title)
{
    if (index > (size_t)count || count == LONG_MAX) {
        return false;
    }
    ptrdiff_t selected = libcocoa_popup_button_selected_index(button);
    id menu = ((id (*)(id, SEL))objc_msgSend)((id)button, sel_registerName("menu"));
    if (!menu || !insert_choice(menu, (NSInteger)index, title)) {
        return false;
    }
    ptrdiff_t desired = count ? selected : 0;
    if (selected >= 0 && (size_t)selected >= index) {
        ++desired;
    }
    if (libcocoa_popup_button_selected_index(button) != desired) {
        libcocoa_popup_button_select(button, desired);
    }
    return true;
}

bool libcocoa_popup_button_append(libcocoa_ref button, const char *title)
{
    if (!is_popup_button(button)) return false;
    NSInteger count = ((NSInteger (*)(id, SEL))objc_msgSend)((id)button, sel_registerName("numberOfItems"));
    return insert_item(button, (size_t)count, count, title);
}

bool libcocoa_popup_button_insert(libcocoa_ref button, size_t index, const char *title)
{
    if (!is_popup_button(button)) return false;
    NSInteger count = ((NSInteger (*)(id, SEL))objc_msgSend)((id)button, sel_registerName("numberOfItems"));
    return insert_item(button, index, count, title);
}

ptrdiff_t libcocoa_popup_button_selected_index(libcocoa_ref button)
{
    return button ? ((NSInteger (*)(id, SEL))objc_msgSend)((id)button, sel_registerName("indexOfSelectedItem")) : -1;
}

const char *libcocoa_popup_button_selected_title(libcocoa_ref button)
{
    id title = ((id (*)(id, SEL))objc_msgSend)((id)button, sel_registerName("titleOfSelectedItem"));
    return NSString_UTF8String(title);
}

bool libcocoa_popup_button_select(libcocoa_ref button, ptrdiff_t index)
{
    if (!button || index < -1) {
        return false;
    }
    NSInteger count = ((NSInteger (*)(id, SEL))objc_msgSend)((id)button, sel_registerName("numberOfItems"));
    if (index >= count) {
        return false;
    }
    if (index == -1) {
        ((void (*)(id, SEL, id))objc_msgSend)((id)button, sel_registerName("selectItem:"), nil);
    } else {
        ((void (*)(id, SEL, NSInteger))objc_msgSend)((id)button, sel_registerName("selectItemAtIndex:"), index);
    }
    return true;
}

static id popup_item_at(libcocoa_ref button, size_t index)
{
    if (!is_popup_button(button)) return nil;
    NSInteger count = ((NSInteger (*)(id, SEL))objc_msgSend)((id)button, sel_registerName("numberOfItems"));
    if (index >= (size_t)count) return nil;
    return ((id (*)(id, SEL, NSInteger))objc_msgSend)((id)button, sel_registerName("itemAtIndex:"), (NSInteger)index);
}

bool libcocoa_popup_button_remove(libcocoa_ref button, size_t index)
{
    if (!popup_item_at(button, index)) return false;
    id native = (id)button;
    ptrdiff_t selected = libcocoa_popup_button_selected_index(button);
    ((void (*)(id, SEL, NSInteger))objc_msgSend)(native, sel_registerName("removeItemAtIndex:"), (NSInteger)index);
    NSInteger count = ((NSInteger (*)(id, SEL))objc_msgSend)(native, sel_registerName("numberOfItems"));
    if (selected == (ptrdiff_t)index && selected == count) {
        --selected;
    } else if (selected > (ptrdiff_t)index) {
        --selected;
    }
    if (libcocoa_popup_button_selected_index(button) != selected) libcocoa_popup_button_select(button, selected);
    return true;
}

bool libcocoa_popup_button_set_item_enabled(libcocoa_ref button, size_t index, bool enabled)
{
    id item = popup_item_at(button, index);
    if (!item) return false;
    ((void (*)(id, SEL, BOOL))objc_msgSend)(item, sel_registerName("setEnabled:"), enabled);
    return true;
}

bool libcocoa_popup_button_set_item_title(libcocoa_ref button, size_t index, const char *title)
{
    id item = popup_item_at(button, index);
    id text = item && title ? NSString_stringWithUTF8String(title) : nil;
    if (!text) return false;
    ((void (*)(id, SEL, id))objc_msgSend)(item, sel_registerName("setTitle:"), text);
    ((void (*)(id, SEL))objc_msgSend)((id)button, sel_registerName("synchronizeTitleAndSelectedItem"));
    return true;
}

bool libcocoa_popup_button_set_callback(libcocoa_ref button, libcocoa_callback callback, void *context)
{
    return is_popup_button(button) && libcocoa_control_bind_action(button, callback, context);
}

bool libcocoa_popup_button_set_item_tooltip(libcocoa_ref button, size_t index, const char *tooltip)
{
    id item = popup_item_at(button, index);
    if (!item) {
        return false;
    }
    id text = tooltip ? NSString_stringWithUTF8String(tooltip) : nil;
    if (tooltip && !text) {
        return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)(item, sel_registerName("setToolTip:"), text);
    return true;
}

bool libcocoa_popup_button_set_item_tag(libcocoa_ref button, size_t index, long tag)
{
    id item = popup_item_at(button, index);
    if (!item) {
        return false;
    }
    ((void (*)(id, SEL, NSInteger))objc_msgSend)(item, sel_registerName("setTag:"), (NSInteger)tag);
    return true;
}

bool libcocoa_popup_button_select_tag(libcocoa_ref button, long tag)
{
    if (!is_popup_button(button)) {
        return false;
    }
    NSInteger index = ((NSInteger (*)(id, SEL, NSInteger))objc_msgSend)(
        (id)button, sel_registerName("indexOfItemWithTag:"), (NSInteger)tag);
    return index >= 0 && libcocoa_popup_button_select(button, index);
}

bool libcocoa_popup_button_selected_tag(libcocoa_ref button, long *tag)
{
    if (!tag || !is_popup_button(button)) {
        return false;
    }
    id item = ((id (*)(id, SEL))objc_msgSend)((id)button, sel_registerName("selectedItem"));
    if (!item) {
        return false;
    }
    *tag = ((NSInteger (*)(id, SEL))objc_msgSend)(item, sel_registerName("tag"));
    return true;
}

bool libcocoa_popup_button_set_item_hidden(libcocoa_ref button, size_t index, bool hidden)
{
    id item = popup_item_at(button, index);
    if (!item) {
        return false;
    }
    ((void (*)(id, SEL, BOOL))objc_msgSend)(item, sel_registerName("setHidden:"), hidden);
    return true;
}

bool libcocoa_popup_button_set_preferred_edge(libcocoa_ref button, libcocoa_popup_edge edge)
{
    if (!is_popup_button(button)) {
        return false;
    }
    NSUInteger native;
    switch (edge) {
        case LIBCOCOA_POPUP_EDGE_LEFT: native = CGRectMinXEdge; break;
        case LIBCOCOA_POPUP_EDGE_BOTTOM: native = CGRectMinYEdge; break;
        case LIBCOCOA_POPUP_EDGE_RIGHT: native = CGRectMaxXEdge; break;
        case LIBCOCOA_POPUP_EDGE_TOP: native = CGRectMaxYEdge; break;
        default: return false;
    }
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)((id)button, sel_registerName("setPreferredEdge:"), native);
    return true;
}
