#include "libcocoa/scroll_view.h"
#include "libcocoa/common/types.h"
#include "libcocoa/views.h"
#include "color_internal.h"

#include <math.h>

static bool is_kind_of(libcocoa_ref view, const char *class_name)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)(
        (id)view, sel_registerName("isKindOfClass:"), objc_getClass(class_name));
}

typedef struct { CGFloat top, left, bottom, right; } EdgeInsets;

static bool valid_insets(double top, double left, double bottom, double right)
{
    return top >= 0 && left >= 0 && bottom >= 0 && right >= 0 &&
           isfinite(top + bottom) && isfinite(left + right);
}

libcocoa_ref libcocoa_scroll_view_create(libcocoa_ref document, bool horizontal, bool vertical)
{
    if (!is_kind_of(document, "NSView") || libcocoa_view_parent(document)) {
        return NULL;
    }
    id scroll = ((id (*)(Class, SEL))objc_msgSend)(objc_getClass("NSScrollView"), sel_registerName("alloc"));
    scroll = ((id (*)(id, SEL, CGRect))objc_msgSend)(scroll, sel_registerName("initWithFrame:"),
        CGRectMake(0, 0, 320, 200));
    libcocoa_scroll_view_set_scrollers((libcocoa_ref)scroll, horizontal, vertical);
    ((void (*)(id, SEL, id))objc_msgSend)(scroll, sel_registerName("setDocumentView:"), (id)document);
    return (libcocoa_ref)scroll;
}

bool libcocoa_scroll_view_set_scrollers(libcocoa_ref scroll, bool horizontal, bool vertical)
{
    if (!is_kind_of(scroll, "NSScrollView")) return false;
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)scroll, sel_registerName("setHasHorizontalScroller:"), horizontal);
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)scroll, sel_registerName("setHasVerticalScroller:"), vertical);
    return true;
}

bool libcocoa_scroll_view_set_scroller_style(libcocoa_ref scroll, libcocoa_scroll_style style)
{
    SEL set = sel_registerName("setScrollerStyle:");
    if ((style != LIBCOCOA_SCROLL_STYLE_LEGACY && style != LIBCOCOA_SCROLL_STYLE_OVERLAY) ||
        !is_kind_of(scroll, "NSScrollView") || !class_getInstanceMethod(object_getClass((id)scroll), set)) {
        return false;
    }
    ((void (*)(id, SEL, NSInteger))objc_msgSend)((id)scroll, set, style);
    return true;
}

bool libcocoa_scroll_view_set_scroller_insets(libcocoa_ref scroll, double top, double left,
                                             double bottom, double right)
{
    SEL set = sel_registerName("setScrollerInsets:");
    if (!valid_insets(top, left, bottom, right) || !is_kind_of(scroll, "NSScrollView") ||
        !class_getInstanceMethod(object_getClass((id)scroll), set)) {
        return false;
    }
    ((void (*)(id, SEL, EdgeInsets))objc_msgSend)((id)scroll, set, (EdgeInsets){top, left, bottom, right});
    return true;
}

bool libcocoa_scroll_view_set_content_insets(libcocoa_ref scroll, double top, double left,
                                            double bottom, double right)
{
    SEL set = sel_registerName("setContentInsets:");
    SEL automatic = sel_registerName("setAutomaticallyAdjustsContentInsets:");
    if (!valid_insets(top, left, bottom, right) || !is_kind_of(scroll, "NSScrollView") ||
        !class_getInstanceMethod(object_getClass((id)scroll), set) ||
        !class_getInstanceMethod(object_getClass((id)scroll), automatic)) {
        return false;
    }
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)scroll, automatic, NO);
    ((void (*)(id, SEL, EdgeInsets))objc_msgSend)((id)scroll, set, (EdgeInsets){top, left, bottom, right});
    return true;
}

bool libcocoa_scroll_view_set_border(libcocoa_ref scroll, libcocoa_scroll_border border)
{
    if (!is_kind_of(scroll, "NSScrollView") || border < LIBCOCOA_SCROLL_BORDER_NONE ||
        border > LIBCOCOA_SCROLL_BORDER_GROOVE) {
        return false;
    }
    ((void (*)(id, SEL, unsigned long))objc_msgSend)((id)scroll, sel_registerName("setBorderType:"), border);
    return true;
}

bool libcocoa_scroll_view_set_autohides_scrollers(libcocoa_ref scroll, bool autohide)
{
    SEL set = sel_registerName("setAutohidesScrollers:");
    if (!is_kind_of(scroll, "NSScrollView") || !class_getInstanceMethod(object_getClass((id)scroll), set)) return false;
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)scroll, set, autohide);
    return true;
}

bool libcocoa_scroll_view_set_draws_background(libcocoa_ref scroll, bool draws_background)
{
    if (!is_kind_of(scroll, "NSScrollView")) return false;
    SEL set = sel_registerName("setDrawsBackground:");
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)scroll, set, draws_background);
    return true;
}

static CGRect scroll_rect_for(id object, SEL selector)
{
#if defined(__x86_64__)
    return ((CGRect (*)(id, SEL))objc_msgSend_stret)(object, selector);
#else
    return ((CGRect (*)(id, SEL))objc_msgSend)(object, selector);
#endif
}

bool libcocoa_scroll_view_get_visible_rect(libcocoa_ref scroll, libcocoa_scroll_rect *visible)
{
    if (!visible || !is_kind_of(scroll, "NSScrollView") ||
        !((id (*)(id, SEL))objc_msgSend)((id)scroll, sel_registerName("documentView"))) {
        return false;
    }
    CGRect rect = scroll_rect_for((id)scroll, sel_registerName("documentVisibleRect"));
    *visible = (libcocoa_scroll_rect){rect.origin.x, rect.origin.y, rect.size.width, rect.size.height};
    return true;
}

bool libcocoa_scroll_view_scroll_to(libcocoa_ref scroll, double x, double y)
{
    if (!isfinite(x) || !isfinite(y) || !is_kind_of(scroll, "NSScrollView")) return false;
    id document = ((id (*)(id, SEL))objc_msgSend)((id)scroll, sel_registerName("documentView"));
    if (!document) return false;
    ((void (*)(id, SEL, CGPoint))objc_msgSend)(document, sel_registerName("scrollPoint:"), CGPointMake(x, y));
    return true;
}

bool libcocoa_scroll_view_reveal(libcocoa_ref scroll, double x, double y, double width, double height)
{
    if (!isfinite(x) || !isfinite(y) || !isfinite(width) || !isfinite(height) ||
        width <= 0 || height <= 0 || !isfinite(x + width) || !isfinite(y + height) ||
        !is_kind_of(scroll, "NSScrollView")) {
        return false;
    }
    id document = ((id (*)(id, SEL))objc_msgSend)((id)scroll, sel_registerName("documentView"));
    return ((BOOL (*)(id, SEL, CGRect))objc_msgSend)(document,
        sel_registerName("scrollRectToVisible:"), CGRectMake(x, y, width, height));
}

static bool supports_magnification(libcocoa_ref scroll)
{
    return is_kind_of(scroll, "NSScrollView") &&
        class_getInstanceMethod(objc_getClass("NSScrollView"), sel_registerName("setMagnification:"));
}

static CGFloat get_factor(libcocoa_ref scroll, const char *selector)
{
    return ((CGFloat (*)(id, SEL))objc_msgSend)((id)scroll, sel_registerName(selector));
}

static void set_factor(libcocoa_ref scroll, const char *selector, CGFloat value)
{
    ((void (*)(id, SEL, CGFloat))objc_msgSend)((id)scroll, sel_registerName(selector), value);
}

bool libcocoa_scroll_view_enable_magnification(libcocoa_ref scroll, double minimum, double maximum)
{
    if (!isfinite(minimum) || !isfinite(maximum) || minimum <= 0 || maximum < minimum ||
        !supports_magnification(scroll)) {
        return false;
    }
    CGFloat previous = get_factor(scroll, "magnification");
    if (minimum > get_factor(scroll, "maxMagnification")) {
        set_factor(scroll, "setMaxMagnification:", maximum);
        set_factor(scroll, "setMinMagnification:", minimum);
    } else {
        set_factor(scroll, "setMinMagnification:", minimum);
        set_factor(scroll, "setMaxMagnification:", maximum);
    }
    CGFloat bounded = fmin(fmax(previous, minimum), maximum);
    if (get_factor(scroll, "magnification") != bounded) {
        set_factor(scroll, "setMagnification:", bounded);
    }
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)scroll, sel_registerName("setAllowsMagnification:"), YES);
    return true;
}

double libcocoa_scroll_view_magnification(libcocoa_ref scroll)
{
    return supports_magnification(scroll) ? get_factor(scroll, "magnification") : NAN;
}

static bool valid_factor(libcocoa_ref scroll, double factor)
{
    return isfinite(factor) && factor > 0 && supports_magnification(scroll) &&
        factor >= get_factor(scroll, "minMagnification") && factor <= get_factor(scroll, "maxMagnification");
}

bool libcocoa_scroll_view_set_magnification(libcocoa_ref scroll, double factor)
{
    if (!valid_factor(scroll, factor)) {
        return false;
    }
    set_factor(scroll, "setMagnification:", factor);
    return true;
}

bool libcocoa_scroll_view_set_line_scroll(libcocoa_ref scroll, double horizontal, double vertical)
{
    if (!is_kind_of(scroll, "NSScrollView") || !isfinite(horizontal) || !isfinite(vertical) ||
        horizontal <= 0 || vertical <= 0) {
        return false;
    }
    set_factor(scroll, "setHorizontalLineScroll:", horizontal);
    set_factor(scroll, "setVerticalLineScroll:", vertical);
    return true;
}

bool libcocoa_scroll_view_set_page_overlap(libcocoa_ref scroll, double horizontal, double vertical)
{
    if (!is_kind_of(scroll, "NSScrollView") || !isfinite(horizontal) || !isfinite(vertical) ||
        horizontal < 0 || vertical < 0) {
        return false;
    }
    set_factor(scroll, "setHorizontalPageScroll:", horizontal);
    set_factor(scroll, "setVerticalPageScroll:", vertical);
    return true;
}

bool libcocoa_scroll_view_set_magnification_at(libcocoa_ref scroll, double factor, double x, double y)
{
    SEL set = sel_registerName("setMagnification:centeredAtPoint:");
    if (!isfinite(x) || !isfinite(y) || !valid_factor(scroll, factor) ||
        !class_getInstanceMethod(object_getClass((id)scroll), set)) {
        return false;
    }
    id (*get_view)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    id document = get_view((id)scroll, sel_registerName("documentView"));
    if (!document) {
        return false;
    }
    id clip = get_view((id)scroll, sel_registerName("contentView"));
    CGPoint point = ((CGPoint (*)(id, SEL, CGPoint, id))objc_msgSend)(
        clip, sel_registerName("convertPoint:fromView:"), CGPointMake(x, y), document);
    if (!isfinite(point.x) || !isfinite(point.y)) {
        return false;
    }
    ((void (*)(id, SEL, CGFloat, CGPoint))objc_msgSend)((id)scroll, set, factor, point);
    return true;
}

bool libcocoa_scroll_view_magnify_to_fit(libcocoa_ref scroll, double x, double y, double width, double height)
{
    SEL set = sel_registerName("magnifyToFitRect:");
    if (!isfinite(x) || !isfinite(y) || !isfinite(width) || !isfinite(height) ||
        width <= 0 || height <= 0 || !isfinite(x + width) || !isfinite(y + height) ||
        !supports_magnification(scroll) || !class_getInstanceMethod(object_getClass((id)scroll), set)) {
        return false;
    }
    id (*get_view)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    id document = get_view((id)scroll, sel_registerName("documentView"));
    if (!document) {
        return false;
    }
    id clip = get_view((id)scroll, sel_registerName("contentView"));
    SEL convert = sel_registerName("convertRect:fromView:");
#if defined(__x86_64__)
    CGRect rect = ((CGRect (*)(id, SEL, CGRect, id))objc_msgSend_stret)(
        clip, convert, CGRectMake(x, y, width, height), document);
#else
    CGRect rect = ((CGRect (*)(id, SEL, CGRect, id))objc_msgSend)(
        clip, convert, CGRectMake(x, y, width, height), document);
#endif
    if (!isfinite(CGRectGetMaxX(rect)) || !isfinite(CGRectGetMaxY(rect)) ||
        !isfinite(rect.origin.x) || !isfinite(rect.origin.y) || rect.size.width <= 0 || rect.size.height <= 0) {
        return false;
    }
    ((void (*)(id, SEL, CGRect))objc_msgSend)((id)scroll, set, rect);
    return true;
}

bool libcocoa_scroll_view_set_magnification_gestures(libcocoa_ref scroll, bool allowed)
{
    if (!supports_magnification(scroll)) {
        return false;
    }
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)scroll, sel_registerName("setAllowsMagnification:"), allowed);
    return true;
}

bool libcocoa_scroll_view_set_predominant_axis(libcocoa_ref scroll, bool enabled)
{
    SEL set = sel_registerName("setUsesPredominantAxisScrolling:");
    if (!is_kind_of(scroll, "NSScrollView") || !class_getInstanceMethod(object_getClass((id)scroll), set)) {
        return false;
    }
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)scroll, set, enabled);
    return true;
}

bool libcocoa_scroll_view_set_background_color(libcocoa_ref scroll, const libcocoa_rgba *color)
{
    if (!is_kind_of(scroll, "NSScrollView")) {
        return false;
    }
    id background = color ? libcocoa_color_make_srgb(*color) :
        ((id (*)(Class, SEL))objc_msgSend)(objc_getClass("NSColor"), sel_registerName("textBackgroundColor"));
    if (!background) {
        return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)((id)scroll, sel_registerName("setBackgroundColor:"), background);
    return true;
}

bool libcocoa_scroll_view_set_knob_style(libcocoa_ref scroll, libcocoa_scroll_knob_style style)
{
    SEL set = sel_registerName("setScrollerKnobStyle:");
    if (style < LIBCOCOA_SCROLL_KNOB_DEFAULT || style > LIBCOCOA_SCROLL_KNOB_LIGHT ||
        !is_kind_of(scroll, "NSScrollView") || !class_getInstanceMethod(object_getClass((id)scroll), set)) {
        return false;
    }
    /* The libcocoa values match NSScrollerKnobStyle. */
    ((void (*)(id, SEL, NSInteger))objc_msgSend)((id)scroll, set, (NSInteger)style);
    return true;
}

bool libcocoa_scroll_view_set_document(libcocoa_ref scroll, libcocoa_ref document)
{
    if (!is_kind_of(scroll, "NSScrollView")) {
        return false;
    }
    id current = ((id (*)(id, SEL))objc_msgSend)((id)scroll, sel_registerName("documentView"));
    if (current == (id)document) {
        return true;
    }
    if (document && (!is_kind_of(document, "NSView") || libcocoa_view_parent(document) ||
        ((id (*)(id, SEL))objc_msgSend)((id)document, sel_registerName("window")) ||
        ((BOOL (*)(id, SEL, id))objc_msgSend)((id)scroll, sel_registerName("isDescendantOf:"), (id)document))) {
        return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)((id)scroll, sel_registerName("setDocumentView:"), (id)document);
    return true;
}

bool libcocoa_scroll_view_get_content_size(libcocoa_ref scroll, libcocoa_scroll_size *size)
{
    if (!size || !is_kind_of(scroll, "NSScrollView")) {
        return false;
    }
    CGSize content = ((CGSize (*)(id, SEL))objc_msgSend)((id)scroll, sel_registerName("contentSize"));
    *size = (libcocoa_scroll_size){content.width, content.height};
    return true;
}

bool libcocoa_scroll_view_go_to_edge(libcocoa_ref scroll, libcocoa_scroll_vertical_edge edge)
{
    libcocoa_scroll_rect visible;
    if ((edge != LIBCOCOA_SCROLL_TOP && edge != LIBCOCOA_SCROLL_BOTTOM) ||
        !libcocoa_scroll_view_get_visible_rect(scroll, &visible)) {
        return false;
    }
    id document = ((id (*)(id, SEL))objc_msgSend)((id)scroll, sel_registerName("documentView"));
    CGRect bounds = scroll_rect_for(document, sel_registerName("bounds"));
    bool flipped = ((BOOL (*)(id, SEL))objc_msgSend)(document, sel_registerName("isFlipped"));
    bool minimum = (edge == LIBCOCOA_SCROLL_TOP) == flipped;
    double y = minimum ? CGRectGetMinY(bounds) : fmax(CGRectGetMinY(bounds), CGRectGetMaxY(bounds) - visible.height);
    return libcocoa_scroll_view_scroll_to(scroll, visible.x, y);
}

static bool valid_elasticity(libcocoa_scroll_elasticity mode)
{
    return mode >= LIBCOCOA_SCROLL_ELASTIC_AUTOMATIC && mode <= LIBCOCOA_SCROLL_ELASTIC_ALLOWED;
}

bool libcocoa_scroll_view_set_elasticity(libcocoa_ref scroll, libcocoa_scroll_elasticity horizontal,
                                        libcocoa_scroll_elasticity vertical)
{
    SEL set_x = sel_registerName("setHorizontalScrollElasticity:");
    SEL set_y = sel_registerName("setVerticalScrollElasticity:");
    if (!valid_elasticity(horizontal) || !valid_elasticity(vertical) ||
        !is_kind_of(scroll, "NSScrollView") || !class_getInstanceMethod(object_getClass((id)scroll), set_x) ||
        !class_getInstanceMethod(object_getClass((id)scroll), set_y)) {
        return false;
    }
    void (*set)(id, SEL, NSInteger) = (void (*)(id, SEL, NSInteger))objc_msgSend;
    set((id)scroll, set_x, (NSInteger)horizontal);
    set((id)scroll, set_y, (NSInteger)vertical);
    return true;
}

bool libcocoa_scroll_view_set_automatic_content_insets(libcocoa_ref scroll, bool automatic)
{
    SEL selector = sel_registerName("setAutomaticallyAdjustsContentInsets:");
    if (!is_kind_of(scroll, "NSScrollView") || !class_getInstanceMethod(object_getClass((id)scroll), selector)) {
        return false;
    }
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)scroll, selector, automatic);
    return true;
}

bool libcocoa_scroll_view_flash_scrollers(libcocoa_ref scroll)
{
    SEL selector = sel_registerName("flashScrollers");
    if (!is_kind_of(scroll, "NSScrollView") || !class_getInstanceMethod(object_getClass((id)scroll), selector)) {
        return false;
    }
    ((void (*)(id, SEL))objc_msgSend)((id)scroll, selector);
    return true;
}

bool libcocoa_scroll_view_frame_size_for_content(libcocoa_scroll_size content, bool horizontal, bool vertical,
                                                 libcocoa_scroll_border border, libcocoa_scroll_style style,
                                                 libcocoa_scroll_size *frame)
{
    SEL selector = sel_registerName(
        "frameSizeForContentSize:horizontalScrollerClass:verticalScrollerClass:borderType:controlSize:scrollerStyle:");
    Class scroll = objc_getClass("NSScrollView");
    if (!frame || !isfinite(content.width) || content.width <= 0 || !isfinite(content.height) || content.height <= 0 ||
        border < LIBCOCOA_SCROLL_BORDER_NONE || border > LIBCOCOA_SCROLL_BORDER_GROOVE ||
        (style != LIBCOCOA_SCROLL_STYLE_LEGACY && style != LIBCOCOA_SCROLL_STYLE_OVERLAY) ||
        !class_getClassMethod(scroll, selector)) {
        return false;
    }
    Class scroller = objc_getClass("NSScroller");
    const NSUInteger regular = 0; /* NSControlSizeRegular */
    CGSize outer = ((CGSize (*)(Class, SEL, CGSize, Class, Class, NSUInteger, NSUInteger, NSInteger))objc_msgSend)(
        scroll, selector, CGSizeMake(content.width, content.height),
        horizontal ? scroller : Nil, vertical ? scroller : Nil, (NSUInteger)border, regular, (NSInteger)style);
    if (!isfinite(outer.width) || !isfinite(outer.height)) {
        return false;
    }
    *frame = (libcocoa_scroll_size){outer.width, outer.height};
    return true;
}
