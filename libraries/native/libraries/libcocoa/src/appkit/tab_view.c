#include "libcocoa/tab_view.h"
#include "libcocoa/common/types.h"
#include "libcocoa/views.h"

#include <limits.h>

static char selection_key;
static char removal_key;

typedef struct {
    libcocoa_tab_selection_callback callback;
    void *context;
    id last_item; // Borrowed from the tab view while selected.
} TabSelection;

static bool is_tab_view(libcocoa_ref tabs)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)((id)tabs, sel_registerName("isKindOfClass:"),
        objc_getClass("NSTabView"));
}

static id selected_tab_item(id tabs)
{
    return ((id (*)(id, SEL))objc_msgSend)(tabs, sel_registerName("selectedTabViewItem"));
}

static void report_tab_selection(id owner, id tabs, id item)
{
    TabSelection *selection = object_getIndexedIvars(owner);
    if (selection->last_item == item) return;
    selection->last_item = item;
    if (!item) return;

    NSInteger index = ((NSInteger (*)(id, SEL, id))objc_msgSend)(tabs, sel_registerName("indexOfTabViewItem:"), item);
    if (index >= 0) selection->callback(selection->context, (size_t)index);
}

static void did_select_tab(id delegate, SEL command, id tabs, id item)
{
    (void)command;
    if (!objc_getAssociatedObject(tabs, &removal_key)) report_tab_selection(delegate, tabs, item);
}

static Class selection_delegate_class(void)
{
    static Class cls;
    if (cls) return cls;
    Class candidate = objc_allocateClassPair(objc_getClass("NSObject"), "LibcocoaTabSelectionDelegate", 0);
    if (!candidate) return Nil;
    if (!class_addMethod(candidate, sel_registerName("tabView:didSelectTabViewItem:"), (IMP)did_select_tab, "v@:@@")) {
        objc_disposeClassPair(candidate);
        return Nil;
    }
    objc_registerClassPair(candidate);
    cls = candidate;
    return cls;
}

static id make_items(const libcocoa_tab *tabs, size_t count)
{
    id items = ((id (*)(Class, SEL, NSUInteger))objc_msgSend)(objc_getClass("NSMutableArray"),
        sel_registerName("arrayWithCapacity:"), count);
    CFMutableSetRef views = CFSetCreateMutable(NULL, 0, NULL);
    if (!items || !views) {
        if (views) CFRelease(views);
        return nil;
    }

    Class view_class = objc_getClass("NSView");
    Class item_class = objc_getClass("NSTabViewItem");
    size_t index = 0;
    for (; index < count; ++index) {
        const libcocoa_tab *tab = &tabs[index];
        id view = (id)tab->view;
        if (!tab->title || !((BOOL (*)(id, SEL, Class))objc_msgSend)(
                view, sel_registerName("isKindOfClass:"), view_class) ||
            libcocoa_view_parent(tab->view) || CFSetContainsValue(views, view)) {
            break;
        }
        id title = (id)libcocoa_string_from_utf8(tab->title);
        if (!title) {
            break;
        }
        id item = ((id (*)(Class, SEL))objc_msgSend)(item_class, sel_registerName("alloc"));
        item = ((id (*)(id, SEL, id))objc_msgSend)(item, sel_registerName("initWithIdentifier:"), nil);
        if (!item) {
            break;
        }
        ((void (*)(id, SEL, id))objc_msgSend)(item, sel_registerName("setLabel:"), title);
        ((void (*)(id, SEL, id))objc_msgSend)(items, sel_registerName("addObject:"), item);
        libcocoa_release((libcocoa_ref)item);
        CFSetAddValue(views, view);
    }
    CFRelease(views);
    return index == count ? items : nil;
}

libcocoa_ref libcocoa_tab_view_create(const libcocoa_tab *tabs, size_t count)
{
    if ((!tabs && count) || count > LONG_MAX) {
        return NULL;
    }
    id items = make_items(tabs, count);
    if (!items) {
        return NULL;
    }
    id view = ((id (*)(Class, SEL))objc_msgSend)(objc_getClass("NSTabView"), sel_registerName("alloc"));
    view = ((id (*)(id, SEL, CGRect))objc_msgSend)(view, sel_registerName("initWithFrame:"), CGRectZero);
    if (!view) {
        return NULL;
    }
    for (size_t index = 0; index < count; ++index) {
        id item = (id)libcocoa_array_at((libcocoa_ref)items, index);
        ((void (*)(id, SEL, id))objc_msgSend)(item, sel_registerName("setView:"), (id)tabs[index].view);
        ((void (*)(id, SEL, id))objc_msgSend)(view, sel_registerName("addTabViewItem:"), item);
    }
    if (count) {
        libcocoa_tab_view_select((libcocoa_ref)view, 0);
    }
    return (libcocoa_ref)view;
}

bool libcocoa_tab_view_set_position(libcocoa_ref tabs, libcocoa_tab_position position)
{
    SEL set = sel_registerName("setTabPosition:");
    if (!is_tab_view(tabs) || position < LIBCOCOA_TAB_POSITION_TOP || position > LIBCOCOA_TAB_POSITION_RIGHT ||
        !class_getInstanceMethod(object_getClass((id)tabs), set)) {
        return false;
    }
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)((id)tabs, set, position);
    return true;
}

bool libcocoa_tab_view_set_truncates_labels(libcocoa_ref tabs, bool truncates)
{
    if (!is_tab_view(tabs)) return false;
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)tabs, sel_registerName("setAllowsTruncatedLabels:"), truncates);
    return true;
}

bool libcocoa_tab_view_set_size(libcocoa_ref tabs, libcocoa_control_size size)
{
    if (!is_tab_view(tabs) || size < LIBCOCOA_CONTROL_SIZE_REGULAR || size > LIBCOCOA_CONTROL_SIZE_MINI) {
        return false;
    }
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)((id)tabs, sel_registerName("setControlSize:"), (NSUInteger)size);
    return true;
}

ptrdiff_t libcocoa_tab_view_selected_index(libcocoa_ref tabs)
{
    id item = selected_tab_item((id)tabs);
    return item ? ((NSInteger (*)(id, SEL, id))objc_msgSend)(
        (id)tabs, sel_registerName("indexOfTabViewItem:"), item) : -1;
}

static id tab_item_at(id tabs, size_t index)
{
    return ((id (*)(id, SEL, NSInteger))objc_msgSend)(tabs, sel_registerName("tabViewItemAtIndex:"), (NSInteger)index);
}

bool libcocoa_tab_view_append(libcocoa_ref tabs, libcocoa_tab tab)
{
    id view = (id)tabs;
    id content = (id)tab.view;
    if (!is_tab_view(tabs) || !((BOOL (*)(id, SEL, Class))objc_msgSend)(
            content, sel_registerName("isKindOfClass:"), objc_getClass("NSView")) ||
        content == view || ((BOOL (*)(id, SEL, id))objc_msgSend)(view, sel_registerName("isDescendantOf:"), content)) {
        return false;
    }
    NSInteger count = ((NSInteger (*)(id, SEL))objc_msgSend)(view, sel_registerName("numberOfTabViewItems"));
    for (NSInteger index = 0; index < count; ++index) {
        id item = tab_item_at(view, (size_t)index);
        if (((id (*)(id, SEL))objc_msgSend)(item, sel_registerName("view")) == (id)tab.view) return false;
    }
    id items = make_items(&tab, 1);
    if (!items) return false;
    id item = (id)libcocoa_array_at((libcocoa_ref)items, 0);
    ((void (*)(id, SEL, id))objc_msgSend)(item, sel_registerName("setView:"), (id)tab.view);
    ((void (*)(id, SEL, id))objc_msgSend)(view, sel_registerName("addTabViewItem:"), item);
    if (!count && libcocoa_tab_view_selected_index(tabs) < 0) {
        libcocoa_tab_view_select(tabs, 0);
    }
    return true;
}

bool libcocoa_tab_view_remove(libcocoa_ref tabs, size_t index)
{
    if (!is_tab_view(tabs)) return false;
    id view = (id)tabs;
    NSInteger count = ((NSInteger (*)(id, SEL))objc_msgSend)(view, sel_registerName("numberOfTabViewItems"));
    if (index >= (size_t)count) return false;
    id item = tab_item_at(view, index);
    // AppKit can select a replacement while the item indexes are still changing.
    bool already_removing = objc_getAssociatedObject(view, &removal_key) != nil;
    if (!already_removing) {
        objc_setAssociatedObject(view, &removal_key, (id)kCFBooleanTrue, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    }
    ((void (*)(id, SEL, id))objc_msgSend)(view, sel_registerName("removeTabViewItem:"), item);
    if (already_removing) return true;
    objc_setAssociatedObject(view, &removal_key, nil, OBJC_ASSOCIATION_RETAIN_NONATOMIC);

    id owner = objc_getAssociatedObject(view, &selection_key);
    if (owner && owner == ((id (*)(id, SEL))objc_msgSend)(view, sel_registerName("delegate"))) {
        report_tab_selection(owner, view, selected_tab_item(view));
    }
    return true;
}

bool libcocoa_tab_view_select(libcocoa_ref tabs, size_t index)
{
    NSInteger count = ((NSInteger (*)(id, SEL))objc_msgSend)((id)tabs, sel_registerName("numberOfTabViewItems"));
    if (index >= (size_t)count) {
        return false;
    }
    ((void (*)(id, SEL, NSInteger))objc_msgSend)((id)tabs, sel_registerName("selectTabViewItemAtIndex:"), (NSInteger)index);
    return true;
}

bool libcocoa_tab_view_set_title(libcocoa_ref tabs, size_t index, const char *title)
{
    if (!title || !is_tab_view(tabs)) return false;
    id view = (id)tabs;
    NSInteger count = ((NSInteger (*)(id, SEL))objc_msgSend)(view, sel_registerName("numberOfTabViewItems"));
    if (index >= (size_t)count) return false;
    id text = (id)libcocoa_string_from_utf8(title);
    if (!text) return false;
    id item = tab_item_at(view, index);
    ((void (*)(id, SEL, id))objc_msgSend)(item, sel_registerName("setLabel:"), text);
    ((void (*)(id, SEL, BOOL))objc_msgSend)(view, sel_registerName("setNeedsDisplay:"), YES);
    return true;
}

bool libcocoa_tab_view_set_selection_callback(libcocoa_ref tabs, libcocoa_tab_selection_callback callback,
                                             void *context)
{
    if (!is_tab_view(tabs)) return false;
    id view = (id)tabs;
    id owner = objc_getAssociatedObject(view, &selection_key);
    id delegate = ((id (*)(id, SEL))objc_msgSend)(view, sel_registerName("delegate"));
    SEL set_delegate = sel_registerName("setDelegate:");
    if (!callback) {
        if (owner && delegate == owner) {
            ((void (*)(id, SEL, id))objc_msgSend)(view, set_delegate, nil);
        }
        objc_setAssociatedObject(view, &selection_key, nil, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
        return true;
    }
    if (delegate && delegate != owner) return false;
    if (!owner) {
        Class cls = selection_delegate_class();
        owner = cls ? class_createInstance(cls, sizeof(TabSelection)) : nil;
        if (!owner) return false;
        objc_setAssociatedObject(view, &selection_key, owner, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
        libcocoa_release((libcocoa_ref)owner);
    }
    TabSelection *selection = object_getIndexedIvars(owner);
    *selection = (TabSelection){callback, context, selected_tab_item(view)};
    ((void (*)(id, SEL, id))objc_msgSend)(view, set_delegate, owner);
    return true;
}
