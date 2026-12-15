#include "libcocoa/popover.h"
#include "libcocoa/common/types.h"
#include "libcocoa/views.h"
#include "libcocoa/windows.h"

#include <math.h>

static bool is_kind_of(libcocoa_ref object, const char *name)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)(
        (id)object, sel_registerName("isKindOfClass:"), objc_getClass(name));
}

static id new_object(const char *name)
{
    return ((id (*)(Class, SEL))objc_msgSend)(objc_getClass(name), sel_registerName("new"));
}

static bool valid_size(double width, double height)
{
    return isfinite(width) && isfinite(height) && width > 0 && height > 0;
}

static id content_controller(libcocoa_ref content)
{
    if (!is_kind_of(content, "NSView") || libcocoa_view_parent(content)) {
        return nil;
    }
    id controller = new_object("NSViewController");
    ((void (*)(id, SEL, id))objc_msgSend)(controller, sel_registerName("setView:"), (id)content);
    return controller;
}

libcocoa_ref libcocoa_popover_create(libcocoa_ref content, double width, double height)
{
    if (!valid_size(width, height)) {
        return NULL;
    }
    id popover = new_object("NSPopover");
    id controller = content_controller(content);
    if (!popover || !controller) {
        libcocoa_release((libcocoa_ref)popover);
        libcocoa_release((libcocoa_ref)controller);
        return NULL;
    }
    ((void (*)(id, SEL, id))objc_msgSend)(popover, sel_registerName("setContentViewController:"), controller);
    libcocoa_release((libcocoa_ref)controller);

    libcocoa_popover_set_behavior((libcocoa_ref)popover, LIBCOCOA_POPOVER_TRANSIENT);
    libcocoa_popover_set_content_size((libcocoa_ref)popover, width, height);
    return (libcocoa_ref)popover;
}

bool libcocoa_popover_set_content_size(libcocoa_ref popover, double width, double height)
{
    if (!is_kind_of(popover, "NSPopover") || !valid_size(width, height)) {
        return false;
    }
    ((void (*)(id, SEL, CGSize))objc_msgSend)((id)popover,
        sel_registerName("setContentSize:"), CGSizeMake(width, height));
    return true;
}

bool libcocoa_popover_set_content(libcocoa_ref popover, libcocoa_ref content)
{
    if (!is_kind_of(popover, "NSPopover") || libcocoa_popover_is_shown(popover) || !content) {
        return false;
    }
    id (*get_object)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    SEL property = sel_registerName("contentViewController");
    id old_controller = get_object((id)popover, property);
    if (old_controller && get_object(old_controller, sel_registerName("view")) == (id)content) {
        return true;
    }

    if (!is_kind_of(content, "NSView") || get_object((id)content, sel_registerName("window")) ||
        is_kind_of((libcocoa_ref)get_object((id)content, sel_registerName("nextResponder")), "NSViewController")) {
        return false;
    }
    id controller = content_controller(content);
    if (!controller) {
        return false;
    }
    CGSize size = ((CGSize (*)(id, SEL))objc_msgSend)((id)popover, sel_registerName("contentSize"));
    ((void (*)(id, SEL, id))objc_msgSend)((id)popover,
        sel_registerName("setContentViewController:"), controller);
    libcocoa_release((libcocoa_ref)controller);
    if (valid_size(size.width, size.height)) {
        libcocoa_popover_set_content_size(popover, size.width, size.height);
    }
    return true;
}

bool libcocoa_popover_set_behavior(libcocoa_ref popover, libcocoa_popover_behavior behavior)
{
    if (!is_kind_of(popover, "NSPopover") || behavior < LIBCOCOA_POPOVER_APPLICATION_DEFINED ||
        behavior > LIBCOCOA_POPOVER_SEMITRANSIENT) {
        return false;
    }
    /* libcocoa_popover_behavior values match NSPopoverBehavior. */
    ((void (*)(id, SEL, NSInteger))objc_msgSend)((id)popover, sel_registerName("setBehavior:"), (NSInteger)behavior);
    return true;
}

bool libcocoa_popover_set_animates(libcocoa_ref popover, bool animates)
{
    if (!is_kind_of(popover, "NSPopover")) return false;
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)popover, sel_registerName("setAnimates:"), animates);
    return true;
}

bool libcocoa_popover_show(libcocoa_ref popover, libcocoa_ref anchor)
{
    return libcocoa_popover_show_at_edge(popover, anchor, LIBCOCOA_POPOVER_RIGHT);
}

static bool show_at_rect(libcocoa_ref popover, libcocoa_ref anchor, libcocoa_popover_edge edge, CGRect rect)
{
    if (!is_kind_of(popover, "NSPopover") || !is_kind_of(anchor, "NSView") ||
        edge < LIBCOCOA_POPOVER_LEFT || edge > LIBCOCOA_POPOVER_ABOVE) {
        return false;
    }
    id window = ((id (*)(id, SEL))objc_msgSend)((id)anchor, sel_registerName("window"));
    if (!libcocoa_window_visible((libcocoa_ref)window) ||
        ((BOOL (*)(id, SEL))objc_msgSend)((id)anchor, sel_registerName("isHiddenOrHasHiddenAncestor"))) {
        return false;
    }
    NSInteger behavior = ((NSInteger (*)(id, SEL))objc_msgSend)((id)popover, sel_registerName("behavior"));
    if (behavior == LIBCOCOA_POPOVER_SEMITRANSIENT && libcocoa_window_parent((libcocoa_ref)window)) {
        return false;
    }
    NSUInteger preferred = (NSUInteger)edge;
    BOOL flipped = ((BOOL (*)(id, SEL))objc_msgSend)((id)anchor, sel_registerName("isFlipped"));
    if (flipped && edge == LIBCOCOA_POPOVER_BELOW) preferred = CGRectMaxYEdge;
    if (flipped && edge == LIBCOCOA_POPOVER_ABOVE) preferred = CGRectMinYEdge;
    ((void (*)(id, SEL, CGRect, id, NSUInteger))objc_msgSend)((id)popover,
        sel_registerName("showRelativeToRect:ofView:preferredEdge:"), rect, (id)anchor, preferred);
    return libcocoa_popover_is_shown(popover);
}

bool libcocoa_popover_show_at_edge(libcocoa_ref popover, libcocoa_ref anchor, libcocoa_popover_edge edge)
{
    return show_at_rect(popover, anchor, edge, CGRectZero);
}

bool libcocoa_popover_show_relative_to_rect(libcocoa_ref popover, libcocoa_ref anchor, libcocoa_popover_edge edge,
                                          double x, double y, double width, double height)
{
    if (!isfinite(x) || !isfinite(y) || !valid_size(width, height) ||
        !isfinite(x + width) || !isfinite(y + height)) {
        return false;
    }
    return show_at_rect(popover, anchor, edge, CGRectMake(x, y, width, height));
}

bool libcocoa_popover_is_shown(libcocoa_ref popover)
{
    return ((BOOL (*)(id, SEL))objc_msgSend)((id)popover, sel_registerName("isShown"));
}

void libcocoa_popover_close(libcocoa_ref popover)
{
    ((void (*)(id, SEL))objc_msgSend)((id)popover, sel_registerName("close"));
}
