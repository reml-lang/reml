#include "libcocoa/appkit/window.h"
#include "libcocoa/windows.h"
#include "libcocoa/common/objc_utils.h"
#include "color_internal.h"

#include <float.h>
#include <math.h>

extern id const NSAppearanceNameAqua __attribute__((weak_import));
extern id const NSAppearanceNameDarkAqua __attribute__((weak_import));

static bool is_kind_of(libcocoa_ref object, const char *class_name)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)(
        (id)object, sel_registerName("isKindOfClass:"), objc_getClass(class_name));
}

bool libcocoa_window_set_initial_focus(libcocoa_ref window, libcocoa_ref view)
{
    if (!is_kind_of(window, "NSWindow")) return false;
    if (view && (!is_kind_of(view, "NSView") ||
        ((id (*)(id, SEL))objc_msgSend)((id)view, sel_registerName("window")) != (id)window)) {
        return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)((id)window, sel_registerName("setInitialFirstResponder:"), (id)view);
    return true;
}

bool libcocoa_window_set_default_button(libcocoa_ref window, libcocoa_ref button)
{
    if (!is_kind_of(window, "NSWindow")) return false;
    id cell = nil;
    if (button) {
        if (!is_kind_of(button, "NSButton") ||
            ((id (*)(id, SEL))objc_msgSend)((id)button, sel_registerName("window")) != (id)window) {
            return false;
        }
        cell = ((id (*)(id, SEL))objc_msgSend)((id)button, sel_registerName("cell"));
        if (!is_kind_of((libcocoa_ref)cell, "NSButtonCell")) return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)((id)window, sel_registerName("setDefaultButtonCell:"), cell);
    return true;
}

bool libcocoa_window_set_title(libcocoa_ref window, const char *title)
{
    if (!is_kind_of(window, "NSWindow") || !title) return false;
    id text = NSString_stringWithUTF8String(title);
    if (!text) return false;
    NSWindow_setTitle((id)window, text);
    return true;
}

bool libcocoa_window_set_shadow(libcocoa_ref window, bool has_shadow)
{
    if (!is_kind_of(window, "NSWindow")) return false;
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)window, sel_registerName("setHasShadow:"), has_shadow);
    return true;
}

bool libcocoa_window_set_background_color(libcocoa_ref window, const libcocoa_rgba *color)
{
    if (!is_kind_of(window, "NSWindow")) return false;
    id native = color ? libcocoa_color_make_srgb(*color) : nil;
    if (color && !native) return false;
    ((void (*)(id, SEL, id))objc_msgSend)((id)window, sel_registerName("setBackgroundColor:"), native);
    return true;
}

bool libcocoa_window_set_title_visible(libcocoa_ref window, bool visible)
{
    if (!is_kind_of(window, "NSWindow")) return false;
    SEL set = sel_registerName("setTitleVisibility:");
    if (!class_getInstanceMethod(object_getClass((id)window), set)) return false;
    enum { title_visible = 0, title_hidden = 1 };
    ((void (*)(id, SEL, long))objc_msgSend)((id)window, set, visible ? title_visible : title_hidden);
    return true;
}

bool libcocoa_window_set_content_resize_increments(libcocoa_ref window, double width, double height)
{
    if (!is_kind_of(window, "NSWindow") || !isfinite(width) || !isfinite(height) || width <= 0 || height <= 0) {
        return false;
    }
    ((void (*)(id, SEL, CGSize))objc_msgSend)((id)window, sel_registerName("setContentResizeIncrements:"),
        CGSizeMake(width, height));
    return true;
}

bool libcocoa_window_set_content_aspect_ratio(libcocoa_ref window, double width, double height)
{
    if (!is_kind_of(window, "NSWindow")) return false;
    if (width != 0 || height != 0) {
        if (!isfinite(width) || !isfinite(height) || width <= 0 || height <= 0) return false;
        double ratio = width / height;
        if (!isfinite(ratio) || ratio == 0) return false;
    }
    ((void (*)(id, SEL, CGSize))objc_msgSend)((id)window, sel_registerName("setContentAspectRatio:"),
        CGSizeMake(width, height));
    return true;
}

static CGSize content_size_property(libcocoa_ref window, const char *name)
{
    return ((CGSize (*)(id, SEL))objc_msgSend)((id)window, sel_registerName(name));
}

bool libcocoa_window_set_content_maximum(libcocoa_ref window, double width, double height)
{
    if (!is_kind_of(window, "NSWindow") || !isfinite(width) || !isfinite(height) || width < 0 || height < 0) {
        return false;
    }
    CGSize minimum = content_size_property(window, "contentMinSize");
    CGSize maximum = CGSizeMake(width == 0 ? FLT_MAX : width, height == 0 ? FLT_MAX : height);
    if (maximum.width < minimum.width || maximum.height < minimum.height) return false;
    ((void (*)(id, SEL, CGSize))objc_msgSend)((id)window, sel_registerName("setContentMaxSize:"), maximum);
    return true;
}

bool libcocoa_window_size_within_limits(libcocoa_ref window, double width, double height)
{
    if (!is_kind_of(window, "NSWindow") || !isfinite(width) || !isfinite(height) || width <= 0 || height <= 0) {
        return false;
    }
    CGSize minimum = content_size_property(window, "contentMinSize");
    CGSize maximum = content_size_property(window, "contentMaxSize");
    if (minimum.width > maximum.width || minimum.height > maximum.height) return false;
    libcocoa_window_size(window, fmin(fmax(width, minimum.width), maximum.width),
                         fmin(fmax(height, minimum.height), maximum.height));
    return true;
}

static bool frame_name_in_use(id window, libcocoa_ref name) {
    id app = ((id (*)(Class, SEL))objc_msgSend)(objc_getClass("NSApplication"), sel_registerName("sharedApplication"));
    libcocoa_ref windows = (libcocoa_ref)((id (*)(id, SEL))objc_msgSend)(app, sel_registerName("windows"));
    size_t count = libcocoa_array_count(windows);
    SEL autosave_name = sel_registerName("frameAutosaveName");
    for (size_t index = 0; index < count; ++index) {
        id existing = (id)libcocoa_array_at(windows, index);
        if (existing != window) {
            libcocoa_ref current = (libcocoa_ref)((id (*)(id, SEL))objc_msgSend)(existing, autosave_name);
            if (libcocoa_string_equal(current, name)) {
                return true;
            }
        }
    }
    return false;
}

bool libcocoa_window_set_frame_autosave_name(libcocoa_ref window, const char *name) {
    id native = (id)window;
    if (!is_kind_of(window, "NSWindow")) {
        return false;
    }
    id value = name && *name ? NSString_stringWithUTF8String(name) : (id)CFSTR("");
    if (!value || (name && *name && frame_name_in_use(native, (libcocoa_ref)value))) {
        return false;
    }
    return ((BOOL (*)(id, SEL, id))objc_msgSend)(native, sel_registerName("setFrameAutosaveName:"), value);
}

bool libcocoa_window_set_represented_file(libcocoa_ref window, libcocoa_ref file_url)
{
    if (!is_kind_of(window, "NSWindow") ||
        (file_url && (!is_kind_of(file_url, "NSURL") || !libcocoa_url_is_file(file_url)))) {
        return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)((id)window, sel_registerName("setRepresentedURL:"), (id)file_url);
    return true;
}

bool libcocoa_window_document_edited(libcocoa_ref window)
{
    return is_kind_of(window, "NSWindow") &&
        ((BOOL (*)(id, SEL))objc_msgSend)((id)window, sel_registerName("isDocumentEdited"));
}

bool libcocoa_window_set_document_edited(libcocoa_ref window, bool edited)
{
    if (!is_kind_of(window, "NSWindow")) {
        return false;
    }
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)window, sel_registerName("setDocumentEdited:"), edited);
    return true;
}

bool libcocoa_window_set_appearance(libcocoa_ref window, libcocoa_window_appearance appearance)
{
    SEL setter = sel_registerName("setAppearance:");
    if (!is_kind_of(window, "NSWindow") || !class_getInstanceMethod(objc_getClass("NSWindow"), setter)) {
        return false;
    }
    id selected = nil;
    if (appearance != LIBCOCOA_APPEARANCE_SYSTEM) {
        id name = nil;
        if (appearance == LIBCOCOA_APPEARANCE_LIGHT && &NSAppearanceNameAqua) {
            name = NSAppearanceNameAqua;
        } else if (appearance == LIBCOCOA_APPEARANCE_DARK && &NSAppearanceNameDarkAqua) {
            name = NSAppearanceNameDarkAqua;
        }
        if (!name) {
            return false;
        }
        selected = ((id (*)(Class, SEL, id))objc_msgSend)(
            objc_getClass("NSAppearance"), sel_registerName("appearanceNamed:"), name);
        if (!selected) {
            return false;
        }
    }
    ((void (*)(id, SEL, id))objc_msgSend)((id)window, setter, selected);
    return true;
}

bool libcocoa_window_set_subtitle(libcocoa_ref window, const char *subtitle)
{
    SEL setter = sel_registerName("setSubtitle:");
    if (!is_kind_of(window, "NSWindow") || !class_getInstanceMethod(objc_getClass("NSWindow"), setter)) {
        return false;
    }
    id text = subtitle ? NSString_stringWithUTF8String(subtitle) : (id)CFSTR("");
    if (!text) {
        return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)((id)window, setter, text);
    return true;
}

id NSWindow_alloc(void) {
    id windowClass = (id)objc_getClass("NSWindow");
    return ((id (*)(id, SEL))objc_msgSend)(windowClass, sel_registerName("alloc"));
}

id NSWindow_initWithContentRect(id window, CGRect contentRect, NSUInteger styleMask, NSInteger backing, BOOL defer) {
    return ((id (*)(id, SEL, CGRect, NSUInteger, NSUInteger, BOOL))objc_msgSend)(window, sel_registerName("initWithContentRect:styleMask:backing:defer:"), contentRect, styleMask, (NSUInteger)backing, defer);
}

void NSWindow_setTitle(id window, id title) {
    ((void (*)(id, SEL, id))objc_msgSend)(window, sel_registerName("setTitle:"), title);
}

void NSWindow_makeKeyAndOrderFront(id window, id sender) {
    ((void (*)(id, SEL, id))objc_msgSend)(window, sel_registerName("makeKeyAndOrderFront:"), sender);
}

void NSWindow_close(id window) {
    ((void (*)(id, SEL))objc_msgSend)(window, sel_registerName("close"));
}

id NSWindow_contentView(id window) {
    return ((id (*)(id, SEL))objc_msgSend)(window, sel_registerName("contentView"));
}

bool libcocoa_window_set_movable_by_background(libcocoa_ref window, bool movable)
{
    if (!is_kind_of(window, "NSWindow")) {
        return false;
    }
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)window, sel_registerName("setMovableByWindowBackground:"), movable);
    return true;
}

bool libcocoa_window_set_movable(libcocoa_ref window, bool movable)
{
    SEL setter = sel_registerName("setMovable:");
    if (!is_kind_of(window, "NSWindow") || !class_getInstanceMethod(object_getClass((id)window), setter)) {
        return false;
    }
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)window, setter, movable);
    return true;
}

bool libcocoa_window_set_titlebar_separator(libcocoa_ref window, libcocoa_titlebar_separator separator)
{
    SEL setter = sel_registerName("setTitlebarSeparatorStyle:");
    if (!is_kind_of(window, "NSWindow") || separator < LIBCOCOA_TITLEBAR_SEPARATOR_AUTOMATIC ||
        separator > LIBCOCOA_TITLEBAR_SEPARATOR_SHADOW || !class_getInstanceMethod(object_getClass((id)window), setter)) {
        return false;
    }
    /* The libcocoa values match NSTitlebarSeparatorStyle. */
    ((void (*)(id, SEL, NSInteger))objc_msgSend)((id)window, setter, (NSInteger)separator);
    return true;
}

bool libcocoa_window_set_titlebar_transparent(libcocoa_ref window, bool transparent)
{
    SEL setter = sel_registerName("setTitlebarAppearsTransparent:");
    if (!is_kind_of(window, "NSWindow") || !class_getInstanceMethod(object_getClass((id)window), setter)) {
        return false;
    }
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)window, setter, transparent);
    return true;
}

bool libcocoa_window_set_full_size_content(libcocoa_ref window, bool full_size)
{
    enum { Titled = 1UL << 0, FullSizeContent = 1UL << 15 };
    if (!is_kind_of(window, "NSWindow") ||
        !class_getInstanceMethod(object_getClass((id)window), sel_registerName("contentLayoutRect"))) {
        return false;
    }
    NSUInteger style = ((NSUInteger (*)(id, SEL))objc_msgSend)((id)window, sel_registerName("styleMask"));
    if (!(style & Titled)) {
        return false;
    }
    NSUInteger updated = full_size ? style | FullSizeContent : style & ~(NSUInteger)FullSizeContent;
    if (updated != style) {
        ((void (*)(id, SEL, NSUInteger))objc_msgSend)((id)window, sel_registerName("setStyleMask:"), updated);
    }
    return true;
}
