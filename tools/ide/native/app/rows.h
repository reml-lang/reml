#ifndef IDE_ROWS_H
#define IDE_ROWS_H

#include <uisurface/uisurface.h>

#include <stdint.h>

/* Paints a rectangle of single line text rows, for the file list, the status
 * line and the completion list. */

typedef struct rows rows;

typedef struct {
    const char *text;   /* NULL for an empty row. */
    const char *note;   /* Shown dimmed at the right. */
    float indent;
    uint32_t color, background; /* A zero background uses the area's. */
} row_item;

rows *rows_create(float font_size);
void rows_destroy(rows *painter);
double rows_height(const rows *painter);
/* The width a text takes in a row, without margins. */
double rows_text_width(rows *painter, const char *text);
/* The colour of the notes at the right. */
void rows_set_note_color(rows *painter, uint32_t color);
/* Fills the area and paints items from its top, shifted up by offset. */
void rows_paint(rows *painter, uisurface *surface, uisurface_rect area, double offset,
                const row_item *items, size_t count, uint32_t background);

#endif
