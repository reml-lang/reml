#ifndef LIBCOCOA_IMAGE_VIEW_H
#define LIBCOCOA_IMAGE_VIEW_H

#include "color_well.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Main thread, macOS 10.5+. Creates an owned NSImageView that fits the image while
 * preserving its aspect ratio. */
libcocoa_ref libcocoa_image_view_create(void);

typedef enum {
    LIBCOCOA_IMAGE_SCALE_FIT,
    LIBCOCOA_IMAGE_SCALE_ACTUAL_SIZE,
    LIBCOCOA_IMAGE_SCALE_SHRINK_ONLY,
    LIBCOCOA_IMAGE_SCALE_STRETCH,
} libcocoa_image_scaling;

/* Main thread. Fits proportionally, displays at the image's own size
 * in points, scales down proportionally only when needed, or stretches
 * each axis independently to fill the available image area.
 * Invalid modes leave the current scaling unchanged. */
bool libcocoa_image_view_set_scaling(libcocoa_ref view, libcocoa_image_scaling scaling);

typedef enum {
    LIBCOCOA_IMAGE_FRAME_NONE,
    LIBCOCOA_IMAGE_FRAME_PHOTO,
    LIBCOCOA_IMAGE_FRAME_GRAY_BEZEL,
    LIBCOCOA_IMAGE_FRAME_GROOVE,
    LIBCOCOA_IMAGE_FRAME_BUTTON
} libcocoa_image_frame;
/* Sets the native frame around the image while keeping its content. */
bool libcocoa_image_view_set_frame_style(libcocoa_ref view, libcocoa_image_frame frame);

typedef enum {
    LIBCOCOA_IMAGE_ALIGN_CENTER,
    LIBCOCOA_IMAGE_ALIGN_TOP,
    LIBCOCOA_IMAGE_ALIGN_TOP_LEFT,
    LIBCOCOA_IMAGE_ALIGN_TOP_RIGHT,
    LIBCOCOA_IMAGE_ALIGN_LEFT,
    LIBCOCOA_IMAGE_ALIGN_BOTTOM,
    LIBCOCOA_IMAGE_ALIGN_BOTTOM_LEFT,
    LIBCOCOA_IMAGE_ALIGN_BOTTOM_RIGHT,
    LIBCOCOA_IMAGE_ALIGN_RIGHT
} libcocoa_image_alignment;
/* Positions the image within its view without changing its scaling. */
bool libcocoa_image_view_set_alignment(libcocoa_ref view, libcocoa_image_alignment alignment);
/* Controls automatic playback of animated GIFs. Static images and the
 * currently loaded image are retained. */
bool libcocoa_image_view_set_animates(libcocoa_ref view, bool animates);

/* Main thread. Displays a borrowed NSImage, which the view retains.
 * Pass NULL to clear. Invalid objects leave the current image unchanged. */
bool libcocoa_image_view_set_image(libcocoa_ref view, libcocoa_ref image);

/* Main thread. Returns an owned NSImage copy of the displayed image,
 * or NULL for an empty or invalid view. Release it with libcocoa_release.
 * The copy can be used after changing or destroying the view. */
libcocoa_ref libcocoa_image_view_copy_image(libcocoa_ref view);

/* Main thread. Loads an image from a borrowed file NSURL. Pass NULL to
 * clear the image. On failure, returns false and keeps the current image. */
bool libcocoa_image_view_set_file(libcocoa_ref view, libcocoa_ref file_url);

/* Main thread, macOS 11+. Returns an owned SF Symbol image for a UTF-8
 * symbol name and an optional accessibility description. Returns NULL for
 * an unknown symbol, invalid UTF-8 or unavailability. Release with libcocoa_release. */
libcocoa_ref libcocoa_image_create_system_symbol(const char *name, const char *accessibility_description);

/* Main thread, macOS 10.14+. Sets the sRGB RGBA tint used for template
 * images. Pass NULL to use the system tint. */
bool libcocoa_image_view_set_tint_color(libcocoa_ref view, const libcocoa_rgba *color);

/* Main thread, macOS 11+. Configures SF Symbols in regular weight at the
 * specified finite point size. Pass zero to clear the view's configuration. */
bool libcocoa_image_view_set_symbol_size(libcocoa_ref view, double points);

#ifdef __cplusplus
}
#endif

#endif
