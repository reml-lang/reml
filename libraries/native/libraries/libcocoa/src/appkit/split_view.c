#include "libcocoa/split_view.h"
#include "libcocoa/common/types.h"
#include "libcocoa/views.h"

#include <math.h>

static bool is_split_view(libcocoa_ref view)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)((id)view, sel_registerName("isKindOfClass:"),
        objc_getClass("NSSplitView"));
}

static bool detached_view(libcocoa_ref view)
{
    Class cls = objc_getClass("NSView");
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)((id)view, sel_registerName("isKindOfClass:"), cls) &&
        !libcocoa_view_parent(view);
}

libcocoa_ref libcocoa_split_view_create(libcocoa_ref first, libcocoa_ref second, bool side_by_side)
{
    if (first == second || !detached_view(first) || !detached_view(second)) {
        return NULL;
    }
    Class cls = objc_getClass("NSSplitView");
    SEL add_pane = sel_registerName("addArrangedSubview:");
    if (!class_getInstanceMethod(cls, add_pane)) {
        return NULL;
    }

    id split = ((id (*)(Class, SEL))objc_msgSend)(cls, sel_registerName("alloc"));
    split = ((id (*)(id, SEL, CGRect))objc_msgSend)(split, sel_registerName("initWithFrame:"), CGRectMake(0, 0, 320, 200));
    ((void (*)(id, SEL, BOOL))objc_msgSend)(split, sel_registerName("setVertical:"), side_by_side);
    libcocoa_split_view_set_divider_style((libcocoa_ref)split, LIBCOCOA_SPLIT_DIVIDER_THIN);
    ((void (*)(id, SEL, id))objc_msgSend)(split, add_pane, (id)first);
    ((void (*)(id, SEL, id))objc_msgSend)(split, add_pane, (id)second);
    libcocoa_split_view_set_divider_fraction((libcocoa_ref)split, 0.5);
    return (libcocoa_ref)split;
}

bool libcocoa_split_view_set_side_by_side(libcocoa_ref split_view, bool side_by_side)
{
    if (!is_split_view(split_view) ||
        !class_getInstanceMethod(object_getClass((id)split_view), sel_registerName("arrangedSubviews"))) {
        return false;
    }
    id split = (id)split_view;
    BOOL vertical = ((BOOL (*)(id, SEL))objc_msgSend)(split, sel_registerName("isVertical"));
    if ((bool)vertical == side_by_side) return true;

    double fraction = libcocoa_split_view_divider_fraction(split_view);
    ((void (*)(id, SEL, BOOL))objc_msgSend)(split, sel_registerName("setVertical:"), side_by_side);
    ((void (*)(id, SEL))objc_msgSend)(split, sel_registerName("adjustSubviews"));
    if (isfinite(fraction)) libcocoa_split_view_set_divider_fraction(split_view, fraction);
    return true;
}

bool libcocoa_split_view_set_divider_style(libcocoa_ref split_view, libcocoa_split_divider_style style)
{
    NSInteger native;
    switch (style) {
        case LIBCOCOA_SPLIT_DIVIDER_THIN: native = 2; break;
        case LIBCOCOA_SPLIT_DIVIDER_THICK: native = 1; break;
        case LIBCOCOA_SPLIT_DIVIDER_PANE: native = 3; break;
        default: return false;
    }
    if (!is_split_view(split_view)) return false;
    ((void (*)(id, SEL, NSInteger))objc_msgSend)((id)split_view, sel_registerName("setDividerStyle:"), native);
    return true;
}

static libcocoa_ref arranged_panes(id split)
{
    SEL selector = sel_registerName("arrangedSubviews");
    return class_getInstanceMethod(object_getClass(split), selector)
        ? (libcocoa_ref)((id (*)(id, SEL))objc_msgSend)(split, selector) : NULL;
}

static bool divider_range(id split, CGFloat *minimum, CGFloat *maximum)
{
    if (libcocoa_array_count(arranged_panes(split)) != 2) {
        return false;
    }
    ((void (*)(id, SEL))objc_msgSend)(split, sel_registerName("adjustSubviews"));
    *minimum = ((CGFloat (*)(id, SEL, NSInteger))objc_msgSend)(
        split, sel_registerName("minPossiblePositionOfDividerAtIndex:"), 0);
    *maximum = ((CGFloat (*)(id, SEL, NSInteger))objc_msgSend)(
        split, sel_registerName("maxPossiblePositionOfDividerAtIndex:"), 0);
    return isfinite(*minimum) && isfinite(*maximum) && *maximum > *minimum;
}

bool libcocoa_split_view_set_holding_priority(libcocoa_ref split_view, size_t pane, float priority)
{
    SEL set = sel_registerName("setHoldingPriority:forSubviewAtIndex:");
    if (!is_split_view(split_view) || !isfinite(priority) || priority < 1 || priority > 1000 ||
        !class_getInstanceMethod(object_getClass((id)split_view), set)) {
        return false;
    }

    SEL items = sel_registerName("arrangedSubviews");
    if (!class_getInstanceMethod(object_getClass((id)split_view), items)) {
        items = sel_registerName("subviews");
    }
    id panes = ((id (*)(id, SEL))objc_msgSend)((id)split_view, items);
    if (pane >= ((NSUInteger (*)(id, SEL))objc_msgSend)(panes, sel_registerName("count"))) {
        return false;
    }
    ((void (*)(id, SEL, float, NSInteger))objc_msgSend)((id)split_view, set, priority, (NSInteger)pane);
    return true;
}

static void set_divider_position(id split, CGFloat position)
{
    ((void (*)(id, SEL, CGFloat, NSInteger))objc_msgSend)(
        split, sel_registerName("setPosition:ofDividerAtIndex:"), position, 0);
}

bool libcocoa_split_view_set_divider_fraction(libcocoa_ref split_view, double fraction)
{
    if (!is_split_view(split_view) || !isfinite(fraction) || fraction < 0 || fraction > 1) {
        return false;
    }
    id split = (id)split_view;
    CGFloat minimum, maximum;
    if (!divider_range(split, &minimum, &maximum)) {
        return false;
    }
    set_divider_position(split, minimum + fraction * (maximum - minimum));
    return true;
}

double libcocoa_split_view_divider_fraction(libcocoa_ref split_view)
{
    if (!is_split_view(split_view)) return NAN;
    id split = (id)split_view;
    CGFloat minimum, maximum;
    if (!divider_range(split, &minimum, &maximum)) return NAN;
    id first = (id)libcocoa_array_at(arranged_panes(split), 0);
    SEL frame = sel_registerName("frame");
#if defined(__x86_64__)
    CGRect area = ((CGRect (*)(id, SEL))objc_msgSend_stret)(first, frame);
#else
    CGRect area = ((CGRect (*)(id, SEL))objc_msgSend)(first, frame);
#endif
    BOOL vertical = ((BOOL (*)(id, SEL))objc_msgSend)(split, sel_registerName("isVertical"));
    CGFloat position = vertical ? CGRectGetMaxX(area) : CGRectGetMaxY(area);
    return fmin(1, fmax(0, (position - minimum) / (maximum - minimum)));
}

bool libcocoa_split_view_set_autosave_name(libcocoa_ref split_view, const char *name)
{
    id split = (id)split_view;
    if (!is_split_view(split_view)) {
        return false;
    }
    libcocoa_ref value = name && *name ? libcocoa_string_from_utf8(name) : NULL;
    if (name && *name && !value) {
        return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)(split, sel_registerName("setAutosaveName:"), (id)value);
    return true;
}

bool libcocoa_split_view_get_pane_collapsed(libcocoa_ref split_view, size_t pane, bool *collapsed)
{
    if (!collapsed || !is_split_view(split_view)) {
        return false;
    }
    libcocoa_ref panes = arranged_panes((id)split_view);
    if (pane >= libcocoa_array_count(panes)) {
        return false;
    }
    id view = (id)libcocoa_array_at(panes, pane);
    *collapsed = ((BOOL (*)(id, SEL, id))objc_msgSend)(
        (id)split_view, sel_registerName("isSubviewCollapsed:"), view);
    return true;
}

bool libcocoa_split_view_set_divider_position(libcocoa_ref split_view, double points)
{
    CGFloat minimum, maximum;
    if (!isfinite(points) || !is_split_view(split_view) ||
        !divider_range((id)split_view, &minimum, &maximum) || points < minimum || points > maximum) {
        return false;
    }
    set_divider_position((id)split_view, points);
    return true;
}

bool libcocoa_split_view_get_divider_range(libcocoa_ref split_view, libcocoa_split_divider_range *range)
{
    CGFloat minimum, maximum;
    if (!range || !is_split_view(split_view) || !divider_range((id)split_view, &minimum, &maximum)) {
        return false;
    }
    *range = (libcocoa_split_divider_range){minimum, maximum};
    return true;
}
