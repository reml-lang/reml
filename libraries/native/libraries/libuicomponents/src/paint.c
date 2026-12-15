#include <uicomponents/widgets.h>

#include <stddef.h>

typedef struct {
    const UicContext *ui;
    const UicTheme *theme;
    const UicPainter *painter;
} Paint;

UicTheme uic_default_theme(void)
{
    return (UicTheme){
        .face = 0xfffbfcfe, .hovered = 0xffeef4ff, .pressed = 0xffdce9ff,
        .disabled = 0xfff0f2f5, .border = 0xff8995a6, .text = 0xff18253b,
        .disabled_text = 0xff667286, .accent = 0xff245dc1, .mark = 0xffffffff,
        .focus = 0xff245dc1, .font_size = 14, .padding = 10, .indicator_size = 16,
        .border_width = 1, .focus_width = 2
    };
}

static UicRect inset(UicRect bounds, float amount)
{
    return (UicRect){bounds.x + amount, bounds.y + amount,
                     bounds.width - 2 * amount, bounds.height - 2 * amount};
}

static void shape(const Paint *paint, const UicEntry *entry, UicDrawKind kind,
                  UicRect bounds, uint32_t color, float width)
{
    if (kind != UIC_LINE && (bounds.width <= 0 || bounds.height <= 0)) return;
    paint->painter->draw(paint->painter->data, &(UicDrawCommand){
        .kind = kind, .bounds = bounds, .clip = entry->clip, .color = color, .line_width = width
    });
}

static void text(const Paint *paint, const UicEntry *entry, UicRect bounds,
                 const char *label, uint32_t color, bool centered)
{
    if (!label || bounds.width <= 0 || bounds.height <= 0) return;
    paint->painter->draw(paint->painter->data, &(UicDrawCommand){
        .kind = UIC_TEXT, .bounds = bounds, .clip = entry->clip, .color = color,
        .text = label, .font_family = paint->theme->font_family, .font_size = paint->theme->font_size,
        .centered = centered
    });
}

static void move_left_edge(UicRect *bounds, float distance)
{
    bounds->x += distance;
    bounds->width -= distance;
}

static void paint_indicator(const Paint *paint, const UicWidgetInfo *info,
                            UicRect bounds, uint32_t face, uint32_t border)
{
    const UicTheme *theme = paint->theme;
    const UicEntry *entry = &info->entry;
    const bool radio = info->role == UIC_RADIO;
    const bool filled_checkbox = info->checked && !radio;
    const uint32_t selection = entry->enabled ? theme->accent : theme->disabled_text;
    shape(paint, entry, radio ? UIC_FILL_ELLIPSE : UIC_FILL_RECT,
          bounds, filled_checkbox ? selection : face, 0);
    shape(paint, entry, radio ? UIC_STROKE_ELLIPSE : UIC_STROKE_RECT,
          inset(bounds, theme->border_width / 2), filled_checkbox ? selection : border, theme->border_width);
    if (!info->checked) return;
    if (radio) {
        shape(paint, entry, UIC_FILL_ELLIPSE, inset(bounds, bounds.width * 0.25f), selection, 0);
        return;
    }
    const float size = bounds.width;
    shape(paint, entry, UIC_LINE,
          (UicRect){bounds.x + size * 0.23f, bounds.y + size * 0.53f, size * 0.19f, size * 0.18f},
          theme->mark, size * 0.12f);
    shape(paint, entry, UIC_LINE,
          (UicRect){bounds.x + size * 0.42f, bounds.y + size * 0.71f, size * 0.35f, -size * 0.42f},
          theme->mark, size * 0.12f);
}

static void paint_entry(void *data, const UicEntry *entry)
{
    const Paint *paint = data;
    UicWidgetInfo info;
    if (!uic_widget_info(paint->ui, entry->id, &info)) return;
    const UicTheme *theme = paint->theme;
    uint32_t face = theme->face;
    if (!entry->enabled) face = theme->disabled;
    else if (entry->pressed) face = theme->pressed;
    else if (entry->hovered) face = theme->hovered;
    const uint32_t ink = entry->enabled ? theme->text : theme->disabled_text;
    UicRect label = entry->bounds;
    label.x += theme->padding;
    label.width -= 2 * theme->padding;

    if (info.role == UIC_RADIO_GROUP) {
        label.height = theme->font_size * 1.75f;
    } else if (info.role == UIC_BUTTON) {
        shape(paint, entry, UIC_FILL_RECT, entry->bounds, face, 0);
        shape(paint, entry, UIC_STROKE_RECT, inset(entry->bounds, theme->border_width / 2),
              theme->border, theme->border_width);
    } else {
        const float size = theme->indicator_size < label.height ? theme->indicator_size : label.height;
        const UicRect indicator = {label.x, label.y + (label.height - size) / 2, size, size};
        paint_indicator(paint, &info, indicator, face, theme->border);
        move_left_edge(&label, size + theme->padding);
    }

    if (info.icon) {
        UicRect icon = label;
        icon.width = theme->font_size * 1.5f;
        text(paint, entry, icon, info.icon, ink, true);
        move_left_edge(&label, icon.width + theme->padding / 2);
    }
    text(paint, entry, label, entry->label, ink, info.role == UIC_BUTTON);
    if (entry->focused) {
        shape(paint, entry, UIC_STROKE_RECT, inset(entry->bounds, theme->border_width + theme->focus_width / 2),
              theme->focus, theme->focus_width);
    }
}

void uic_widgets_paint(const UicContext *ui, const UicTheme *theme, const UicPainter *painter)
{
    const UicTheme fallback = uic_default_theme();
    Paint paint = {ui, theme ? theme : &fallback, painter};
    uic_visit(ui, paint_entry, &paint);
}
