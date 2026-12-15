#include <libcocoa/interface.h>
#include <libcocoa/libcocoa.h>

#include <TargetConditionals.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

static id clickedButton;
static const NSModalResponse expectedResponse = -(1L << 40);

static void recordClick(id self, SEL command, id sender) {
    (void)self;
    (void)command;
    clickedButton = sender;
}

static NSModalResponse respondToModal(id self, SEL command) {
    (void)self;
    (void)command;
    return expectedResponse;
}

int main(void) {
    id pool = NSAutoreleasePool_new();
    CHECK(pool != nil);

    id app = NSApplication_sharedApplication();
    CHECK(app != nil);
    id menu = NSMenu_createApplicationMenu("libcocoa smoke test");
    CHECK(menu != nil);
    NSApplication_setMainMenu(app, menu);
    ObjC_release(menu);

    id window = NSWindow_initWithContentRect(NSWindow_alloc(), CGRectMake(0, 0, 200, 120),
        NSWindowStyleMaskTitled | NSWindowStyleMaskClosable, NSBackingStoreBuffered, NO);
    CHECK(window != nil);
    id contentView = NSWindow_contentView(window);
    CHECK(contentView != nil);
    id title = NSString_stringWithUTF8String("libcocoa smoke test");
    CHECK(title != nil);
    NSWindow_setTitle(window, title);

    Class targetClass = ObjC_allocateClassPair(ObjC_getClass("NSObject"), "LibcocoaSmokeTarget", 0);
    CHECK(targetClass != Nil);
    SEL action = ObjC_selRegisterName("recordClick:");
    ObjC_classAddMethod(targetClass, action, (IMP)recordClick, "v@:@");
    // Exercise the full signed return width without opening a modal window.
    ObjC_classAddMethod(targetClass, ObjC_selRegisterName("runModal"), (IMP)respondToModal, "q@:");
    ObjC_registerClassPair(targetClass);
    id target = ((id (*)(id, SEL))objc_msgSend)((id)targetClass, ObjC_selRegisterName("new"));
    CHECK(target != nil);

    id button = NSButton_initWithFrame(NSButton_alloc(), CGRectMake(10, 10, 100, 30));
    CHECK(button != nil);
    NSButton_setTitle(button, title);
    NSButton_setBezelStyle(button, NSBezelStyleRounded);
    NSButton_setTarget(button, target);
    NSButton_setAction(button, action);
    NSView_addSubview(contentView, button);
    ObjC_release(button);
    ((void (*)(id, SEL, id))objc_msgSend)(button, ObjC_selRegisterName("performClick:"), nil);
    CHECK(clickedButton == button);

    id alert = NSAlert_init(NSAlert_alloc());
    CHECK(alert != nil);
    NSAlert_setAlertStyle(alert, NSAlertStyleWarning);
    NSAlert_setMessageText(alert, title);
    CHECK(NSAlert_addButtonWithTitle(alert, NSString_stringWithUTF8String("OK")) != nil);
    NSAlert_release(alert);
    CHECK(NSAlert_runModal(target) == expectedResponse);

    const char *reference = "Reference: AX-4812 · 日本語 · WS-90352";
    libcocoa_ref label = libcocoa_control_label(reference);
    BOOL (*label_flag)(id, SEL) = (BOOL (*)(id, SEL))objc_msgSend;
    SEL selectable = sel_registerName("isSelectable");
    SEL editable = sel_registerName("isEditable");
    CHECK(label && !libcocoa_label_set_selectable((libcocoa_ref)button, true));
    CHECK(libcocoa_label_set_selectable(label, true));
    CHECK(label_flag((id)label, selectable) && !label_flag((id)label, editable));
    NSUInteger (*line_break_mode)(id, SEL) = (NSUInteger (*)(id, SEL))objc_msgSend;
    SEL line_break = sel_registerName("lineBreakMode");
    CHECK(line_break_mode((id)label, line_break) == 4);
    CHECK(!libcocoa_label_set_truncation(NULL, LIBCOCOA_LABEL_TRUNCATE_HEAD));
    CHECK(!libcocoa_label_set_truncation((libcocoa_ref)button, LIBCOCOA_LABEL_TRUNCATE_HEAD));
    CHECK(libcocoa_label_set_truncation(label, LIBCOCOA_LABEL_TRUNCATE_HEAD));
    CHECK(line_break_mode((id)label, line_break) == 3);
    CHECK(libcocoa_label_set_truncation(label, LIBCOCOA_LABEL_TRUNCATE_MIDDLE));
    CHECK(!libcocoa_label_set_truncation(label, (libcocoa_label_truncation)99));
    CHECK(line_break_mode((id)label, line_break) == 5);
    CHECK(libcocoa_label_set_truncation(label, LIBCOCOA_LABEL_TRUNCATE_TAIL));
    CHECK(line_break_mode((id)label, line_break) == 4);
    CHECK(libcocoa_string_equal((libcocoa_ref)NSControl_stringValue((id)label), libcocoa_string_from_utf8(reference)));
    CHECK(label_flag((id)label, selectable) && !label_flag((id)label, editable));
    CHECK(libcocoa_label_set_selectable(label, false));
    CHECK(!label_flag((id)label, selectable));
    libcocoa_release(label);
    CHECK(!libcocoa_control_wrapping_label(NULL));
    CHECK(!libcocoa_control_wrapping_label("\xff"));
    if (class_getClassMethod(objc_getClass("NSTextField"), sel_registerName("wrappingLabelWithString:"))) {
        libcocoa_ref temporary = libcocoa_pool_create();
        libcocoa_ref wrapping = libcocoa_control_wrapping_label("Long explanatory label");
        libcocoa_pool_drain(temporary);
        CHECK(wrapping && !label_flag((id)wrapping, editable));
        CHECK(libcocoa_string_equal((libcocoa_ref)NSControl_stringValue((id)wrapping),
            libcocoa_string_from_utf8("Long explanatory label")));
        libcocoa_release(wrapping);
    }
    const char *identifier = "AX4812WarehouseDispatchConfirmationWS90352ReplacementPartsTrackingTokyoInboundCafe\u0301🚚";
    libcocoa_ref limited = libcocoa_control_wrapping_label(identifier);
    SEL max_lines = sel_registerName("maximumNumberOfLines");
    NSInteger (*line_limit)(id, SEL) = (NSInteger (*)(id, SEL))objc_msgSend;
    CHECK(limited && libcocoa_label_set_line_limit(limited, 1));
    CHECK(!libcocoa_label_set_line_limit(limited, SIZE_MAX));
    CHECK(line_limit((id)limited, max_lines) == 1);
    CHECK(!libcocoa_label_set_wrapping(NULL, LIBCOCOA_LABEL_WRAP_CHARACTER));
    CHECK(!libcocoa_label_set_wrapping((libcocoa_ref)button, LIBCOCOA_LABEL_WRAP_CHARACTER));
    CHECK(libcocoa_label_set_wrapping(limited, LIBCOCOA_LABEL_WRAP_CHARACTER));
    CHECK(!libcocoa_label_set_wrapping(limited, (libcocoa_label_wrapping)99));
    CHECK(line_break_mode((id)limited, line_break) == 1 && line_limit((id)limited, max_lines) == 1);
    CGSize (*size_that_fits)(id, SEL, CGSize) = (CGSize (*)(id, SEL, CGSize))objc_msgSend;
    SEL fit = sel_registerName("sizeThatFits:");
    CGSize available = CGSizeMake(120, 300);
    CGSize one_line = size_that_fits((id)limited, fit, available);
    CHECK(libcocoa_label_set_line_limit(limited, 0));
    CHECK(line_limit((id)limited, max_lines) == 0);
    CHECK(size_that_fits((id)limited, fit, available).height > one_line.height);
    CHECK(libcocoa_label_set_wrapping(limited, LIBCOCOA_LABEL_WRAP_WORD));
    CHECK(line_break_mode((id)limited, line_break) == 0);
    CHECK(!libcocoa_label_set_last_line_ellipsis(NULL, true));
    CHECK(!libcocoa_label_set_last_line_ellipsis((libcocoa_ref)button, true));
    CHECK(libcocoa_label_set_line_limit(limited, 2));
    id cell = ((id (*)(id, SEL))objc_msgSend)((id)limited, sel_registerName("cell"));
    SEL ellipsis = sel_registerName("truncatesLastVisibleLine");
    CHECK(cell && libcocoa_label_set_last_line_ellipsis(limited, true));
    CHECK(label_flag(cell, ellipsis) && line_limit((id)limited, max_lines) == 2);
    CHECK(line_break_mode((id)limited, line_break) == 0);
    CHECK(libcocoa_label_set_wrapping(limited, LIBCOCOA_LABEL_WRAP_CHARACTER));
    CHECK(label_flag(cell, ellipsis));
    CHECK(libcocoa_label_set_last_line_ellipsis(limited, false));
    CHECK(!label_flag(cell, ellipsis));
    CHECK(line_break_mode((id)limited, line_break) == 1 && line_limit((id)limited, max_lines) == 2);
    CGFloat (*get_width)(id, SEL) = (CGFloat (*)(id, SEL))objc_msgSend;
    SEL preferred_width = sel_registerName("preferredMaxLayoutWidth");
    CHECK(!libcocoa_label_set_preferred_width(NULL, 240));
    CHECK(!libcocoa_label_set_preferred_width((libcocoa_ref)button, 240));
    CHECK(libcocoa_label_set_preferred_width(limited, 240));
    CHECK(!libcocoa_label_set_preferred_width(limited, -1));
    CHECK(!libcocoa_label_set_preferred_width(limited, NAN));
    CHECK(!libcocoa_label_set_preferred_width(limited, INFINITY));
    CHECK(get_width((id)limited, preferred_width) == 240);
    CHECK(line_break_mode((id)limited, line_break) == 1 && line_limit((id)limited, max_lines) == 2);
    CHECK(libcocoa_label_set_line_limit(limited, 0));
    CGSize (*get_size)(id, SEL) = (CGSize (*)(id, SEL))objc_msgSend;
    SEL intrinsic = sel_registerName("intrinsicContentSize");
    CGSize wide = get_size((id)limited, intrinsic);
    CHECK(libcocoa_label_set_preferred_width(limited, 120));
    CGSize narrow = get_size((id)limited, intrinsic);
    CHECK(narrow.width < wide.width && narrow.height > wide.height);
    double narrow_height = -1;
    double wide_height;
    CHECK(!libcocoa_label_measure_height(NULL, 120, &narrow_height));
    CHECK(!libcocoa_label_measure_height((libcocoa_ref)button, 120, &narrow_height));
    CHECK(!libcocoa_label_measure_height(limited, 0, &narrow_height));
    CHECK(!libcocoa_label_measure_height(limited, -1, &narrow_height));
    CHECK(!libcocoa_label_measure_height(limited, NAN, &narrow_height));
    CHECK(!libcocoa_label_measure_height(limited, INFINITY, &narrow_height));
    CHECK(!libcocoa_label_measure_height(limited, 120, NULL));
    CHECK(narrow_height == -1);
    CHECK(libcocoa_label_measure_height(limited, 120, &narrow_height));
    CHECK(libcocoa_label_measure_height(limited, 240, &wide_height));
    CHECK(narrow_height > wide_height && wide_height > 0);
    CHECK(get_width((id)limited, preferred_width) == 120 && line_limit((id)limited, max_lines) == 0);
    CHECK(CGSizeEqualToSize(get_size((id)limited, intrinsic), narrow));
    CHECK(libcocoa_label_set_line_limit(limited, 1));
    double capped_height;
    CHECK(libcocoa_label_measure_height(limited, 120, &capped_height));
    CHECK(capped_height == one_line.height && capped_height < narrow_height);
    CHECK(line_limit((id)limited, max_lines) == 1 && line_break_mode((id)limited, line_break) == 1);
    CHECK(libcocoa_label_set_line_limit(limited, 0));
    CHECK(libcocoa_label_set_preferred_width(limited, 0));
    CHECK(get_width((id)limited, preferred_width) == 0);
    CHECK(libcocoa_string_equal((libcocoa_ref)NSControl_stringValue((id)limited), libcocoa_string_from_utf8(identifier)));
    libcocoa_release(limited);
    libcocoa_ref accent_label = libcocoa_control_label("Color");
    const libcocoa_rgba accent = {0.18, 0.52, 0.74, 1};
    const libcocoa_rgba invalid_accent = {0.18, 0.52, 0.74, 2};
    id (*label_color)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    SEL text_color = sel_registerName("textColor");
    CHECK(!libcocoa_label_set_text_color((libcocoa_ref)button, &accent));
    CHECK(libcocoa_label_set_text_color(accent_label, &accent));
    id colored = label_color((id)accent_label, text_color);
    CHECK(colored && !libcocoa_label_set_text_color(accent_label, &invalid_accent));
    CHECK(label_color((id)accent_label, text_color) == colored);
    CHECK(libcocoa_label_set_text_color(accent_label, NULL));
    CHECK(label_color((id)accent_label, text_color) ==
        label_color((id)objc_getClass("NSColor"), sel_registerName("labelColor")));
    SEL draws_background = sel_registerName("drawsBackground");
    SEL background_color = sel_registerName("backgroundColor");
    id original_text_color = label_color((id)accent_label, text_color);
    CHECK(!libcocoa_label_set_background_color((libcocoa_ref)button, &accent));
    CHECK(!libcocoa_label_set_background_color(accent_label, &invalid_accent));
    CHECK(!label_flag((id)accent_label, draws_background));
    CHECK(libcocoa_label_set_background_color(accent_label, &accent));
    id background = label_color((id)accent_label, background_color);
    CHECK(background && label_flag((id)accent_label, draws_background));
    CHECK(!libcocoa_label_set_background_color(accent_label, &invalid_accent));
    CHECK(label_color((id)accent_label, background_color) == background);
    CHECK(label_flag((id)accent_label, draws_background));
    CHECK(libcocoa_label_set_background_color(accent_label, NULL));
    CHECK(!label_flag((id)accent_label, draws_background));
    CHECK(label_color((id)accent_label, text_color) == original_text_color);
    NSInteger (*get_alignment)(id, SEL) = (NSInteger (*)(id, SEL))objc_msgSend;
    SEL alignment = sel_registerName("alignment");
    CHECK(!libcocoa_label_set_alignment((libcocoa_ref)button, LIBCOCOA_LABEL_ALIGN_LEFT));
    CHECK(libcocoa_label_set_wrapping(accent_label, LIBCOCOA_LABEL_WRAP_WORD));
    CHECK(libcocoa_label_set_alignment(accent_label, LIBCOCOA_LABEL_ALIGN_CENTER));
    CHECK(!libcocoa_label_set_alignment(accent_label, (libcocoa_label_alignment)99));
    CHECK(get_alignment((id)accent_label, alignment) == (TARGET_ABI_USES_IOS_VALUES ? 1 : 2));
    CHECK(libcocoa_label_set_alignment(accent_label, LIBCOCOA_LABEL_ALIGN_RIGHT));
    CHECK(get_alignment((id)accent_label, alignment) == (TARGET_ABI_USES_IOS_VALUES ? 2 : 1));
    CHECK(libcocoa_label_set_alignment(accent_label, LIBCOCOA_LABEL_ALIGN_NATURAL));
    CHECK(get_alignment((id)accent_label, alignment) == 4);
    CHECK(line_break_mode((id)accent_label, line_break) == 0);
    SEL font = sel_registerName("font");
    SEL font_family = sel_registerName("familyName");
    SEL font_traits = sel_registerName("traitsOfFont:");
    id font_manager = label_color((id)objc_getClass("NSFontManager"), sel_registerName("sharedFontManager"));
    NSUInteger (*traits_of_font)(id, SEL, id) = (NSUInteger (*)(id, SEL, id))objc_msgSend;
    id initial_font = label_color((id)accent_label, font);
    libcocoa_ref initial_family = (libcocoa_ref)label_color(initial_font, font_family);
    NSUInteger initial_traits = traits_of_font(font_manager, font_traits, initial_font);
    double initial_points = libcocoa_label_font_size(accent_label);
    CHECK(initial_family && initial_points > 0);
    CHECK(isnan(libcocoa_label_font_size(NULL)));
    CHECK(!libcocoa_label_set_font_size((libcocoa_ref)button, initial_points + 2));
    CHECK(!libcocoa_label_set_font_size(accent_label, NAN));
    CHECK(!libcocoa_label_set_font_size(accent_label, 0));
    CHECK(libcocoa_label_font_size(accent_label) == initial_points);
    CHECK(libcocoa_label_set_font_size(accent_label, initial_points + 3));
    CHECK(libcocoa_label_font_size(accent_label) == initial_points + 3);
    id larger_font = label_color((id)accent_label, font);
    CHECK(libcocoa_string_equal((libcocoa_ref)label_color(larger_font, font_family), initial_family));
    CHECK(traits_of_font(font_manager, font_traits, larger_font) == initial_traits);
    CHECK(libcocoa_label_set_font_size(accent_label, initial_points));
    libcocoa_release(accent_label);
    ObjC_release(window);
    ObjC_release(target);
    NSApplication_setMainMenu(app, nil);
    NSAutoreleasePool_drain(pool);
    return EXIT_SUCCESS;
}
