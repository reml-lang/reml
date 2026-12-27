#include <stdbool.h>
#include <math.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>

#include <draw/draw.h>

#include "capi/sk_canvas.h"
#include "capi/sk_color_space.h"
#include "capi/sk_data.h"
#include "capi/sk_images.h"
#include "capi/sk_font.h"
#include "capi/sk_image_info.h"
#include "capi/sk_paint.h"
#include "capi/sk_point.h"
#include "capi/sk_rect.h"
#include "capi/sk_surface.h"
#include "capi/sk_surfaces.h"
#if defined(__linux__)
#include <textlayout/pango.h>
#include "capi/sk_font_mgr.h"
#include "capi/sk_font_mgr_fontconfig.h"
#elif defined(_WIN32)
#include <textlayout/directwrite.h>
#include "handles/static_sk_typeface.h"
sk_typeface_t reml_typeface_from_directwrite(void *factory, const void *face);
#else
#include <textlayout/coretext.h>
#include "capi/sk_typeface_mac.h"
#endif

/* SkColorType and SkAlphaType values. */
enum { COLOR_RGBA_8888 = 4, ALPHA_PREMULTIPLIED = 2, EDGING_ANTIALIAS = 1, CACHED_FONTS = 64 };

struct dr_context {
    const tl_engine *engine;
#if defined(__linux__)
    sk_font_mgr_t manager;
#endif
    reskia_font_t *fonts[CACHED_FONTS];
    reskia_paint_t *paint;
    sk_surface_t surface;
    reskia_canvas_t *canvas;
    int saved;
    dr_space_run space;
    void *space_data;
};

struct dr_image {
    sk_image_t handle;
};

static sk_image_info_t rgba_info(int width, int height)
{
    sk_color_space_t space = SkColorSpace_MakeSRGB();
    if (!space) return 0;
    sk_image_info_t info = SkImageInfo_MakeWithColorSpace(width, height, COLOR_RGBA_8888,
                                                        ALPHA_PREMULTIPLIED, space);
    static_sk_color_space_delete(space);
    return info;
}

dr_context *dr_create(const tl_engine *fonts)
{
    dr_context *context = calloc(1, sizeof(*context));
    if (!context) return NULL;
    context->engine = fonts;
    context->paint = SkPaint_new();
    if (!context->paint) {
        free(context);
        return NULL;
    }
    SkPaint_setAntiAlias(context->paint, true);
    return context;
}

void dr_destroy(dr_context *context)
{
    if (!context) return;
    dr_end(context);
    for (size_t i = 0; i < CACHED_FONTS; ++i) SkFont_delete(context->fonts[i]);
#if defined(__linux__)
    if (context->manager) static_sk_font_mgr_delete(context->manager);
#endif
    SkPaint_delete(context->paint);
    free(context);
}

bool dr_begin(dr_context *context, void *rgba, int width, int height, size_t stride,
              float left, float top, float scale)
{
    if (!context || context->canvas || !rgba || width <= 0 || height <= 0 ||
        (size_t)width > SIZE_MAX / 4 || stride < (size_t)width * 4 ||
        (size_t)height > SIZE_MAX / stride || !isfinite(left) || !isfinite(top) ||
        !isfinite(scale) || scale <= 0) return false;
    const sk_image_info_t info = rgba_info(width, height);
    if (!info) return false;
    context->surface = SkSurfaces_WrapPixels(static_sk_image_info_get_ptr(info), rgba, stride, NULL);
    static_sk_image_info_delete(info);
    if (!context->surface) return false;
    context->canvas = SkSurface_getCanvas(static_sk_surface_get_ptr(context->surface));
    if (!context->canvas) {
        static_sk_surface_delete(context->surface);
        context->surface = 0;
        return false;
    }
    context->saved = SkCanvas_save(context->canvas);
    SkCanvas_translate(context->canvas, -left, -top);
    SkCanvas_scale(context->canvas, scale, scale);
    return true;
}

bool dr_begin_canvas(dr_context *context, reskia_canvas_t *canvas, float scale)
{
    if (!context || context->canvas || !canvas || !isfinite(scale) || scale <= 0) return false;
    context->canvas = canvas;
    context->saved = SkCanvas_save(canvas);
    SkCanvas_scale(canvas, scale, scale);
    return true;
}

void dr_save(dr_context *context)
{
    if (context->canvas) SkCanvas_save(context->canvas);
}

bool dr_restore(dr_context *context)
{
    if (!context->canvas || SkCanvas_getSaveCount(context->canvas) <= context->saved + 1) return false;
    SkCanvas_restore(context->canvas);
    return true;
}

void dr_translate(dr_context *context, float x, float y)
{
    if (context->canvas) SkCanvas_translate(context->canvas, x, y);
}

void dr_scale(dr_context *context, float x, float y)
{
    if (context->canvas) SkCanvas_scale(context->canvas, x, y);
}

void dr_rotate(dr_context *context, float degrees)
{
    if (context->canvas) SkCanvas_rotate(context->canvas, degrees);
}

void dr_clip(dr_context *context, float x, float y, float width, float height)
{
    if (!context->canvas) return;
    sk_rect_t rect = SkRect_MakeXYWH(x, y, width, height);
    SkCanvas_clipRect(context->canvas, static_sk_rect_get_ptr(rect), false);
    static_sk_rect_delete(rect);
}

void dr_stroke(dr_context *context, float x, float y, float x2, float y2, float width, uint32_t color)
{
    if (!context->canvas) return;
    SkPaint_setStrokeWidth(context->paint, width);
    SkPaint_setColor(context->paint, color);
    SkCanvas_drawLineXY(context->canvas, x, y, x2, y2, context->paint);
}

dr_image *dr_image_create(const uint8_t *pixels, size_t length, int width, int height)
{
    if (!pixels || width <= 0 || height <= 0 || (size_t)width > SIZE_MAX / 4 ||
        (size_t)height > length / ((size_t)width * 4)) return NULL;
    size_t stride = (size_t)width * 4;
    sk_image_info_t info = rgba_info(width, height);
    if (!info) return NULL;
    sk_data_t data = SkData_MakeWithCopy(pixels, stride * (size_t)height);
    sk_image_t handle = data ? SkImages_RasterFromData(static_sk_image_info_get_ptr(info), data, stride) : 0;
    if (data) static_sk_data_delete(data);
    static_sk_image_info_delete(info);
    if (!handle) return NULL;
    dr_image *image = malloc(sizeof(*image));
    if (!image) static_sk_image_delete(handle);
    else image->handle = handle;
    return image;
}

void dr_image_destroy(dr_image *image)
{
    if (!image) return;
    static_sk_image_delete(image->handle);
    free(image);
}

void dr_draw_image(dr_context *context, const dr_image *image, float x, float y)
{
    if (context->canvas && image) SkCanvas_drawImage(context->canvas, image->handle, x, y);
}

void dr_fill(dr_context *context, float x, float y, float width, float height, uint32_t color)
{
    if (!context->canvas) return;
    const sk_rect_t rect = SkRect_MakeXYWH(x, y, width, height);
    SkPaint_setColor(context->paint, color);
    SkCanvas_drawRect(context->canvas, rect, context->paint);
    static_sk_rect_delete(rect);
}

static const reskia_font_t *font_for(dr_context *context, uint32_t identifier)
{
    if (!context->engine || identifier >= CACHED_FONTS) return NULL;
    if (!context->fonts[identifier]) {
#if defined(__linux__)
        /* 代替フォントでも Pango が選んだファイルとフェイス番号をそのまま使う。 */
        int index;
        const char *path = tl_pango_font(context->engine, identifier, &index);
        if (!path) return NULL;
        if (!context->manager) context->manager = CSkia_SkFontMgr_New_FontConfig(NULL);
        if (!context->manager) return NULL;
        const sk_typeface_t typeface = SkFontMgr_makeFromFile(
            static_sk_font_mgr_get_ptr(context->manager), path, index);
#elif defined(_WIN32)
        const sk_typeface_t typeface = reml_typeface_from_directwrite(
            tl_directwrite_factory(context->engine), tl_directwrite_font(context->engine, identifier));
#else
        const sk_typeface_t typeface =
            Mac_SkMakeTypefaceFromCTFont(tl_coretext_font(context->engine, identifier));
#endif
        if (!typeface) return NULL;
        reskia_font_t *font = SkFont_newWithTypefaceAndSize(typeface, (float)tl_engine_metrics(context->engine).size);
        static_sk_typeface_delete(typeface);
        if (!font) return NULL;
        SkFont_setSubpixel(font, true);
        SkFont_setEdging(font, EDGING_ANTIALIAS);
        context->fonts[identifier] = font;
    }
    return context->fonts[identifier];
}

static uint32_t color_at(uint32_t offset, uint32_t color, const dr_span *spans, size_t count)
{
    size_t low = 0, high = count;
    while (low < high) {
        const size_t middle = low + (high - low) / 2;
        if (spans[middle].end <= offset) low = middle + 1;
        else high = middle;
    }
    return low < count && spans[low].start <= offset ? spans[low].color : color;
}

static bool draw_line(dr_context *context, dr_context *fonts, const tl_line *line, float x,
                      float baseline, uint32_t color, const dr_span *spans, size_t span_count)
{
    if (!context->canvas || !fonts || !line) return false;
    const sk_point_t origin = SkPoint_Make(x, baseline);
    if (!origin) return false;
    bool complete = true;
    tl_run run;
    for (size_t i = 0; tl_line_run(line, i, &run); ++i) {
        const reskia_font_t *font = font_for(fonts, run.font);
        if (!font) {
            complete = false;
            continue;
        }
        /* Draw each stretch of one colour together. */
        for (size_t first = 0, end; first < run.count; first = end) {
            const uint32_t paint = color_at(run.offsets[first], color, spans, span_count);
            for (end = first + 1; end < run.count; ++end) {
                if (color_at(run.offsets[end], color, spans, span_count) != paint) break;
            }
            SkPaint_setColor(context->paint, paint);
            /* tl_point and SkPoint are both two floats. */
            SkCanvas_drawGlyphsAtPositions(context->canvas, (int)(end - first), run.glyphs + first,
                                           (const reskia_point_t *)(run.positions + first), origin, font,
                                           context->paint);
        }
    }
    static_sk_point_delete(origin);
    return complete;
}

void dr_line(dr_context *context, const tl_line *line, float x, float baseline, uint32_t color,
             const dr_span *spans, size_t span_count)
{
    draw_line(context, context, line, x, baseline, color, spans, span_count);
}

bool dr_execute(dr_context *context, const dr_command *commands, size_t count)
{
    if (!context || !context->canvas || (count && !commands)) return false;
    for (size_t i = 0; i < count; ++i) {
        const dr_command *c = &commands[i];
        const float *a = c->args;
        for (int j = 0; j < 5; ++j) if (!isfinite(a[j])) return false;
        switch (c->op) {
        case DR_FILL: dr_fill(context, a[0], a[1], a[2], a[3], c->color); break;
        case DR_STROKE: dr_stroke(context, a[0], a[1], a[2], a[3], a[4], c->color); break;
        case DR_SAVE: dr_save(context); break;
        case DR_RESTORE: if (!dr_restore(context)) return false; break;
        case DR_TRANSLATE: dr_translate(context, a[0], a[1]); break;
        case DR_SCALE: dr_scale(context, a[0], a[1]); break;
        case DR_ROTATE: dr_rotate(context, a[0]); break;
        case DR_CLIP: dr_clip(context, a[0], a[1], a[2], a[3]); break;
        case DR_IMAGE:
            if (!c->resource) return false;
            dr_draw_image(context, c->resource, a[0], a[1]);
            break;
        case DR_TEXT:
            if (!draw_line(context, c->fonts, c->resource, a[0], a[1], c->color, NULL, 0)) return false;
            break;
        case DR_SCENE:
        case DR_FORGET:
            if (!context->space || !context->space(context->space_data, c)) return false;
            break;
        default: return false;
        }
    }
    return true;
}

void dr_set_space(dr_context *context, dr_space_run run, void *data)
{
    context->space = run;
    context->space_data = data;
}

void dr_end(dr_context *context)
{
    if (!context || !context->canvas) return;
    SkCanvas_restoreToCount(context->canvas, context->saved);
    if (context->surface) static_sk_surface_delete(context->surface);
    context->surface = 0;
    context->canvas = NULL;
}
