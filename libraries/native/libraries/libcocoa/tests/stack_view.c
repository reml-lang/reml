#include <libcocoa/interface.h>
#include <libcocoa/libcocoa.h>
#include <libcocoa/views.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

static CGRect viewFrame(id view) {
    SEL frame = ObjC_selRegisterName("frame");
#if defined(__x86_64__)
    return ((CGRect (*)(id, SEL))objc_msgSend_stret)(view, frame);
#else
    return ((CGRect (*)(id, SEL))objc_msgSend)(view, frame);
#endif
}

static CGRect alignmentRect(id view) {
    SEL selector = ObjC_selRegisterName("alignmentRectForFrame:");
    CGRect frame = viewFrame(view);
#if defined(__x86_64__)
    return ((CGRect (*)(id, SEL, CGRect))objc_msgSend_stret)(view, selector, frame);
#else
    return ((CGRect (*)(id, SEL, CGRect))objc_msgSend)(view, selector, frame);
#endif
}

static void layout(id view) {
    ((void (*)(id, SEL))objc_msgSend)(view, ObjC_selRegisterName("layoutSubtreeIfNeeded"));
}

int main(void) {
    id pool = NSAutoreleasePool_new();
    CHECK(NSApplication_sharedApplication() != nil);
    id window = NSWindow_initWithContentRect(NSWindow_alloc(), CGRectMake(0, 0, 280, 120),
        NSWindowStyleMaskTitled | NSWindowStyleMaskResizable, NSBackingStoreBuffered, NO);
    CHECK(window != nil);
    id content = NSWindow_contentView(window);
    id stack = NSStackView_create();
    CHECK(stack != nil);
    const NSInteger leftToRight = 0; // NSUserInterfaceLayoutDirectionLeftToRight
    ((void (*)(id, SEL, NSInteger))objc_msgSend)(stack,
        ObjC_selRegisterName("setUserInterfaceLayoutDirection:"), leftToRight);

    id itemsPool = NSAutoreleasePool_new();
    id first = NSTextField_labelWithString(NSString_stringWithUTF8String("One"));
    id second = NSTextField_labelWithString(NSString_stringWithUTF8String("Two"));
    CHECK(first != nil && second != nil);
    NSStackView_setOrientation(stack, NSUserInterfaceLayoutOrientationHorizontal);
    NSStackView_setSpacing(stack, 11.5);
    NSStackView_addArrangedSubview(stack, first);
    NSStackView_addArrangedSubview(stack, second);
    NSAutoreleasePool_drain(itemsPool);

    libcocoa_view_attach_fill((libcocoa_ref)stack, (libcocoa_ref)content);
    ObjC_release(stack);
    id arranged = ((id (*)(id, SEL))objc_msgSend)(stack, ObjC_selRegisterName("arrangedSubviews"));
    CHECK(libcocoa_array_count((libcocoa_ref)arranged) == 2);
    CHECK(libcocoa_array_at((libcocoa_ref)arranged, 0) == (libcocoa_ref)first);
    CHECK(libcocoa_array_at((libcocoa_ref)arranged, 1) == (libcocoa_ref)second);
    CHECK(libcocoa_view_parent((libcocoa_ref)first) == (libcocoa_ref)stack);
    CHECK(libcocoa_view_parent((libcocoa_ref)second) == (libcocoa_ref)stack);

    layout(content);
    CGRect firstRect = alignmentRect(first);
    CGRect secondRect = alignmentRect(second);
    CHECK(firstRect.size.width > 0 && secondRect.size.width > 0);
    CHECK(fabs(CGRectGetMinX(secondRect) - CGRectGetMaxX(firstRect) - 11.5) < 1);
    CHECK(fabs(CGRectGetMidY(firstRect) - CGRectGetMidY(secondRect)) < 1);

    SEL setContentSize = ObjC_selRegisterName("setContentSize:");
    ((void (*)(id, SEL, CGSize))objc_msgSend)(window, setContentSize, CGSizeMake(360, 160));
    layout(content);
    CHECK(viewFrame(stack).size.width == 360);
    CHECK(viewFrame(stack).size.height == 160);
    firstRect = alignmentRect(first);
    secondRect = alignmentRect(second);
    CHECK(fabs(CGRectGetMaxX(secondRect) - 360) < 1);
    CHECK(fabs(CGRectGetMinX(secondRect) - CGRectGetMaxX(firstRect) - 11.5) < 1);

    NSStackView_setOrientation(stack, NSUserInterfaceLayoutOrientationVertical);
    NSStackView_setSpacing(stack, 17.25);
    layout(content);
    firstRect = alignmentRect(first);
    secondRect = alignmentRect(second);
    BOOL flipped = ((BOOL (*)(id, SEL))objc_msgSend)(stack, ObjC_selRegisterName("isFlipped"));
    CGFloat gap = flipped ? CGRectGetMinY(secondRect) - CGRectGetMaxY(firstRect)
                          : CGRectGetMinY(firstRect) - CGRectGetMaxY(secondRect);
    CHECK(firstRect.size.height > 0 && secondRect.size.height > 0);
    CHECK(fabs(gap - 17.25) < 1);
    CHECK(fabs(CGRectGetMidX(firstRect) - CGRectGetMidX(secondRect)) < 1);

    libcocoa_ref arranged_stack = (libcocoa_ref)stack;
    CHECK(!libcocoa_stack_set_spacing_after(NULL, (libcocoa_ref)first, 26));
    CHECK(!libcocoa_stack_set_spacing_after(arranged_stack, (libcocoa_ref)content, 26));
    CHECK(!libcocoa_stack_set_spacing_after(arranged_stack, (libcocoa_ref)first, NAN));
    CHECK(libcocoa_stack_set_spacing_after(arranged_stack, (libcocoa_ref)first, 26));
    CHECK(!libcocoa_stack_set_spacing_after(arranged_stack, (libcocoa_ref)first, -2));
    CGFloat (*get_spacing)(id, SEL, id) = (CGFloat (*)(id, SEL, id))objc_msgSend;
    SEL custom_spacing = sel_registerName("customSpacingAfterView:");
    CHECK(get_spacing(stack, custom_spacing, first) == 26);
    CHECK(libcocoa_stack_set_spacing_after(arranged_stack, (libcocoa_ref)first, 0));
    CHECK(get_spacing(stack, custom_spacing, first) == 0);
    CHECK(libcocoa_stack_set_spacing_after(arranged_stack, (libcocoa_ref)first, LIBCOCOA_STACK_DEFAULT_SPACING));
    layout(content);
    firstRect = alignmentRect(first);
    secondRect = alignmentRect(second);
    gap = flipped ? CGRectGetMinY(secondRect) - CGRectGetMaxY(firstRect)
                  : CGRectGetMinY(firstRect) - CGRectGetMaxY(secondRect);
    CHECK(fabs(gap - 17.25) < 1);
    NSInteger (*get_attribute)(id, SEL) = (NSInteger (*)(id, SEL))objc_msgSend;
    SEL alignment = sel_registerName("alignment");
    CHECK(!libcocoa_stack_set_alignment(NULL, LIBCOCOA_STACK_ALIGN_CENTER));
    CHECK(!libcocoa_stack_set_alignment((libcocoa_ref)first, LIBCOCOA_STACK_ALIGN_CENTER));
    CHECK(libcocoa_stack_set_alignment(arranged_stack, LIBCOCOA_STACK_ALIGN_CENTER));
    CHECK(!libcocoa_stack_set_alignment(arranged_stack, (libcocoa_stack_alignment)99));
    CHECK(get_attribute(stack, alignment) == 9);
    CHECK(libcocoa_stack_set_alignment(arranged_stack, LIBCOCOA_STACK_ALIGN_START));
    layout(content);
    CHECK(fabs(CGRectGetMinX(alignmentRect(first))) < 1);
    CHECK(fabs(CGRectGetMinX(alignmentRect(second))) < 1);
    CHECK(libcocoa_stack_set_alignment(arranged_stack, LIBCOCOA_STACK_ALIGN_END));
    layout(content);
    CGFloat width = CGRectGetWidth(viewFrame(stack));
    CHECK(fabs(CGRectGetMaxX(alignmentRect(first)) - width) < 1);
    CHECK(fabs(CGRectGetMaxX(alignmentRect(second)) - width) < 1);

    const NSInteger rightToLeft = 1; // NSUserInterfaceLayoutDirectionRightToLeft
    ((void (*)(id, SEL, NSInteger))objc_msgSend)(stack,
        ObjC_selRegisterName("setUserInterfaceLayoutDirection:"), rightToLeft);
    CHECK(libcocoa_stack_set_alignment(arranged_stack, LIBCOCOA_STACK_ALIGN_START));
    layout(content);
    CHECK(fabs(CGRectGetMaxX(alignmentRect(first)) - width) < 1);
    CHECK(fabs(CGRectGetMaxX(alignmentRect(second)) - width) < 1);

    NSStackView_setOrientation(stack, NSUserInterfaceLayoutOrientationHorizontal);
    CHECK(libcocoa_stack_set_alignment(arranged_stack, LIBCOCOA_STACK_ALIGN_START));
    CHECK(get_attribute(stack, alignment) == 3);
    CHECK(libcocoa_stack_set_alignment(arranged_stack, LIBCOCOA_STACK_ALIGN_END));
    CHECK(get_attribute(stack, alignment) == 4);
    CHECK(libcocoa_stack_set_alignment(arranged_stack, LIBCOCOA_STACK_ALIGN_CENTER));
    CHECK(get_attribute(stack, alignment) == 10);

    CHECK(libcocoa_stack_set_spacing_after(arranged_stack, (libcocoa_ref)first, 19));
    CHECK(!libcocoa_stack_move_view(arranged_stack, (libcocoa_ref)content, 0));
    CHECK(!libcocoa_stack_move_view(arranged_stack, (libcocoa_ref)first, 2));
    CHECK(!libcocoa_stack_move_view(arranged_stack, NULL, 0));
    CHECK(libcocoa_stack_move_view(arranged_stack, (libcocoa_ref)first, 1));
    arranged = ((id (*)(id, SEL))objc_msgSend)(stack, ObjC_selRegisterName("arrangedSubviews"));
    CHECK(libcocoa_array_count((libcocoa_ref)arranged) == 2);
    CHECK(libcocoa_array_at((libcocoa_ref)arranged, 0) == (libcocoa_ref)second);
    CHECK(libcocoa_array_at((libcocoa_ref)arranged, 1) == (libcocoa_ref)first);
    CHECK(libcocoa_view_parent((libcocoa_ref)first) == arranged_stack);
    CHECK(get_spacing(stack, custom_spacing, first) == 19);
    CHECK(libcocoa_stack_move_view(arranged_stack, (libcocoa_ref)first, 1));
    CHECK(libcocoa_stack_move_view(arranged_stack, (libcocoa_ref)first, 0));
    arranged = ((id (*)(id, SEL))objc_msgSend)(stack, ObjC_selRegisterName("arrangedSubviews"));
    CHECK(libcocoa_array_at((libcocoa_ref)arranged, 0) == (libcocoa_ref)first);

    libcocoa_ref pickup = libcocoa_control_label("Pickup window");
    CHECK(pickup && !libcocoa_stack_insert_view(NULL, pickup, 0));
    CHECK(!libcocoa_stack_insert_view(arranged_stack, pickup, 3));
    CHECK(!libcocoa_stack_insert_view(arranged_stack, (libcocoa_ref)first, 0));
    CHECK(!libcocoa_stack_insert_view(arranged_stack, (libcocoa_ref)content, 0));
    CHECK(!libcocoa_stack_insert_view(arranged_stack, libcocoa_string_from_utf8("Not a view"), 0));
    CHECK(!libcocoa_view_parent(pickup));
    CHECK(libcocoa_stack_insert_view(arranged_stack, pickup, 1));
    CHECK(!libcocoa_stack_insert_view(arranged_stack, pickup, 0));
    CHECK(libcocoa_view_parent(pickup) == arranged_stack);
    libcocoa_release(pickup);
    arranged = ((id (*)(id, SEL))objc_msgSend)(stack, ObjC_selRegisterName("arrangedSubviews"));
    CHECK(libcocoa_array_count((libcocoa_ref)arranged) == 3);
    CHECK(libcocoa_array_at((libcocoa_ref)arranged, 1) == pickup);
    CHECK(libcocoa_array_at((libcocoa_ref)arranged, 2) == (libcocoa_ref)second);

    CHECK(!libcocoa_stack_remove_view(arranged_stack, (libcocoa_ref)content));
    libcocoa_retain(pickup);
    CHECK(libcocoa_stack_remove_view(arranged_stack, pickup));
    CHECK(!libcocoa_view_parent(pickup));
    CHECK(!libcocoa_stack_remove_view(arranged_stack, pickup));
    arranged = ((id (*)(id, SEL))objc_msgSend)(stack, ObjC_selRegisterName("arrangedSubviews"));
    CHECK(libcocoa_array_count((libcocoa_ref)arranged) == 2);
    CHECK(libcocoa_array_at((libcocoa_ref)arranged, 1) == (libcocoa_ref)second);
    CHECK(libcocoa_stack_insert_view(arranged_stack, pickup, 2));
    libcocoa_release(pickup);

    CHECK(!libcocoa_stack_copy_arranged_views(NULL));
    CHECK(!libcocoa_stack_copy_arranged_views((libcocoa_ref)first));
    libcocoa_ref snapshot_pool = libcocoa_pool_create();
    libcocoa_ref snapshot = libcocoa_stack_copy_arranged_views(arranged_stack);
    libcocoa_pool_drain(snapshot_pool);
    CHECK(snapshot && libcocoa_array_count(snapshot) == 3);
    CHECK(libcocoa_array_at(snapshot, 0) == (libcocoa_ref)first);
    CHECK(libcocoa_stack_move_view(arranged_stack, (libcocoa_ref)first, 2));
    CHECK(libcocoa_stack_remove_view(arranged_stack, pickup));
    CHECK(libcocoa_array_count(snapshot) == 3);
    CHECK(libcocoa_array_at(snapshot, 2) == pickup);
    CHECK(libcocoa_array_at(snapshot, 0) == (libcocoa_ref)first);
    CHECK(!libcocoa_view_parent(pickup));
    libcocoa_release(snapshot);

    NSStackView_setOrientation(stack, NSUserInterfaceLayoutOrientationVertical);
    ((void (*)(id, SEL, NSInteger))objc_msgSend)(stack,
        ObjC_selRegisterName("setUserInterfaceLayoutDirection:"), leftToRight);
    CHECK(libcocoa_stack_set_alignment(arranged_stack, LIBCOCOA_STACK_ALIGN_START));
    CHECK(!libcocoa_stack_set_padding((libcocoa_ref)first, 1, 2, 3, 4));
    CHECK(!libcocoa_stack_set_padding(arranged_stack, 1, NAN, 3, 4));
    CHECK(!libcocoa_stack_set_padding(arranged_stack, 1, 2, -3, 4));
    CHECK(libcocoa_stack_set_padding(arranged_stack, 11, 13, 17, 23));
    layout(content);
    CHECK(fabs(CGRectGetMinX(alignmentRect(second)) - 23) < 1);
    CHECK(libcocoa_stack_set_padding(arranged_stack, 0, 0, 0, 0));
    layout(content);
    CHECK(fabs(CGRectGetMinX(alignmentRect(second))) < 1);

    SEL distribution = ObjC_selRegisterName("distribution");
    CHECK(!libcocoa_stack_set_distribution(NULL, LIBCOCOA_STACK_DISTRIBUTE_FILL));
    for (int mode = LIBCOCOA_STACK_DISTRIBUTE_FILL; mode <= LIBCOCOA_STACK_DISTRIBUTE_EQUAL_CENTERS; ++mode) {
        CHECK(libcocoa_stack_set_distribution(arranged_stack, (libcocoa_stack_distribution)mode));
        CHECK(get_attribute(stack, distribution) == mode);
    }
    CHECK(!libcocoa_stack_set_distribution(arranged_stack, (libcocoa_stack_distribution)99));
    CHECK(get_attribute(stack, distribution) == LIBCOCOA_STACK_DISTRIBUTE_EQUAL_CENTERS);
    CHECK(libcocoa_stack_set_distribution(arranged_stack, LIBCOCOA_STACK_DISTRIBUTE_FILL));

    CHECK(!libcocoa_stack_set_alignment(arranged_stack, LIBCOCOA_STACK_ALIGN_FIRST_BASELINE));
    NSStackView_setOrientation(stack, NSUserInterfaceLayoutOrientationHorizontal);
    CHECK(libcocoa_stack_set_alignment(arranged_stack, LIBCOCOA_STACK_ALIGN_FIRST_BASELINE));
    CHECK(get_attribute(stack, alignment) == 12);
    NSWindow_close(window);
    NSAutoreleasePool_drain(pool);
    return EXIT_SUCCESS;
}
