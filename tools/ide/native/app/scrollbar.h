#ifndef IDE_SCROLLBAR_H
#define IDE_SCROLLBAR_H

#include <uisurface/uisurface.h>

#include <stdbool.h>
#include <stdint.h>

/* Scroll bars beside a view: which ones a frame needs, where their thumbs are,
 * what clicking and dragging them does, and their pixels. Positions are surface
 * coordinates, and offsets and lengths are logical units. */

#define SCROLLBAR_SIZE 12.0

typedef struct {
    uisurface_rect track;  /* Empty while not shown. */
    bool vertical;
    double content, view, offset; /* Lengths along the bar. */
} scrollbar;

typedef struct {
    uisurface_rect view;   /* What is left for the content. */
    uisurface_rect corner; /* Between two bars, or empty. */
    scrollbar vertical, horizontal;
} scroll_area;

/* Shows a bar along each axis whose content does not fit, or which is already
 * scrolled. A frame too small for a bar gets none. */
scroll_area scrollbar_layout(uisurface_rect frame, double content_width, double content_height,
                             double offset_x, double offset_y);

bool scrollbar_contains(const scrollbar *bar, double x, double y);
uisurface_rect scrollbar_thumb(const scrollbar *bar);
/* A press on the thumb starts a drag and stores where it was held in grab.
 * A press elsewhere moves one view toward it and stores a negative grab.
 * Returns the new offset. */
double scrollbar_press(const scrollbar *bar, double x, double y, double *grab);
/* The offset that keeps the held part of the thumb under the pointer. */
double scrollbar_drag(const scrollbar *bar, double x, double y, double grab);

/* Whether two bars look the same. */
bool scrollbar_same(const scrollbar *left, const scrollbar *right);
/* Paints the track in the background colour and the thumb in a mix of it and
 * the foreground colour. Does nothing for a bar that is not shown. */
void scrollbar_paint(uisurface *surface, const scrollbar *bar, uint32_t background, uint32_t foreground);
void scrollbar_fill(uisurface *surface, uisurface_rect area, uint32_t color);

#endif
