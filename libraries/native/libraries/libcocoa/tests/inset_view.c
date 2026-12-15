#include <libcocoa/interface.h>
#include <libcocoa/libcocoa.h>
#include <libcocoa/views.h>
#include <libcocoa/windows.h>

#include <math.h>
#include <stdio.h>
#include <stdlib.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

static CGRect viewRect(libcocoa_ref view, const char *name) {
    SEL selector = ObjC_selRegisterName(name);
#if defined(__x86_64__)
    return ((CGRect (*)(id, SEL))objc_msgSend_stret)((id)view, selector);
#else
    return ((CGRect (*)(id, SEL))objc_msgSend)((id)view, selector);
#endif
}

static bool checkInsets(libcocoa_ref child, libcocoa_ref parent,
                        double top, double right, double bottom, double left) {
    ((void (*)(id, SEL))objc_msgSend)((id)parent, ObjC_selRegisterName("layoutSubtreeIfNeeded"));
    CGRect bounds = viewRect(parent, "bounds");
    CGRect frame = viewRect(child, "frame");
    BOOL flipped = ((BOOL (*)(id, SEL))objc_msgSend)((id)parent, ObjC_selRegisterName("isFlipped"));
    double minY = flipped ? top : bottom;
    double maxY = flipped ? bottom : top;
    return fabs(CGRectGetMinX(frame) - CGRectGetMinX(bounds) - left) < 0.01 &&
        fabs(CGRectGetMaxX(bounds) - CGRectGetMaxX(frame) - right) < 0.01 &&
        fabs(CGRectGetMinY(frame) - CGRectGetMinY(bounds) - minY) < 0.01 &&
        fabs(CGRectGetMaxY(bounds) - CGRectGetMaxY(frame) - maxY) < 0.01;
}

static size_t constraintCount(libcocoa_ref view) {
    id constraints = ((id (*)(id, SEL))objc_msgSend)((id)view, ObjC_selRegisterName("constraints"));
    return libcocoa_array_count((libcocoa_ref)constraints);
}

static BOOL isFlipped(id view, SEL command) {
    (void)view;
    (void)command;
    return YES;
}

int main(void) {
    id pool = NSAutoreleasePool_new();
    CHECK(NSApplication_sharedApplication() != nil);
    libcocoa_ref window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 300, 180, "Inset tests");
    libcocoa_ref parent = libcocoa_window_content(window);
    libcocoa_ref child = libcocoa_view_create(1, 2, 3, 4);
    libcocoa_ref descendant = libcocoa_view_create(0, 0, 1, 1);
    CHECK(window && parent && child && descendant);
    CHECK(!libcocoa_view_set_opacity(NULL, 0.5));
    CHECK(libcocoa_view_set_opacity(child, 0.4));
    CHECK(!libcocoa_view_set_opacity(child, INFINITY));
    CHECK(fabs(((CGFloat (*)(id, SEL))objc_msgSend)((id)child, sel_registerName("alphaValue")) - 0.4) < 0.001);
    CHECK(libcocoa_view_set_opacity(child, 1));
    BOOL (*flag)(id, SEL) = (BOOL (*)(id, SEL))objc_msgSend;
    SEL effective = sel_registerName("isHiddenOrHasHiddenAncestor");
    libcocoa_view_attach(descendant, child);
    CHECK(!libcocoa_view_set_hidden(NULL, true));
    CHECK(libcocoa_view_set_hidden(child, true));
    CHECK(flag((id)descendant, effective) && libcocoa_view_parent(descendant) == child);
    CHECK(libcocoa_view_set_hidden(child, false) && !flag((id)descendant, effective));
    libcocoa_view_detach(descendant);

    CHECK(!libcocoa_view_attach_inset(NULL, parent, 0, 0, 0, 0));
    CHECK(!libcocoa_view_attach_inset(child, NULL, 0, 0, 0, 0));
    CHECK(!libcocoa_view_attach_inset(child, child, 0, 0, 0, 0));
    CHECK(!libcocoa_view_attach_inset(child, parent, 0, INFINITY, 0, 0));
    CHECK(!libcocoa_view_attach_inset(child, parent, 0, 0, 0, -1));
    libcocoa_view_attach(descendant, child);
    CHECK(!libcocoa_view_attach_inset(child, descendant, 0, 0, 0, 0));
    CHECK(libcocoa_view_parent(child) == NULL);
    libcocoa_view_detach(descendant);
    libcocoa_release(descendant);

    size_t initial = constraintCount(parent);
    CHECK(libcocoa_view_attach_inset(child, parent, 12, 18, 24, 30));
    CHECK(libcocoa_view_parent(child) == parent);
    CHECK(constraintCount(parent) == initial + 4);
    CHECK(!libcocoa_view_attach_inset(child, parent, 0, 0, 0, 0));
    CHECK(checkInsets(child, parent, 12, 18, 24, 30));
    libcocoa_window_size(window, 450, 310);
    CHECK(checkInsets(child, parent, 12, 18, 24, 30));
    libcocoa_window_size(window, 190, 120);
    CHECK(checkInsets(child, parent, 12, 18, 24, 30));

    libcocoa_view_detach(child);
    CHECK(libcocoa_view_parent(child) == NULL && constraintCount(parent) == initial);
    CHECK(libcocoa_view_attach_inset(child, parent, 0, 0, 0, 0));
    CHECK(checkInsets(child, parent, 0, 0, 0, 0));

    libcocoa_view_detach(child);
    Class flippedClass = ObjC_allocateClassPair(ObjC_getClass("NSView"), "LibcocoaInsetTestFlipped", 0);
    CHECK(flippedClass != Nil);
    CHECK(class_addMethod(flippedClass, ObjC_selRegisterName("isFlipped"), (IMP)isFlipped,
        OBJC_BOOL_IS_BOOL ? "B@:" : "c@:"));
    ObjC_registerClassPair(flippedClass);
    id flipped = ((id (*)(Class, SEL))objc_msgSend)(flippedClass, ObjC_selRegisterName("new"));
    const NSInteger rightToLeft = 1; /* NSUserInterfaceLayoutDirectionRightToLeft */
    ((void (*)(id, SEL, NSInteger))objc_msgSend)(flipped, ObjC_selRegisterName("setUserInterfaceLayoutDirection:"), rightToLeft);
    libcocoa_view_attach_fill((libcocoa_ref)flipped, parent);
    CHECK(libcocoa_view_attach_inset(child, (libcocoa_ref)flipped, 9, 15, 21, 27));
    CHECK(checkInsets(child, (libcocoa_ref)flipped, 9, 15, 21, 27));
    ObjC_release(flipped);
    libcocoa_release(child);
    libcocoa_release(window);

    libcocoa_ref priority_view = libcocoa_control_label("Priority");
    CHECK(priority_view);
    CHECK(!libcocoa_view_set_hugging_priority(NULL, LIBCOCOA_LAYOUT_HORIZONTAL, 250));
    CHECK(!libcocoa_view_set_hugging_priority(priority_view, (libcocoa_layout_axis)99, 200));
    CHECK(!libcocoa_view_set_hugging_priority(priority_view, LIBCOCOA_LAYOUT_VERTICAL, 1001));
    float (*axis_priority)(id, SEL, NSInteger) = (float (*)(id, SEL, NSInteger))objc_msgSend;
    SEL hugging = sel_registerName("contentHuggingPriorityForOrientation:");
    float vertical_hug = axis_priority((id)priority_view, hugging, LIBCOCOA_LAYOUT_VERTICAL);
    CHECK(libcocoa_view_set_hugging_priority(priority_view, LIBCOCOA_LAYOUT_HORIZONTAL, 217.5f));
    CHECK(axis_priority((id)priority_view, hugging, LIBCOCOA_LAYOUT_HORIZONTAL) == 217.5f);
    CHECK(axis_priority((id)priority_view, hugging, LIBCOCOA_LAYOUT_VERTICAL) == vertical_hug);

    SEL resistance = sel_registerName("contentCompressionResistancePriorityForOrientation:");
    float horizontal_resistance = axis_priority((id)priority_view, resistance, LIBCOCOA_LAYOUT_HORIZONTAL);
    CHECK(!libcocoa_view_set_compression_resistance(priority_view, LIBCOCOA_LAYOUT_VERTICAL, NAN));
    CHECK(libcocoa_view_set_compression_resistance(priority_view, LIBCOCOA_LAYOUT_VERTICAL, 809.5f));
    CHECK(axis_priority((id)priority_view, resistance, LIBCOCOA_LAYOUT_VERTICAL) == 809.5f);
    CHECK(axis_priority((id)priority_view, resistance, LIBCOCOA_LAYOUT_HORIZONTAL) == horizontal_resistance);
    CHECK(axis_priority((id)priority_view, hugging, LIBCOCOA_LAYOUT_HORIZONTAL) == 217.5f);
    libcocoa_release(priority_view);
    NSAutoreleasePool_drain(pool);
    return EXIT_SUCCESS;
}
