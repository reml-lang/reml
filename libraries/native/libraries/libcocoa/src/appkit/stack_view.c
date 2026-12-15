#include "libcocoa/appkit/stack_view.h"
#include "libcocoa/interface.h"
#include "libcocoa/views.h"

#include <float.h>
#include <math.h>

id NSStackView_create(void) {
    Class stackClass = objc_getClass("NSStackView");
    if (class_getInstanceMethod(stackClass, sel_registerName("addArrangedSubview:")) == NULL) {
        return nil;
    }

    id stack = ((id (*)(Class, SEL))objc_msgSend)(stackClass, sel_registerName("alloc"));
    stack = ((id (*)(id, SEL, CGRect))objc_msgSend)(stack,
        sel_registerName("initWithFrame:"), CGRectZero);
    const NSInteger fillDistribution = 0; // NSStackViewDistributionFill
    ((void (*)(id, SEL, NSInteger))objc_msgSend)(stack,
        sel_registerName("setDistribution:"), fillDistribution);
    return stack;
}

void NSStackView_setOrientation(id stack, NSUserInterfaceLayoutOrientation orientation) {
    ((void (*)(id, SEL, NSUserInterfaceLayoutOrientation))objc_msgSend)(stack,
        sel_registerName("setOrientation:"), orientation);
}

void NSStackView_setSpacing(id stack, CGFloat spacing) {
    ((void (*)(id, SEL, CGFloat))objc_msgSend)(stack, sel_registerName("setSpacing:"), spacing);
}

void NSStackView_addArrangedSubview(id stack, id view) {
    ((void (*)(id, SEL, id))objc_msgSend)(stack, sel_registerName("addArrangedSubview:"), view);
}

static bool is_stack_view(libcocoa_ref stack)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)((id)stack, sel_registerName("isKindOfClass:"),
        objc_getClass("NSStackView"));
}

static id stack_arranged_views(libcocoa_ref stack)
{
    SEL selector = sel_registerName("arrangedSubviews");
    if (!is_stack_view(stack) || !class_getInstanceMethod(object_getClass((id)stack), selector)) {
        return nil;
    }
    return ((id (*)(id, SEL))objc_msgSend)((id)stack, selector);
}

static NSUInteger arranged_view_index(id views, libcocoa_ref view)
{
    return ((NSUInteger (*)(id, SEL, id))objc_msgSend)(
        views, sel_registerName("indexOfObjectIdenticalTo:"), (id)view);
}

bool libcocoa_stack_set_spacing_after(libcocoa_ref stack, libcocoa_ref view, double points)
{
    bool use_default = points == LIBCOCOA_STACK_DEFAULT_SPACING;
    SEL set_spacing = sel_registerName("setCustomSpacing:afterView:");
    if (!isfinite(points) || (!use_default && points < 0) || points >= FLT_MAX || !view) {
        return false;
    }
    id arranged = stack_arranged_views(stack);
    if (!arranged || !class_getInstanceMethod(object_getClass((id)stack), set_spacing) ||
        arranged_view_index(arranged, view) >= libcocoa_array_count((libcocoa_ref)arranged)) {
        return false;
    }
    /* NSStackViewSpacingUseDefault from AppKit. */
    CGFloat spacing = use_default ? FLT_MAX : points;
    ((void (*)(id, SEL, CGFloat, id))objc_msgSend)(
        (id)stack, set_spacing, spacing, (id)view);
    return true;
}

bool libcocoa_stack_set_alignment(libcocoa_ref stack, libcocoa_stack_alignment alignment)
{
    if (alignment < LIBCOCOA_STACK_ALIGN_START || alignment > LIBCOCOA_STACK_ALIGN_FIRST_BASELINE ||
        !is_stack_view(stack)) {
        return false;
    }
    enum {
        Top = 3, Bottom = 4, Leading = 5, Trailing = 6, CenterX = 9, CenterY = 10, FirstBaseline = 12,
    }; /* NSLayoutAttribute */
    const NSInteger horizontal[] = {Top, CenterY, Bottom, FirstBaseline};
    const NSInteger vertical[] = {Leading, CenterX, Trailing};
    NSInteger direction = ((NSInteger (*)(id, SEL))objc_msgSend)((id)stack, sel_registerName("orientation"));
    bool vertical_stack = direction == NSUserInterfaceLayoutOrientationVertical;
    if (vertical_stack && alignment == LIBCOCOA_STACK_ALIGN_FIRST_BASELINE) {
        return false;
    }
    NSInteger attribute = vertical_stack ? vertical[alignment] : horizontal[alignment];
    ((void (*)(id, SEL, NSInteger))objc_msgSend)((id)stack, sel_registerName("setAlignment:"), attribute);
    return true;
}

static void stack_insert_arranged_view(libcocoa_ref stack, libcocoa_ref view, size_t index)
{
    ((void (*)(id, SEL, id, NSInteger))objc_msgSend)(
        (id)stack, sel_registerName("insertArrangedSubview:atIndex:"), (id)view, (NSInteger)index);
}

bool libcocoa_stack_move_view(libcocoa_ref stack, libcocoa_ref view, size_t index)
{
    if (!view) {
        return false;
    }
    id arranged = stack_arranged_views(stack);
    size_t count = libcocoa_array_count((libcocoa_ref)arranged);
    if (index >= count) {
        return false;
    }
    size_t current = arranged_view_index(arranged, view);
    if (current >= count) {
        return false;
    }
    if (current != index) {
        stack_insert_arranged_view(stack, view, index);
    }
    return true;
}

bool libcocoa_stack_insert_view(libcocoa_ref stack, libcocoa_ref view, size_t index)
{
    id arranged = stack_arranged_views(stack);
    if (!arranged || index > libcocoa_array_count((libcocoa_ref)arranged) ||
        !((BOOL (*)(id, SEL, Class))objc_msgSend)((id)view, sel_registerName("isKindOfClass:"),
            objc_getClass("NSView")) ||
        libcocoa_view_parent(view) ||
        ((id (*)(id, SEL))objc_msgSend)((id)view, sel_registerName("window")) ||
        ((BOOL (*)(id, SEL, id))objc_msgSend)((id)stack, sel_registerName("isDescendantOf:"), (id)view)) {
        return false;
    }
    stack_insert_arranged_view(stack, view, index);
    return true;
}

bool libcocoa_stack_remove_view(libcocoa_ref stack, libcocoa_ref view)
{
    id arranged = stack_arranged_views(stack);
    if (!view || !arranged ||
        arranged_view_index(arranged, view) >= libcocoa_array_count((libcocoa_ref)arranged)) {
        return false;
    }
    libcocoa_retain(view);
    ((void (*)(id, SEL, id))objc_msgSend)((id)stack, sel_registerName("removeArrangedSubview:"), (id)view);
    if (libcocoa_view_parent(view) == stack) {
        libcocoa_view_detach(view);
    }
    libcocoa_release(view);
    return true;
}

libcocoa_ref libcocoa_stack_copy_arranged_views(libcocoa_ref stack)
{
    id arranged = stack_arranged_views(stack);
    return (libcocoa_ref)((id (*)(id, SEL))objc_msgSend)(arranged, sel_registerName("copy"));
}

bool libcocoa_stack_set_padding(libcocoa_ref stack, double top, double right, double bottom, double left)
{
    if (!is_stack_view(stack) || !isfinite(top) || top < 0 || !isfinite(right) || right < 0 ||
        !isfinite(bottom) || bottom < 0 || !isfinite(left) || left < 0) {
        return false;
    }
    struct stack_edge_insets { CGFloat top, left, bottom, right; };
    struct stack_edge_insets insets = {top, left, bottom, right}; /* NSEdgeInsets */
    ((void (*)(id, SEL, struct stack_edge_insets))objc_msgSend)(
        (id)stack, sel_registerName("setEdgeInsets:"), insets);
    return true;
}

bool libcocoa_stack_set_distribution(libcocoa_ref stack, libcocoa_stack_distribution distribution)
{
    SEL selector = sel_registerName("setDistribution:");
    if (distribution < LIBCOCOA_STACK_DISTRIBUTE_FILL || distribution > LIBCOCOA_STACK_DISTRIBUTE_EQUAL_CENTERS ||
        !is_stack_view(stack) || !class_getInstanceMethod(object_getClass((id)stack), selector)) {
        return false;
    }
    /* The public values match NSStackViewDistribution, excluding gravity areas. */
    ((void (*)(id, SEL, NSInteger))objc_msgSend)((id)stack, selector, (NSInteger)distribution);
    return true;
}
