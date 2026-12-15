#include "libcocoa/image_view.h"
#include "libcocoa/common/types.h"
#include "color_internal.h"

#include <math.h>

extern const CGFloat NSFontWeightRegular __attribute__((weak_import));

enum {
    ImageScaleProportionallyDown = 0,
    ImageScaleAxesIndependently = 1,
    ImageScaleNone = 2,
    ImageScaleProportionallyUpOrDown = 3,
};

static bool is_kind_of(libcocoa_ref object, const char *class_name)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)(
        (id)object, sel_registerName("isKindOfClass:"), objc_getClass(class_name));
}

libcocoa_ref libcocoa_image_view_create(void)
{
    id view = ((id (*)(Class, SEL))objc_msgSend)(objc_getClass("NSImageView"), sel_registerName("alloc"));
    view = ((id (*)(id, SEL, CGRect))objc_msgSend)(view, sel_registerName("initWithFrame:"), CGRectZero);
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)(
        view, sel_registerName("setImageScaling:"), ImageScaleProportionallyUpOrDown);
    return (libcocoa_ref)view;
}

bool libcocoa_image_view_set_scaling(libcocoa_ref view, libcocoa_image_scaling scaling)
{
    if (!is_kind_of(view, "NSImageView")) return false;
    NSUInteger native;
    switch (scaling) {
        case LIBCOCOA_IMAGE_SCALE_FIT: native = ImageScaleProportionallyUpOrDown; break;
        case LIBCOCOA_IMAGE_SCALE_ACTUAL_SIZE: native = ImageScaleNone; break;
        case LIBCOCOA_IMAGE_SCALE_SHRINK_ONLY: native = ImageScaleProportionallyDown; break;
        case LIBCOCOA_IMAGE_SCALE_STRETCH: native = ImageScaleAxesIndependently; break;
        default: return false;
    }
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)((id)view, sel_registerName("setImageScaling:"), native);
    return true;
}

bool libcocoa_image_view_set_frame_style(libcocoa_ref view, libcocoa_image_frame frame)
{
    if (!is_kind_of(view, "NSImageView") || frame < LIBCOCOA_IMAGE_FRAME_NONE || frame > LIBCOCOA_IMAGE_FRAME_BUTTON) {
        return false;
    }
    /* libcocoa_image_frame values match NSImageFrameStyle. */
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)((id)view, sel_registerName("setImageFrameStyle:"), (NSUInteger)frame);
    return true;
}

bool libcocoa_image_view_set_alignment(libcocoa_ref view, libcocoa_image_alignment alignment)
{
    if (!is_kind_of(view, "NSImageView") || alignment < LIBCOCOA_IMAGE_ALIGN_CENTER ||
        alignment > LIBCOCOA_IMAGE_ALIGN_RIGHT) {
        return false;
    }
    /* libcocoa_image_alignment values match NSImageAlignment. */
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)((id)view, sel_registerName("setImageAlignment:"),
        (NSUInteger)alignment);
    return true;
}

bool libcocoa_image_view_set_animates(libcocoa_ref view, bool animates)
{
    if (!is_kind_of(view, "NSImageView")) return false;
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)view, sel_registerName("setAnimates:"), animates);
    return true;
}

libcocoa_ref libcocoa_image_view_copy_image(libcocoa_ref view)
{
    if (!is_kind_of(view, "NSImageView")) return NULL;
    id (*get_object)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    id image = get_object((id)view, sel_registerName("image"));
    return (libcocoa_ref)get_object(image, sel_registerName("copy"));
}

bool libcocoa_image_view_set_file(libcocoa_ref view, libcocoa_ref file_url)
{
    if (!is_kind_of(view, "NSImageView")) {
        return false;
    }

    id image = nil;
    if (file_url) {
        if (!is_kind_of(file_url, "NSURL") || !libcocoa_url_is_file(file_url)) {
            return false;
        }
        image = ((id (*)(Class, SEL))objc_msgSend)(objc_getClass("NSImage"), sel_registerName("alloc"));
        image = ((id (*)(id, SEL, id))objc_msgSend)(image, sel_registerName("initWithContentsOfURL:"), (id)file_url);
        if (!((BOOL (*)(id, SEL))objc_msgSend)(image, sel_registerName("isValid"))) {
            libcocoa_release((libcocoa_ref)image);
            return false;
        }
    }

    ((void (*)(id, SEL, id))objc_msgSend)((id)view, sel_registerName("setImage:"), image);
    libcocoa_release((libcocoa_ref)image);
    return true;
}

bool libcocoa_image_view_set_image(libcocoa_ref view, libcocoa_ref image)
{
    if (!is_kind_of(view, "NSImageView") || (image && !is_kind_of(image, "NSImage"))) {
        return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)((id)view, sel_registerName("setImage:"), (id)image);
    return true;
}

libcocoa_ref libcocoa_image_create_system_symbol(const char *name, const char *accessibility_description)
{
    Class cls = objc_getClass("NSImage");
    SEL make = sel_registerName("imageWithSystemSymbolName:accessibilityDescription:");
    if (!name || !*name || !class_getClassMethod(cls, make)) {
        return NULL;
    }
    libcocoa_ref symbol = libcocoa_string_from_utf8(name);
    libcocoa_ref label = accessibility_description ? libcocoa_string_from_utf8(accessibility_description) : NULL;
    if (!symbol || (accessibility_description && !label)) {
        return NULL;
    }
    id image = ((id (*)(Class, SEL, id, id))objc_msgSend)(cls, make, (id)symbol, (id)label);
    return libcocoa_retain((libcocoa_ref)image);
}

bool libcocoa_image_view_set_tint_color(libcocoa_ref view, const libcocoa_rgba *color)
{
    SEL set = sel_registerName("setContentTintColor:");
    if (!is_kind_of(view, "NSImageView") || !class_getInstanceMethod(object_getClass((id)view), set)) {
        return false;
    }
    id native = color ? libcocoa_color_make_srgb(*color) : nil;
    if (color && !native) {
        return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)((id)view, set, native);
    return true;
}

bool libcocoa_image_view_set_symbol_size(libcocoa_ref view, double points)
{
    SEL set = sel_registerName("setSymbolConfiguration:");
    if (!isfinite(points) || points < 0 || !is_kind_of(view, "NSImageView") ||
        !class_getInstanceMethod(object_getClass((id)view), set)) {
        return false;
    }
    id configuration = nil;
    if (points > 0) {
        Class cls = objc_getClass("NSImageSymbolConfiguration");
        SEL make = sel_registerName("configurationWithPointSize:weight:");
        if (&NSFontWeightRegular == NULL || !class_getClassMethod(cls, make)) {
            return false;
        }
        configuration = ((id (*)(Class, SEL, CGFloat, CGFloat))objc_msgSend)(cls, make, points, NSFontWeightRegular);
        if (!configuration) {
            return false;
        }
    }
    ((void (*)(id, SEL, id))objc_msgSend)((id)view, set, configuration);
    return true;
}
