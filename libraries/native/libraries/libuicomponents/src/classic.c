#include <uicomponents/classic.h>

#include <math.h>

static void fill(const UicPainter *painter, UicRect clip, UicRect bounds, uint32_t color)
{
    painter->draw(painter->data, &(UicDrawCommand){
        .kind = UIC_FILL_RECT, .bounds = bounds, .clip = clip, .color = color
    });
}

static void paint_focus(const UicPainter *painter, UicRect bounds, UicRect clip, uint32_t ink)
{
    for (float column = 4; column < bounds.width - 4; column += 2) {
        fill(painter, clip, (UicRect){bounds.x + column, bounds.y + 3, 1, 1}, ink);
        fill(painter, clip, (UicRect){bounds.x + column, bounds.y + bounds.height - 4, 1, 1}, ink);
    }
    for (float row = 5; row < bounds.height - 4; row += 2) {
        fill(painter, clip, (UicRect){bounds.x + 4, bounds.y + row, 1, 1}, ink);
        fill(painter, clip, (UicRect){bounds.x + bounds.width - 5, bounds.y + row, 1, 1}, ink);
    }
}

void uic_classic_paint_button(const UicWidgetInfo *info, const UicPainter *painter)
{
    const UicEntry *entry = &info->entry;
    const UicRect bounds = entry->bounds, clip = entry->clip;
    if (info->role != UIC_BUTTON || clip.width <= 0 || clip.height <= 0
        || bounds.width < 3 || bounds.height < 3) return;

    const UicRect inner = {bounds.x + 1, bounds.y + 1, bounds.width - 2, bounds.height - 2};
    const uint32_t face = entry->pressed ? 0xffdadada
        : entry->enabled && entry->hovered ? 0xfff5f5f5 : 0xffededed;
    const uint32_t upper = entry->pressed ? 0xff777777 : 0xffffffff;
    const uint32_t lower = entry->pressed ? 0xffffffff : 0xff707070;
    fill(painter, clip, bounds, 0xffa0a0a0);
    fill(painter, clip, inner, face);
    fill(painter, clip, (UicRect){inner.x, inner.y, inner.width, 1}, upper);
    fill(painter, clip, (UicRect){inner.x, inner.y, 1, inner.height}, upper);
    fill(painter, clip, (UicRect){inner.x, inner.y + inner.height - 1, inner.width, 1}, lower);
    fill(painter, clip, (UicRect){inner.x + inner.width - 1, inner.y, 1, inner.height}, lower);

    const uint32_t ink = entry->enabled ? 0xff000000 : 0xff808080;
    const float inset = 4, shift = entry->pressed ? 1 : 0;
    if (entry->label && entry->label[0] && bounds.width > 2 * inset && bounds.height > 2 * inset) {
        painter->draw(painter->data, &(UicDrawCommand){
            .kind = UIC_TEXT, .clip = clip, .color = ink, .text = entry->label,
            .bounds = {bounds.x + inset + shift, bounds.y + inset + shift,
                       bounds.width - 2 * inset, bounds.height - 2 * inset},
            .font_size = 11, .centered = true
        });
    }

    if (entry->focused) paint_focus(painter, bounds, clip, ink);
}

static void paint_checkbox_indicator(const UicPainter *painter, const UicWidgetInfo *info,
                                     UicRect square, uint32_t ink)
{
    const UicEntry *entry = &info->entry;
    const UicRect clip = entry->clip;
    const float x = square.x, y = square.y;
    const uint32_t edge = entry->enabled ? 0xff666666 : 0xffa0a0a0;
    const uint32_t face = entry->enabled && !entry->pressed ? 0xffffffff : 0xffd4d0c8;
    fill(painter, clip, square, face);
    fill(painter, clip, (UicRect){x, y, 12, 1}, edge);
    fill(painter, clip, (UicRect){x, y, 1, 12}, edge);
    fill(painter, clip, (UicRect){x + 11, y + 1, 1, 11}, 0xffb5b5b5);
    fill(painter, clip, (UicRect){x + 1, y + 11, 11, 1}, 0xffb5b5b5);
    if (info->checked) {
        const UicPoint points[] = {{x + 3, y + 5.5f}, {x + 5, y + 8.5f}, {x + 9, y + 3.5f}};
        painter->draw(painter->data, &(UicDrawCommand){
            .kind = UIC_STROKE_POLYLINE, .bounds = {x + 3, y + 3.5f, 6, 5}, .clip = clip,
            .color = ink, .line_width = 1.5f, .points = points,
            .point_count = sizeof(points) / sizeof(*points)
        });
    }
}

/* The frame edges are the origins of the one-point dots. */
static void paint_checkbox_focus(const UicPainter *painter, UicRect clip, uint32_t ink,
                                 float left, float top, float right, float bottom)
{
    if (left > right || top >= bottom) return;
    for (float column = 0; column <= right - left; column += 2) {
        fill(painter, clip, (UicRect){left + column, top, 1, 1}, ink);
        fill(painter, clip, (UicRect){left + column, bottom, 1, 1}, ink);
    }
    for (float row = 2; row < bottom - top; row += 2) {
        fill(painter, clip, (UicRect){left, top + row, 1, 1}, ink);
        fill(painter, clip, (UicRect){right, top + row, 1, 1}, ink);
    }
}

void uic_classic_paint_checkbox(const UicWidgetInfo *info, float font_size, float label_width,
                                const UicPainter *painter)
{
    const UicEntry *entry = &info->entry;
    const UicRect bounds = entry->bounds, clip = entry->clip;
    if (info->role != UIC_CHECKBOX || clip.width <= 0 || clip.height <= 0
        || bounds.width <= 0 || bounds.height <= 0) return;

    const UicRect square = {bounds.x + 4, bounds.y + floorf((bounds.height - 12) / 2), 12, 12};
    const uint32_t ink = entry->enabled ? 0xff000000 : 0xff777777;
    paint_checkbox_indicator(painter, info, square, ink);

    if (!entry->label || !entry->label[0]) {
        if (entry->focused)
            paint_checkbox_focus(painter, clip, ink, square.x - 2, square.y - 2,
                                 square.x + 13, square.y + 13);
        return;
    }

    const UicRect label = {bounds.x + 19, bounds.y, bounds.width - 19, bounds.height};
    if (!(label.width > 0 && font_size > 0)) return;
    painter->draw(painter->data, &(UicDrawCommand){
        .kind = UIC_TEXT, .bounds = label, .clip = clip, .color = ink,
        .text = entry->label, .font_size = font_size
    });
    if (entry->focused && label_width > 0) {
        const float right = label.x + fminf(label.width, ceilf(label_width)) - 1;
        paint_checkbox_focus(painter, clip, ink, label.x, bounds.y + 3, right, bounds.y + bounds.height - 4);
    }
}

static void fill_ellipse(const UicPainter *painter, UicRect clip, UicRect bounds, uint32_t color)
{
    painter->draw(painter->data, &(UicDrawCommand){
        .kind = UIC_FILL_ELLIPSE, .bounds = bounds, .clip = clip, .color = color
    });
}

static void paint_radio_focus(const UicPainter *painter, UicRect clip, UicRect frame, uint32_t ink)
{
    const float right = frame.x + frame.width - 1, bottom = frame.y + frame.height - 1;
    for (float column = 0; column < frame.width; column += 2) {
        fill(painter, clip, (UicRect){frame.x + column, frame.y, 1, 1}, ink);
        fill(painter, clip, (UicRect){frame.x + column, bottom, 1, 1}, ink);
    }
    for (float row = 2; row < frame.height - 1; row += 2) {
        fill(painter, clip, (UicRect){frame.x, frame.y + row, 1, 1}, ink);
        fill(painter, clip, (UicRect){right, frame.y + row, 1, 1}, ink);
    }
}

void uic_classic_paint_radio(const UicWidgetInfo *info, float font_size, float label_width,
                             const UicPainter *painter)
{
    const UicEntry *entry = &info->entry;
    const UicRect bounds = entry->bounds, clip = entry->clip;
    if (info->role != UIC_RADIO || clip.width <= 0 || clip.height <= 0
        || bounds.width <= 0 || bounds.height <= 0) return;

    const float x = bounds.x + 2, y = bounds.y + (bounds.height - 11) / 2;
    const uint32_t ink = entry->enabled ? 0xff000000 : 0xff808080;
    fill_ellipse(painter, clip, (UicRect){x, y, 11, 11}, entry->enabled ? 0xff707070 : 0xffa0a0a0);
    fill_ellipse(painter, clip, (UicRect){x + 1, y + 1, 9, 9},
                 entry->enabled && !entry->pressed ? 0xffffffff : 0xfff0f0f0);
    if (info->checked)
        fill_ellipse(painter, clip, (UicRect){x + 3.5f, y + 3.5f, 4, 4}, ink);

    const UicRect label = {bounds.x + 16, bounds.y, bounds.width - 16, bounds.height};
    if (!entry->label || !entry->label[0] || !(label.width > 0 && font_size > 0)) return;
    painter->draw(painter->data, &(UicDrawCommand){
        .kind = UIC_TEXT, .bounds = label, .clip = clip, .color = ink,
        .text = entry->label, .font_size = font_size
    });
    if (entry->focused && label_width > 0) {
        UicRect frame = label;
        frame.width = fminf(frame.width, ceilf(label_width));
        paint_radio_focus(painter, clip, frame, ink);
    }
}
