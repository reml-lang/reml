#include "libcocoa/appkit/button.h"
#include "libcocoa/appkit/control.h"
#include "libcocoa/interface.h"
#include "control_action.h"
#include "color_internal.h"
#include "text_alignment.h"
#include "text_font.h"

#include <limits.h>
#include <math.h>

typedef struct {
    libcocoa_callback callback;
    void *context;
} ControlAction;

static char action_key;

static bool is_button(libcocoa_ref button)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)((id)button, sel_registerName("isKindOfClass:"),
        objc_getClass("NSButton"));
}

static bool set_button_image(libcocoa_ref button, libcocoa_ref image, SEL setter)
{
    if (!is_button(button) || (image &&
        !((BOOL (*)(id, SEL, Class))objc_msgSend)((id)image, sel_registerName("isKindOfClass:"),
            objc_getClass("NSImage")))) {
        return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)((id)button, setter, (id)image);
    return true;
}

bool libcocoa_button_set_image(libcocoa_ref button, libcocoa_ref image)
{
    return set_button_image(button, image, sel_registerName("setImage:"));
}

bool libcocoa_button_set_title(libcocoa_ref button, const char *title)
{
    if (!is_button(button) || !title) return false;
    libcocoa_ref text = libcocoa_string_from_utf8(title);
    if (!text) return false;
    NSButton_setTitle((id)button, (id)text);
    return true;
}

bool libcocoa_button_set_key_equivalent(libcocoa_ref button, const char *key, unsigned modifiers)
{
    const unsigned known = LIBCOCOA_BUTTON_KEY_CONTROL | LIBCOCOA_BUTTON_KEY_OPTION | LIBCOCOA_BUTTON_KEY_COMMAND;
    if (!is_button(button) || (modifiers & ~known)) return false;
    CFStringRef text = key ? (CFStringRef)libcocoa_string_from_utf8(key) : CFSTR("");
    if (!text || CFStringGetLength(text) > 1) return false;

    enum { control_mask = 1u << 18, option_mask = 1u << 19, command_mask = 1u << 20 };
    NSUInteger mask = 0;
    if (modifiers & LIBCOCOA_BUTTON_KEY_CONTROL) mask |= control_mask;
    if (modifiers & LIBCOCOA_BUTTON_KEY_OPTION) mask |= option_mask;
    if (modifiers & LIBCOCOA_BUTTON_KEY_COMMAND) mask |= command_mask;
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)((id)button, sel_registerName("setKeyEquivalentModifierMask:"), mask);
    ((void (*)(id, SEL, id))objc_msgSend)((id)button, sel_registerName("setKeyEquivalent:"), (id)text);
    return true;
}

bool libcocoa_control_set_enabled(libcocoa_ref control, bool enabled)
{
    id native = (id)control;
    if (!((BOOL (*)(id, SEL, Class))objc_msgSend)(native, sel_registerName("isKindOfClass:"),
            objc_getClass("NSControl"))) {
        return false;
    }
    ((void (*)(id, SEL, BOOL))objc_msgSend)(native, sel_registerName("setEnabled:"), enabled);
    return true;
}

bool libcocoa_control_set_size(libcocoa_ref control, libcocoa_control_size size)
{
    id native = (id)control;
    Class cls = objc_getClass("NSControl");
    SEL set = sel_registerName("setControlSize:");
    if (size < LIBCOCOA_CONTROL_SIZE_REGULAR || size > LIBCOCOA_CONTROL_SIZE_MINI ||
        !((BOOL (*)(id, SEL, Class))objc_msgSend)(native, sel_registerName("isKindOfClass:"), cls) ||
        !class_getInstanceMethod(object_getClass(native), set)) {
        return false;
    }
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)(native, set, size);
    return true;
}

static void invoke_action(id target, SEL command, id sender)
{
    (void)command;
    (void)sender;
    ControlAction action = *(ControlAction *)object_getIndexedIvars(target);
    action.callback(action.context);
}

static Class action_class(void)
{
    static Class cls;
    if (cls) {
        return cls;
    }
    Class candidate = objc_allocateClassPair(objc_getClass("NSObject"), "LibcocoaControlTarget", 0);
    if (!candidate) {
        return Nil;
    }
    if (!class_addMethod(candidate, sel_registerName("libcocoaControlAction:"), (IMP)invoke_action, "v@:@")) {
        objc_disposeClassPair(candidate);
        return Nil;
    }
    objc_registerClassPair(candidate);
    cls = candidate;
    return cls;
}

bool libcocoa_control_bind_action(libcocoa_ref control, libcocoa_callback callback, void *context)
{
    id target = nil;
    SEL command = NULL;
    if (callback) {
        Class cls = action_class();
        target = cls ? class_createInstance(cls, sizeof(ControlAction)) : nil;
        if (!target) {
            return false;
        }
        ControlAction *action = object_getIndexedIvars(target);
        *action = (ControlAction){callback, context};
        command = sel_registerName("libcocoaControlAction:");
    }
    ((void (*)(id, SEL, id))objc_msgSend)((id)control, sel_registerName("setTarget:"), target);
    ((void (*)(id, SEL, SEL))objc_msgSend)((id)control, sel_registerName("setAction:"), command);
    objc_setAssociatedObject((id)control, &action_key, target, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    libcocoa_release((libcocoa_ref)target);
    return true;
}

void NSControl_setStringValue(id control, id value) {
    ((void (*)(id, SEL, id))objc_msgSend)(control, sel_registerName("setStringValue:"), value);
}

id NSControl_stringValue(id control) {
    return ((id (*)(id, SEL))objc_msgSend)(control, sel_registerName("stringValue"));
}

static bool is_label(libcocoa_ref label)
{
    id native = (id)label;
    BOOL (*flag)(id, SEL) = (BOOL (*)(id, SEL))objc_msgSend;
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)(native, sel_registerName("isKindOfClass:"),
        objc_getClass("NSTextField")) && !flag(native, sel_registerName("isEditable")) &&
        !flag(native, sel_registerName("isBezeled")) && !flag(native, sel_registerName("isBordered"));
}

static bool set_label_line_break_mode(libcocoa_ref label, NSUInteger mode)
{
    SEL setter = sel_registerName("setLineBreakMode:");
    if (!is_label(label) || !class_getInstanceMethod(object_getClass((id)label), setter)) {
        return false;
    }
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)((id)label, setter, mode);
    return true;
}

bool libcocoa_label_set_selectable(libcocoa_ref label, bool selectable)
{
    if (!is_label(label)) {
        return false;
    }
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)label, sel_registerName("setSelectable:"), selectable);
    return true;
}

libcocoa_ref libcocoa_control_wrapping_label(const char *value)
{
    Class field = objc_getClass("NSTextField");
    SEL create = sel_registerName("wrappingLabelWithString:");
    if (!value || !class_getClassMethod(field, create)) {
        return NULL;
    }
    libcocoa_ref text = libcocoa_string_from_utf8(value);
    if (!text) {
        return NULL;
    }
    id label = ((id (*)(Class, SEL, id))objc_msgSend)(field, create, (id)text);
    return libcocoa_retain((libcocoa_ref)label);
}

bool libcocoa_label_set_line_limit(libcocoa_ref label, size_t lines)
{
    SEL setter = sel_registerName("setMaximumNumberOfLines:");
    if (lines > LONG_MAX || !is_label(label) || !class_getInstanceMethod(object_getClass((id)label), setter)) {
        return false;
    }
    ((void (*)(id, SEL, NSInteger))objc_msgSend)((id)label, setter, (NSInteger)lines);
    return true;
}

bool libcocoa_label_set_text_color(libcocoa_ref label, const libcocoa_rgba *color)
{
    if (!is_label(label)) {
        return false;
    }
    Class color_class = objc_getClass("NSColor");
    SEL semantic = sel_registerName("labelColor");
    if (!class_getClassMethod(color_class, semantic)) {
        return false;
    }
    id text = color ? libcocoa_color_make_srgb(*color) :
        ((id (*)(Class, SEL))objc_msgSend)(color_class, semantic);
    if (!text) {
        return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)((id)label, sel_registerName("setTextColor:"), text);
    return true;
}

bool libcocoa_label_set_truncation(libcocoa_ref label, libcocoa_label_truncation position)
{
    enum { TruncateHead = 3, TruncateTail = 4, TruncateMiddle = 5 }; /* NSLineBreakMode */
    NSUInteger mode;
    switch (position) {
        case LIBCOCOA_LABEL_TRUNCATE_HEAD: mode = TruncateHead; break;
        case LIBCOCOA_LABEL_TRUNCATE_MIDDLE: mode = TruncateMiddle; break;
        case LIBCOCOA_LABEL_TRUNCATE_TAIL: mode = TruncateTail; break;
        default: return false;
    }
    return set_label_line_break_mode(label, mode);
}

bool libcocoa_label_set_wrapping(libcocoa_ref label, libcocoa_label_wrapping wrapping)
{
    enum { WrapWords = 0, WrapCharacters = 1 }; /* NSLineBreakMode */
    switch (wrapping) {
        case LIBCOCOA_LABEL_WRAP_WORD: return set_label_line_break_mode(label, WrapWords);
        case LIBCOCOA_LABEL_WRAP_CHARACTER: return set_label_line_break_mode(label, WrapCharacters);
        default: return false;
    }
}

bool libcocoa_label_set_last_line_ellipsis(libcocoa_ref label, bool enabled)
{
    if (!is_label(label)) {
        return false;
    }
    id native = (id)label;
    id cell = ((id (*)(id, SEL))objc_msgSend)(native, sel_registerName("cell"));
    SEL setter = sel_registerName("setTruncatesLastVisibleLine:");
    if (!cell || !class_getInstanceMethod(object_getClass(cell), setter)) {
        return false;
    }
    void (*set_flag)(id, SEL, BOOL) = (void (*)(id, SEL, BOOL))objc_msgSend;
    set_flag(cell, setter, enabled);
    set_flag(native, sel_registerName("setNeedsDisplay:"), YES);
    return true;
}

bool libcocoa_label_set_preferred_width(libcocoa_ref label, double points)
{
    SEL setter = sel_registerName("setPreferredMaxLayoutWidth:");
    if (!isfinite(points) || points < 0 || !is_label(label) ||
        !class_getInstanceMethod(object_getClass((id)label), setter)) {
        return false;
    }
    ((void (*)(id, SEL, CGFloat))objc_msgSend)((id)label, setter, points);
    return true;
}

bool libcocoa_label_measure_height(libcocoa_ref label, double width, double *height)
{
    SEL measure = sel_registerName("sizeThatFits:");
    if (!height || !isfinite(width) || width <= 0 || !is_label(label) ||
        !class_getInstanceMethod(object_getClass((id)label), measure)) {
        return false;
    }
    CGSize size = ((CGSize (*)(id, SEL, CGSize))objc_msgSend)(
        (id)label, measure, CGSizeMake(width, CGFLOAT_MAX));
    if (!isfinite(size.height) || size.height < 0) {
        return false;
    }
    *height = size.height;
    return true;
}

bool libcocoa_label_set_background_color(libcocoa_ref label, const libcocoa_rgba *color)
{
    if (!is_label(label)) {
        return false;
    }
    id native = (id)label;
    if (color) {
        id background = libcocoa_color_make_srgb(*color);
        if (!background) {
            return false;
        }
        ((void (*)(id, SEL, id))objc_msgSend)(native, sel_registerName("setBackgroundColor:"), background);
    }
    ((void (*)(id, SEL, BOOL))objc_msgSend)(native, sel_registerName("setDrawsBackground:"), color != NULL);
    return true;
}

bool libcocoa_label_set_alignment(libcocoa_ref label, libcocoa_label_alignment alignment)
{
    if (alignment < LIBCOCOA_LABEL_ALIGN_LEFT || alignment > LIBCOCOA_LABEL_ALIGN_NATURAL || !is_label(label)) {
        return false;
    }
    ((void (*)(id, SEL, NSInteger))objc_msgSend)((id)label, sel_registerName("setAlignment:"),
        text_alignment_to_native(alignment));
    return true;
}

static id label_font(libcocoa_ref label)
{
    return is_label(label)
        ? ((id (*)(id, SEL))objc_msgSend)((id)label, sel_registerName("font"))
        : nil;
}

double libcocoa_label_font_size(libcocoa_ref label)
{
    id font = label_font(label);
    return font ? text_font_point_size(font) : NAN;
}

bool libcocoa_label_set_font_size(libcocoa_ref label, double points)
{
    id font = label_font(label);
    id resized = text_font_at_size(font, points);
    if (!resized) {
        return false;
    }
    if (resized != font) {
        ((void (*)(id, SEL, id))objc_msgSend)((id)label, sel_registerName("setFont:"), resized);
    }
    return true;
}

bool libcocoa_button_set_image_position(libcocoa_ref button, libcocoa_button_image_position position)
{
    if (!is_button(button) || position < LIBCOCOA_BUTTON_IMAGE_NONE ||
        position > LIBCOCOA_BUTTON_IMAGE_TRAILING || position == 6) {
        return false;
    }
    /* The public options use their corresponding NSCellImagePosition values. */
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)(
        (id)button, sel_registerName("setImagePosition:"), (NSUInteger)position);
    return true;
}

static bool set_button_color(libcocoa_ref button, const libcocoa_rgba *color, SEL setter)
{
    if (!is_button(button) || !class_getInstanceMethod(object_getClass((id)button), setter)) {
        return false;
    }
    id native = color ? libcocoa_color_make_srgb(*color) : nil;
    if (color && !native) {
        return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)((id)button, setter, native);
    return true;
}

bool libcocoa_button_set_bezel_color(libcocoa_ref button, const libcocoa_rgba *color)
{
    return set_button_color(button, color, sel_registerName("setBezelColor:"));
}

bool libcocoa_button_set_bordered(libcocoa_ref button, bool bordered)
{
    if (!is_button(button)) {
        return false;
    }
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)button, sel_registerName("setBordered:"), bordered);
    return true;
}

bool libcocoa_button_set_bezel_style(libcocoa_ref button, libcocoa_button_bezel_style style)
{
    if (!is_button(button) || style < LIBCOCOA_BUTTON_BEZEL_PUSH || style > LIBCOCOA_BUTTON_BEZEL_ACCESSORY) {
        return false;
    }
    const NSInteger styles[] = {1, 2, 11, 12}; /* NSBezelStyle */
    NSButton_setBezelStyle((id)button, styles[style]);
    return true;
}

bool libcocoa_button_set_content_tint(libcocoa_ref button, const libcocoa_rgba *color)
{
    return set_button_color(button, color, sel_registerName("setContentTintColor:"));
}

bool libcocoa_button_set_image_hugs_title(libcocoa_ref button, bool adjacent)
{
    SEL setter = sel_registerName("setImageHugsTitle:");
    if (!is_button(button) || !class_getInstanceMethod(object_getClass((id)button), setter)) {
        return false;
    }
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)button, setter, adjacent);
    return true;
}

bool libcocoa_checkbox_get_state(libcocoa_ref checkbox, libcocoa_check_state *state)
{
    if (!state || !is_button(checkbox)) {
        return false;
    }
    NSInteger native = ((NSInteger (*)(id, SEL))objc_msgSend)((id)checkbox, sel_registerName("state"));
    *state = (libcocoa_check_state)native;
    return true;
}

bool libcocoa_checkbox_set_state(libcocoa_ref checkbox, libcocoa_check_state state)
{
    if (!is_button(checkbox) || state < LIBCOCOA_CHECK_MIXED || state > LIBCOCOA_CHECK_ON ||
        (state == LIBCOCOA_CHECK_MIXED &&
         !((BOOL (*)(id, SEL))objc_msgSend)((id)checkbox, sel_registerName("allowsMixedState")))) {
        return false;
    }
    ((void (*)(id, SEL, NSInteger))objc_msgSend)((id)checkbox, sel_registerName("setState:"), (NSInteger)state);
    return true;
}

bool libcocoa_checkbox_set_allows_mixed(libcocoa_ref checkbox, bool allowed)
{
    libcocoa_check_state previous;
    if (!libcocoa_checkbox_get_state(checkbox, &previous)) {
        return false;
    }
    if (!allowed && previous == LIBCOCOA_CHECK_MIXED) {
        libcocoa_checkbox_set_checked(checkbox, false);
    }
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)checkbox, sel_registerName("setAllowsMixedState:"), allowed);
    return true;
}

bool libcocoa_button_set_alternate_image(libcocoa_ref button, libcocoa_ref image)
{
    return set_button_image(button, image, sel_registerName("setAlternateImage:"));
}
