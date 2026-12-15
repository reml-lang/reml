#include "scrollbar.h"

#include <math.h>
#include <stdlib.h>
#include <string.h>

static const double MIN_THUMB = 24, INSET = 2.5, THUMB_MIX = 0.3;

scroll_area scrollbar_layout(uisurface_rect frame, double content_width, double content_height,
                             double offset_x, double offset_y)
{
    const bool room = frame.width >= 3 * SCROLLBAR_SIZE && frame.height >= 3 * SCROLLBAR_SIZE;
    bool vertical = room && (content_height > frame.height || offset_y > 0);
    const bool horizontal = room && (offset_x > 0 || content_width > frame.width - (vertical ? SCROLLBAR_SIZE : 0));
    /* The horizontal bar takes height, which may call for the vertical one. */
    if (room && horizontal && content_height > frame.height - SCROLLBAR_SIZE) vertical = true;

    scroll_area area = {0};
    area.view = frame;
    if (vertical) area.view.width -= SCROLLBAR_SIZE;
    if (horizontal) area.view.height -= SCROLLBAR_SIZE;
    area.vertical.vertical = true;
    if (vertical) {
        area.vertical.track = (uisurface_rect){frame.x + area.view.width, frame.y, SCROLLBAR_SIZE, area.view.height};
    }
    if (horizontal) {
        area.horizontal.track = (uisurface_rect){frame.x, frame.y + area.view.height, area.view.width, SCROLLBAR_SIZE};
    }
    if (vertical && horizontal) {
        area.corner = (uisurface_rect){frame.x + area.view.width, frame.y + area.view.height,
                                       SCROLLBAR_SIZE, SCROLLBAR_SIZE};
    }
    area.vertical.view = area.view.height;
    area.vertical.offset = offset_y;
    area.vertical.content = fmax(content_height, offset_y + area.view.height);
    area.horizontal.view = area.view.width;
    area.horizontal.offset = offset_x;
    area.horizontal.content = fmax(content_width, offset_x + area.view.width);
    return area;
}

static bool shown(const scrollbar *bar) { return bar->track.width > 0 && bar->track.height > 0; }

bool scrollbar_contains(const scrollbar *bar, double x, double y)
{
    return shown(bar) && x >= bar->track.x && y >= bar->track.y &&
           x < bar->track.x + bar->track.width && y < bar->track.y + bar->track.height;
}

static double track_length(const scrollbar *bar) { return bar->vertical ? bar->track.height : bar->track.width; }

static double thumb_length(const scrollbar *bar)
{
    const double track = track_length(bar);
    const double length = bar->content > 0 ? track * bar->view / bar->content : track;
    return fmin(track, fmax(MIN_THUMB, length));
}

/* From the start of the track to the start of the thumb. */
static double thumb_start(const scrollbar *bar)
{
    const double range = bar->content - bar->view;
    if (range <= 0) return 0;
    const double part = fmin(1, fmax(0, bar->offset / range));
    return (track_length(bar) - thumb_length(bar)) * part;
}

uisurface_rect scrollbar_thumb(const scrollbar *bar)
{
    if (!shown(bar)) return (uisurface_rect){0};
    const uisurface_rect track = bar->track;
    const double start = thumb_start(bar), length = thumb_length(bar);
    return bar->vertical ? (uisurface_rect){track.x, track.y + start, track.width, length}
                         : (uisurface_rect){track.x + start, track.y, length, track.height};
}

static double clamp(const scrollbar *bar, double offset)
{
    return fmax(0, fmin(offset, bar->content - bar->view));
}

static double along(const scrollbar *bar, double x, double y)
{
    return bar->vertical ? y - bar->track.y : x - bar->track.x;
}

double scrollbar_press(const scrollbar *bar, double x, double y, double *grab)
{
    const double at = along(bar, x, y), start = thumb_start(bar);
    if (at >= start && at < start + thumb_length(bar)) {
        *grab = at - start;
        return bar->offset;
    }
    *grab = -1;
    return clamp(bar, bar->offset + (at < start ? -bar->view : bar->view));
}

double scrollbar_drag(const scrollbar *bar, double x, double y, double grab)
{
    const double room = track_length(bar) - thumb_length(bar);
    if (grab < 0 || room <= 0) return bar->offset;
    return clamp(bar, (along(bar, x, y) - grab) / room * (bar->content - bar->view));
}

static bool same_rect(uisurface_rect a, uisurface_rect b)
{
    return a.x == b.x && a.y == b.y && a.width == b.width && a.height == b.height;
}

bool scrollbar_same(const scrollbar *left, const scrollbar *right)
{
    return same_rect(left->track, right->track) && same_rect(scrollbar_thumb(left), scrollbar_thumb(right));
}

static unsigned char mix(uint32_t under, uint32_t over, int shift, double amount)
{
    const double a = (under >> shift) & 0xff, b = (over >> shift) & 0xff;
    return (unsigned char)(a + (b - a) * amount + 0.5);
}

/* Fills the area, with a rounded bar of the thumb inside it. */
static void paint(uisurface *surface, uisurface_rect area, uisurface_rect thumb, uint32_t background,
                  uint32_t foreground)
{
    const uisurface_metrics metrics = uisurface_get_metrics(surface);
    uisurface_pixels pixels;
    if (uisurface_project(surface, area, &pixels) != UISURFACE_OK || !pixels.width || !pixels.height) return;
    const size_t stride = (size_t)pixels.width * 4, size = stride * pixels.height;
    unsigned char *rgba = malloc(size);
    if (!rgba) return;
    /* The rounded ends are half circles around the ends of the middle line. */
    const double radius = fmin(thumb.width, thumb.height) / 2;
    const double left = thumb.x + radius, right = thumb.x + thumb.width - radius;
    const double top = thumb.y + radius, bottom = thumb.y + thumb.height - radius;
    for (uint32_t row = 0; row < pixels.height; ++row) {
        const double y = (pixels.y + row + 0.5) / metrics.scale;
        const double dy = fmax(0, fmax(top - y, y - bottom));
        for (uint32_t column = 0; column < pixels.width; ++column) {
            const double x = (pixels.x + column + 0.5) / metrics.scale;
            const double dx = fmax(0, fmax(left - x, x - right));
            const double cover = radius <= 0 ? 0 :
                fmin(1, fmax(0, (radius - hypot(dx, dy)) * metrics.scale + 0.5));
            unsigned char *pixel = rgba + (size_t)row * stride + (size_t)column * 4;
            for (int channel = 0; channel < 3; ++channel) {
                pixel[channel] = mix(background, foreground, 16 - channel * 8, cover * THUMB_MIX);
            }
            pixel[3] = 0xff;
        }
    }
    uisurface_update(surface, metrics.generation, &area, rgba, stride, size);
    free(rgba);
}

void scrollbar_paint(uisurface *surface, const scrollbar *bar, uint32_t background, uint32_t foreground)
{
    if (!shown(bar)) return;
    uisurface_rect thumb = scrollbar_thumb(bar);
    thumb.x += INSET;
    thumb.y += INSET;
    thumb.width -= 2 * INSET;
    thumb.height -= 2 * INSET;
    paint(surface, bar->track, thumb, background, foreground);
}

void scrollbar_fill(uisurface *surface, uisurface_rect area, uint32_t color)
{
    if (area.width > 0 && area.height > 0) paint(surface, area, (uisurface_rect){0}, color, color);
}
