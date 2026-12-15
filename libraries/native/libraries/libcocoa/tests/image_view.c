#include <libcocoa/image_view.h>
#include <libcocoa/libcocoa.h>

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

/* Two opaque pixels, red and green, in a 2 by 1 PNG. */
static const unsigned char png[] = {
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d,
    0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x01,
    0x08, 0x06, 0x00, 0x00, 0x00, 0xf4, 0x22, 0x7f, 0x8a, 0x00, 0x00, 0x00,
    0x0e, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x04, 0x01, 0x10, 0xf8, 0x03, 0xfd, 0x4e, 0x95, 0xc1, 0x6f, 0x00,
    0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
};

static id current_image(libcocoa_ref view)
{
    return ((id (*)(id, SEL))objc_msgSend)((id)view, sel_registerName("image"));
}

int main(void)
{
    char path[] = "/tmp/libcocoa-image.XXXXXX";
    int file = mkstemp(path);
    CHECK(file >= 0);
    CHECK(write(file, png, sizeof(png)) == (ssize_t)sizeof(png));
    CHECK(close(file) == 0);
    char invalid_path[] = "/tmp/libcocoa-invalid-image.XXXXXX";
    file = mkstemp(invalid_path);
    CHECK(file >= 0);
    CHECK(write(file, "invalid", 7) == 7);
    CHECK(close(file) == 0);

    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(NSApplication_sharedApplication());
    libcocoa_ref view = libcocoa_image_view_create();
    CHECK(view && !current_image(view));
    libcocoa_ref url = libcocoa_url_from_path(libcocoa_string_from_utf8(path));
    CHECK(url && libcocoa_image_view_set_file(view, url));
    id image = current_image(view);
    CHECK(image);
    BOOL (*get_flag)(id, SEL) = (BOOL (*)(id, SEL))objc_msgSend;
    SEL animates = sel_registerName("animates");
    CHECK(!libcocoa_image_view_set_animates(NULL, true));
    CHECK(libcocoa_image_view_set_animates(view, false));
    CHECK(!get_flag((id)view, animates) && current_image(view) == image);
    CHECK(libcocoa_image_view_set_animates(view, true));
    CHECK(get_flag((id)view, animates) && current_image(view) == image);
    CGSize size = ((CGSize (*)(id, SEL))objc_msgSend)(image, sel_registerName("size"));
    CHECK(size.width == 2 && size.height == 1);
    NSUInteger (*get_scaling)(id, SEL) = (NSUInteger (*)(id, SEL))objc_msgSend;
    SEL scaling = sel_registerName("imageScaling");
    CHECK(get_scaling((id)view, scaling) == 3);
    SEL frame = sel_registerName("imageFrameStyle");
    CHECK(libcocoa_image_view_set_frame_style(view, LIBCOCOA_IMAGE_FRAME_PHOTO));
    CHECK(!libcocoa_image_view_set_frame_style(view, (libcocoa_image_frame)99));
    CHECK(get_scaling((id)view, frame) == 1 && current_image(view) == image);
    CHECK(libcocoa_image_view_set_frame_style(view, LIBCOCOA_IMAGE_FRAME_NONE));
    CHECK(get_scaling((id)view, frame) == 0 && current_image(view) == image);
    SEL alignment = sel_registerName("imageAlignment");
    CHECK(libcocoa_image_view_set_alignment(view, LIBCOCOA_IMAGE_ALIGN_BOTTOM_RIGHT));
    CHECK(!libcocoa_image_view_set_alignment(view, (libcocoa_image_alignment)99));
    CHECK(get_scaling((id)view, alignment) == 7 && current_image(view) == image);
    CHECK(libcocoa_image_view_set_alignment(view, LIBCOCOA_IMAGE_ALIGN_CENTER));
    CHECK(get_scaling((id)view, alignment) == 0);
    CHECK(libcocoa_image_view_set_scaling(view, LIBCOCOA_IMAGE_SCALE_ACTUAL_SIZE));
    CHECK(!libcocoa_image_view_set_scaling(view, (libcocoa_image_scaling)99));
    CHECK(get_scaling((id)view, scaling) == 2 && current_image(view) == image);
    CHECK(libcocoa_image_view_set_scaling(view, LIBCOCOA_IMAGE_SCALE_FIT));
    CHECK(get_scaling((id)view, scaling) == 3);

    CHECK(libcocoa_image_view_set_scaling(view, LIBCOCOA_IMAGE_SCALE_SHRINK_ONLY));
    CHECK(!libcocoa_image_view_set_scaling(view, (libcocoa_image_scaling)99));
    CHECK(get_scaling((id)view, scaling) == 0 && current_image(view) == image);
    CHECK(!libcocoa_image_view_set_scaling(NULL, LIBCOCOA_IMAGE_SCALE_STRETCH));
    CHECK(libcocoa_image_view_set_scaling(view, LIBCOCOA_IMAGE_SCALE_STRETCH));
    CHECK(!libcocoa_image_view_set_scaling(view, (libcocoa_image_scaling)99));
    CHECK(get_scaling((id)view, scaling) == 1 && current_image(view) == image);

    CHECK(unlink(path) == 0);
    CHECK(!libcocoa_image_view_set_file(view, url));
    libcocoa_ref invalid = libcocoa_url_from_path(libcocoa_string_from_utf8(invalid_path));
    CHECK(invalid && !libcocoa_image_view_set_file(view, invalid));
    CHECK(unlink(invalid_path) == 0);
    libcocoa_ref web = libcocoa_url_from_string(libcocoa_string_from_utf8("https://example.invalid/image.png"));
    CHECK(web && !libcocoa_image_view_set_file(view, web));
    CHECK(!libcocoa_image_view_set_file(view, libcocoa_string_from_utf8(path)));
    CHECK(!libcocoa_image_view_set_file(NULL, url));
    CHECK(current_image(view) == image);
    CHECK(!libcocoa_image_view_copy_image(NULL));
    libcocoa_ref temporary = libcocoa_pool_create();
    libcocoa_ref snapshot = libcocoa_image_view_copy_image(view);
    libcocoa_pool_drain(temporary);
    CHECK(snapshot && snapshot != (libcocoa_ref)image);
    CHECK(libcocoa_image_view_set_file(view, NULL));
    CHECK(!current_image(view));
    libcocoa_release(view);
    libcocoa_ref thumbnail = libcocoa_image_view_create();
    CHECK(thumbnail && !libcocoa_image_view_copy_image(thumbnail));
    CHECK(libcocoa_image_view_set_image(thumbnail, snapshot));
    libcocoa_release(snapshot);
    CGSize copied_size = ((CGSize (*)(id, SEL))objc_msgSend)(current_image(thumbnail), sel_registerName("size"));
    CHECK(copied_size.width == 2 && copied_size.height == 1);
    CHECK(!libcocoa_image_create_system_symbol(NULL, NULL));
    CHECK(!libcocoa_image_create_system_symbol("star", "\xff"));
    CHECK(!libcocoa_image_create_system_symbol("no.such.libcocoa.symbol", NULL));
    if (class_getClassMethod(objc_getClass("NSImage"), sel_registerName("imageWithSystemSymbolName:accessibilityDescription:"))) {
        libcocoa_ref inner = libcocoa_pool_create();
        libcocoa_ref star = libcocoa_image_create_system_symbol("star", "Outline star");
        libcocoa_pool_drain(inner);
        CHECK(star && libcocoa_image_view_set_image(thumbnail, star));
        libcocoa_release(star);
        CHECK(get_flag(current_image(thumbnail), sel_registerName("isValid")));
    }
    const libcocoa_rgba gold = {0.90, 0.58, 0.12, 1};
    const libcocoa_rgba invalid_tint = {3, 0, 0, 1};
    id (*get_tint)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    SEL tint = sel_registerName("contentTintColor");
    CHECK(!libcocoa_image_view_set_tint_color(NULL, &gold));
    if (class_getInstanceMethod(objc_getClass("NSImageView"), tint)) {
        CHECK(libcocoa_image_view_set_tint_color(thumbnail, &gold));
        id color = get_tint((id)thumbnail, tint);
        CHECK(color && !libcocoa_image_view_set_tint_color(thumbnail, &invalid_tint));
        CHECK(get_tint((id)thumbnail, tint) == color);
        CHECK(libcocoa_image_view_set_tint_color(thumbnail, NULL));
        CHECK(!get_tint((id)thumbnail, tint));
    }
    SEL config = sel_registerName("symbolConfiguration");
    CHECK(!libcocoa_image_view_set_symbol_size(NULL, 35));
    if (class_getInstanceMethod(objc_getClass("NSImageView"), config)) {
        CHECK(libcocoa_image_view_set_symbol_size(thumbnail, 44));
        id large = get_tint((id)thumbnail, config);
        id (*configured)(id, SEL, id) = (id (*)(id, SEL, id))objc_msgSend;
        CGSize (*image_size)(id, SEL) = (CGSize (*)(id, SEL))objc_msgSend;
        SEL with_config = sel_registerName("imageWithSymbolConfiguration:");
        SEL get_size = sel_registerName("size");
        id source = current_image(thumbnail);
        CHECK(large && source);
        CGSize before = image_size(configured(source, with_config, large), get_size);
        CHECK(before.width > 20 && !libcocoa_image_view_set_symbol_size(thumbnail, NAN));
        CHECK(!libcocoa_image_view_set_symbol_size(thumbnail, -1));
        CGSize after = image_size(configured(source, with_config, get_tint((id)thumbnail, config)), get_size);
        CHECK(CGSizeEqualToSize(before, after));
        CHECK(libcocoa_image_view_set_symbol_size(thumbnail, 0));
        CHECK(!get_tint((id)thumbnail, config));
    }
    libcocoa_release(thumbnail);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
