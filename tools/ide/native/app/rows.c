#include "rows.h"

#include <draw/draw.h>
#include <textlayout/textlayout.h>

#include <math.h>
#include <stdlib.h>
#include <string.h>

static const uint32_t NOTE = 0xff8a8f98;

struct rows {
    tl_engine *fonts;
    dr_context *draw;
    uint8_t *pixels;
    size_t size;
    uint32_t note;
};

rows *rows_create(float font_size)
{
    rows *painter = calloc(1, sizeof(*painter));
    if (!painter) return NULL;
    painter->note = NOTE;
    painter->fonts = tl_engine_create(NULL, font_size);
    if (painter->fonts) painter->draw = dr_create(painter->fonts);
    if (!painter->draw) {
        rows_destroy(painter);
        return NULL;
    }
    return painter;
}

void rows_destroy(rows *painter)
{
    if (!painter) return;
    dr_destroy(painter->draw);
    tl_engine_destroy(painter->fonts);
    free(painter->pixels);
    free(painter);
}

void rows_set_note_color(rows *painter, uint32_t color) { painter->note = color; }

double rows_height(const rows *painter)
{
    return ceil(tl_engine_metrics(painter->fonts).line_height) + 2;
}

double rows_text_width(rows *painter, const char *text)
{
    tl_line *line = tl_line_create(painter->fonts, text, strlen(text));
    const double width = line ? tl_line_width(line) : 0;
    tl_line_destroy(line);
    return width;
}

void rows_paint(rows *painter, uisurface *surface, uisurface_rect area, double offset,
                const row_item *items, size_t count, uint32_t background)
{
    const uisurface_metrics metrics = uisurface_get_metrics(surface);
    uisurface_pixels pixels;
    if (uisurface_project(surface, area, &pixels) != UISURFACE_OK || !pixels.width || !pixels.height) return;
    const size_t stride = (size_t)pixels.width * 4, size = stride * pixels.height;
    if (size > painter->size) {
        uint8_t *grown = realloc(painter->pixels, size);
        if (!grown) return;
        painter->pixels = grown;
        painter->size = size;
    }
    if (!dr_begin(painter->draw, painter->pixels, (int)pixels.width, (int)pixels.height, stride,
                  (float)pixels.x, (float)pixels.y, (float)metrics.scale)) return;
    dr_fill(painter->draw, (float)area.x - 1, (float)area.y - 1, (float)area.width + 2,
            (float)area.height + 2, background);
    const double height = rows_height(painter);
    const tl_metrics font = tl_engine_metrics(painter->fonts);
    for (size_t i = (size_t)(offset / height); i < count; ++i) {
        const double top = area.y + (double)i * height - offset;
        if (top >= area.y + area.height) break;
        const row_item *item = &items[i];
        if (item->background) {
            dr_fill(painter->draw, (float)area.x, (float)top, (float)area.width, (float)height, item->background);
        }
        const float baseline = (float)(top + (height - font.ascent - font.descent) / 2 + font.ascent);
        double note_width = 0;
        tl_line *note = item->note ? tl_line_create(painter->fonts, item->note, strlen(item->note)) : NULL;
        if (note) note_width = tl_line_width(note) + 8;
        tl_line *text = item->text ? tl_line_create(painter->fonts, item->text, strlen(item->text)) : NULL;
        if (text) {
            dr_line(painter->draw, text, (float)area.x + 8 + item->indent, baseline, item->color, NULL, 0);
        }
        if (note) {
            /* The note covers the end of a long text. */
            const double x = area.x + area.width - note_width;
            dr_fill(painter->draw, (float)x - 4, (float)top, (float)note_width + 4, (float)height,
                    item->background ? item->background : background);
            dr_line(painter->draw, note, (float)x, baseline, painter->note, NULL, 0);
        }
        tl_line_destroy(text);
        tl_line_destroy(note);
    }
    dr_end(painter->draw);
    uisurface_update(surface, metrics.generation, &area, painter->pixels, stride, size);
}
