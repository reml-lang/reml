#include "libcocoa/appkit/view.h"
#include "libcocoa/common/objc_utils.h"
#include "libcocoa/views.h"

#include <math.h>

void NSView_addSubview(id view, id subview) {
    ((void (*)(id, SEL, id))objc_msgSend)(view, sel_registerName("addSubview:"), subview);
}

void NSView_setFrame(id view, CGRect frame) {
    ((void (*)(id, SEL, CGRect))objc_msgSend)(view, sel_registerName("setFrame:"), frame);
}

libcocoa_ref libcocoa_view_create(double x, double y, double width, double height)
{
    id view = ((id (*)(Class, SEL))objc_msgSend)(objc_getClass("NSView"), sel_registerName("alloc"));
    return (libcocoa_ref)((id (*)(id, SEL, CGRect))objc_msgSend)(view, sel_registerName("initWithFrame:"),
                                                             CGRectMake(x, y, width, height));
}

void libcocoa_view_attach(libcocoa_ref view, libcocoa_ref parent)
{
    NSView_addSubview((id)parent, (id)view);
}

static libcocoa_ref inset_constraint(id view, id parent, SEL edge, CGFloat constant)
{
    id child_anchor = ((id (*)(id, SEL))objc_msgSend)(view, edge);
    id parent_anchor = ((id (*)(id, SEL))objc_msgSend)(parent, edge);
    return (libcocoa_ref)((id (*)(id, SEL, id, CGFloat))objc_msgSend)(child_anchor,
        sel_registerName("constraintEqualToAnchor:constant:"), parent_anchor, constant);
}

bool libcocoa_view_attach_inset(libcocoa_ref view, libcocoa_ref parent,
                               double top, double right, double bottom, double left)
{
    if (view == NULL || parent == NULL || view == parent || libcocoa_view_parent(view) != NULL ||
        !isfinite(top) || top < 0 || !isfinite(right) || right < 0 ||
        !isfinite(bottom) || bottom < 0 || !isfinite(left) || left < 0) {
        return false;
    }
    SEL top_anchor = sel_registerName("topAnchor");
    if (class_getInstanceMethod(objc_getClass("NSView"), top_anchor) == NULL ||
        ((BOOL (*)(id, SEL, id))objc_msgSend)((id)parent, sel_registerName("isDescendantOf:"), (id)view)) {
        return false;
    }

    const libcocoa_ref constraints[] = {
        inset_constraint((id)view, (id)parent, top_anchor, top),
        inset_constraint((id)view, (id)parent, sel_registerName("rightAnchor"), -right),
        inset_constraint((id)view, (id)parent, sel_registerName("bottomAnchor"), -bottom),
        inset_constraint((id)view, (id)parent, sel_registerName("leftAnchor"), left),
    };
    libcocoa_ref group = libcocoa_array_create(constraints, sizeof(constraints) / sizeof(constraints[0]));
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)view,
        sel_registerName("setTranslatesAutoresizingMaskIntoConstraints:"), NO);
    libcocoa_view_attach(view, parent);
    ((void (*)(Class, SEL, id))objc_msgSend)(objc_getClass("NSLayoutConstraint"),
        sel_registerName("activateConstraints:"), (id)group);
    return true;
}

void libcocoa_view_detach(libcocoa_ref view)
{
    ((void (*)(id, SEL))objc_msgSend)((id)view, sel_registerName("removeFromSuperview"));
}

libcocoa_ref libcocoa_view_parent(libcocoa_ref view)
{
    return (libcocoa_ref)((id (*)(id, SEL))objc_msgSend)((id)view, sel_registerName("superview"));
}

static bool is_view(libcocoa_ref view)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)((id)view, sel_registerName("isKindOfClass:"),
        objc_getClass("NSView"));
}

bool libcocoa_view_set_hidden(libcocoa_ref view, bool hidden)
{
    if (!is_view(view)) return false;
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)view, sel_registerName("setHidden:"), hidden);
    return true;
}

bool libcocoa_view_set_opacity(libcocoa_ref view, double opacity)
{
    if (!is_view(view) || !isfinite(opacity) || opacity < 0 || opacity > 1) return false;
    ((void (*)(id, SEL, CGFloat))objc_msgSend)((id)view, sel_registerName("setAlphaValue:"), opacity);
    return true;
}

bool libcocoa_view_set_tooltip(libcocoa_ref view, const char *tooltip)
{
    if (!is_view(view)) return false;
    libcocoa_ref text = tooltip ? libcocoa_string_from_utf8(tooltip) : NULL;
    if (tooltip && !text) return false;
    ((void (*)(id, SEL, id))objc_msgSend)((id)view, sel_registerName("setToolTip:"), (id)text);
    return true;
}

static bool set_accessibility_string(libcocoa_ref view, SEL setter, const char *text)
{
    id native = (id)view;
    if (!is_view(view) || !((BOOL (*)(id, SEL, SEL))objc_msgSend)(native, sel_registerName("respondsToSelector:"), setter)) {
        return false;
    }
    libcocoa_ref value = text ? libcocoa_string_from_utf8(text) : NULL;
    if (text && !value) return false;
    ((void (*)(id, SEL, id))objc_msgSend)(native, setter, (id)value);
    return true;
}

bool libcocoa_view_set_accessibility_label(libcocoa_ref view, const char *label)
{
    return set_accessibility_string(view, sel_registerName("setAccessibilityLabel:"), label);
}

bool libcocoa_view_set_accessibility_identifier(libcocoa_ref view, const char *identifier)
{
    return set_accessibility_string(view, sel_registerName("setAccessibilityIdentifier:"), identifier);
}

static bool set_layout_priority(libcocoa_ref view, libcocoa_layout_axis axis, float priority, SEL setter)
{
    if (!is_view(view) || (axis != LIBCOCOA_LAYOUT_HORIZONTAL && axis != LIBCOCOA_LAYOUT_VERTICAL) ||
        !isfinite(priority) || priority < 1 || priority > 1000 ||
        !class_getInstanceMethod(object_getClass((id)view), setter)) {
        return false;
    }
    /* NSLayoutPriority is float; NSLayoutConstraintOrientation is NSInteger. */
    ((void (*)(id, SEL, float, NSInteger))objc_msgSend)((id)view, setter, priority, (NSInteger)axis);
    return true;
}

bool libcocoa_view_set_hugging_priority(libcocoa_ref view, libcocoa_layout_axis axis, float priority)
{
    return set_layout_priority(view, axis, priority, sel_registerName("setContentHuggingPriority:forOrientation:"));
}

bool libcocoa_view_set_compression_resistance(libcocoa_ref view, libcocoa_layout_axis axis, float priority)
{
    return set_layout_priority(view, axis, priority,
        sel_registerName("setContentCompressionResistancePriority:forOrientation:"));
}
