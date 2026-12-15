#ifndef UICOMPONENTS_WIDGETS_H
#define UICOMPONENTS_WIDGETS_H

#include <uicomponents/core.h>
#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef enum {
    UIC_BUTTON, UIC_CHECKBOX, UIC_RADIO_GROUP, UIC_RADIO
} UicRole;

typedef struct {
    UicId parent;
    UicRect bounds;
    const char *label;    /* UTF-8, copied. */
    const char *icon;     /* Optional UTF-8 glyph, copied. */
} UicWidgetSpec;

typedef enum {
    UIC_BUTTON_INVOKED, UIC_CHECKBOX_CHANGED, UIC_RADIO_CHANGED
} UicEventKind;

typedef struct {
    UicEventKind kind;
    UicId control;       /* Button, checkbox or radio group. */
    UicId selected;      /* New option for UIC_RADIO_CHANGED. */
    bool checked;        /* New state for UIC_CHECKBOX_CHANGED. */
} UicEvent;

/* Synchronous user notifications. The new value is already visible.
 * A callback can remove the sender or its ancestors. The event is passed by value. */
typedef void (*UicNotify)(UicContext *ui, UicEvent event, void *data);

UicId uic_button(UicContext *ui, UicWidgetSpec spec, UicNotify notify, void *data);
UicId uic_checkbox(UicContext *ui, UicWidgetSpec spec, bool checked,
                   UicNotify notify, void *data);
UicId uic_radio_group(UicContext *ui, UicWidgetSpec spec, UicNotify notify, void *data);
UicId uic_radio_option(UicContext *ui, UicWidgetSpec spec); /* Parent must be a radio group. */

/* Setters are silent and work on disabled or hidden controls.
 * UIC_NONE clears a radio selection. Removing the selected option also clears it. */
bool uic_checkbox_set(UicContext *ui, UicId checkbox, bool checked);
bool uic_checkbox_get(const UicContext *ui, UicId checkbox, bool *checked);
bool uic_radio_select(UicContext *ui, UicId group, UicId option);
UicId uic_radio_selected(const UicContext *ui, UicId group);

typedef struct {
    UicEntry entry;
    UicRole role;
    bool checked;        /* Checkbox state or radio selection. */
    const char *icon;    /* Borrowed until the next tree mutation. */
} UicWidgetInfo;

/* Shared state for drawing and host accessibility. */
bool uic_widget_info(const UicContext *ui, UicId id, UicWidgetInfo *info);

/* Colors are straight-alpha 0xAARRGGBB. Metrics are in logical points. */
typedef struct {
    uint32_t face, hovered, pressed, disabled, border;
    uint32_t text, disabled_text, accent, mark, focus;
    const char *font_family;    /* NULL requests the adapter's default. */
    float font_size, padding, indicator_size, border_width, focus_width;
} UicTheme;

typedef enum {
    UIC_FILL_RECT, UIC_STROKE_RECT, UIC_FILL_ELLIPSE, UIC_STROKE_ELLIPSE, UIC_LINE, UIC_TEXT,
    UIC_STROKE_POLYLINE          /* Open stroke with butt caps and miter joins (limit 4). */
} UicDrawKind;

typedef struct { float x, y; } UicPoint;

typedef struct {
    UicDrawKind kind;
    UicRect bounds, clip;       /* LINE uses signed deltas. POLYLINE bounds enclose its centerline. */
    uint32_t color;
    float line_width;
    const char *text, *font_family;
    float font_size;
    bool centered;
    const UicPoint *points;     /* POLYLINE has at least two points, valid during draw. */
    size_t point_count;
} UicDrawCommand;

typedef struct {
    void *data;
    void (*draw)(void *data, const UicDrawCommand *command);
} UicPainter;

UicTheme uic_default_theme(void);
/* The adapter must honor clip. Commands and borrowed strings are valid during
 * the adapter call. Drawing traverses back to front and must not mutate ui. */
void uic_widgets_paint(const UicContext *ui, const UicTheme *theme, const UicPainter *painter);

#ifdef __cplusplus
}
#endif
#endif
