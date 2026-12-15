#include <libcocoa/canvas.h>
#include <libcocoa/interface.h>
#include <libcocoa/windows.h>
#include <uicomponents/widgets.h>

#include <stdio.h>
#include <string.h>

#define STATUS_ELEMENT UINT32_MAX

typedef struct { UicId id; libcocoa_ref ref; } form_element;
typedef struct {
    UicContext *ui;
    UicId checkbox, group, summary, full, archived, apply, previous_selection;
    UicTheme theme;
    libcocoa_ref window, canvas;
    form_element elements[7];
    libcocoa_ref roots[4], radios[3];
    double width, height;
    size_t applications;
    bool japanese;
    char status[192];
} form;

static libcocoa_drawing_rect DrawingRect(UicRect rect)
{
    return (libcocoa_drawing_rect){rect.x, rect.y, rect.width, rect.height};
}

static void Fill(libcocoa_drawing_ref drawing, libcocoa_drawing_rect rect, uint32_t color)
{
    libcocoa_drawing_begin(drawing, rect, color, 1);
    libcocoa_drawing_rectangle(drawing, rect, false);
    libcocoa_drawing_end(drawing);
}

static void DrawCommand(void *data, const UicDrawCommand *command)
{
    libcocoa_drawing_ref drawing = data;
    const libcocoa_drawing_rect bounds = DrawingRect(command->bounds);
    libcocoa_drawing_begin(drawing, DrawingRect(command->clip), command->color, command->line_width);
    switch (command->kind) {
        case UIC_FILL_RECT:
        case UIC_STROKE_RECT:
            libcocoa_drawing_rectangle(drawing, bounds, command->kind == UIC_STROKE_RECT);
            break;
        case UIC_FILL_ELLIPSE:
        case UIC_STROKE_ELLIPSE:
            libcocoa_drawing_ellipse(drawing, bounds, command->kind == UIC_STROKE_ELLIPSE);
            break;
        case UIC_LINE:
            libcocoa_drawing_line(drawing, bounds);
            break;
        case UIC_STROKE_POLYLINE:
            if (command->point_count) {
                libcocoa_drawing_start_polyline(drawing, command->points[0].x, command->points[0].y);
                for (size_t i = 1; i < command->point_count; ++i) {
                    libcocoa_drawing_line_to(drawing, command->points[i].x, command->points[i].y);
                }
                libcocoa_drawing_stroke_path(drawing);
            }
            break;
        case UIC_TEXT:
            libcocoa_drawing_text(bounds, command->text, command->font_family, command->font_size,
                                  command->color, command->centered);
            break;
    }
    libcocoa_drawing_end(drawing);
}


static libcocoa_ref element_for(const form *demo, UicId id)
{
    for (size_t i = 0; i < sizeof(demo->elements) / sizeof(demo->elements[0]); ++i) {
        if (demo->elements[i].id == id) return demo->elements[i].ref;
    }
    return NULL;
}

static libcocoa_drawing_rect status_bounds(const form *demo)
{
    return (libcocoa_drawing_rect){34, 242, demo->width > 68 ? demo->width - 68 : 0, 32};
}

static void layout(void *context, double width, double height)
{
    form *demo = context;
    demo->width = width;
    demo->height = height;
    const float content_width = width > 48 ? (float)(width - 48) : 0;
    uic_resize(demo->ui, (float)width, (float)height);
    uic_set_bounds(demo->ui, demo->checkbox, (UicRect){24, 21, content_width, 30});
    uic_set_bounds(demo->ui, demo->group, (UicRect){24, 60, content_width, 118});
    uic_set_bounds(demo->ui, demo->summary, (UicRect){0, 28, content_width, 28});
    uic_set_bounds(demo->ui, demo->full, (UicRect){0, 58, content_width, 28});
    uic_set_bounds(demo->ui, demo->archived, (UicRect){0, 88, content_width, 28});
    uic_set_bounds(demo->ui, demo->apply, (UicRect){34, 192, 124, 34});
    libcocoa_canvas_redraw(demo->canvas);
}

static void focus_changed(void *context, bool gained)
{
    form *demo = context;
    if (!gained) uic_cancel_input(demo->ui);
    libcocoa_canvas_redraw(demo->canvas);
}

static void draw(void *context, libcocoa_drawing_ref drawing_ref, libcocoa_drawing_rect dirty)
{
    form *demo = context;
    Fill(drawing_ref, dirty, 0xfff5f7fb);
    const UicPainter painter = {drawing_ref, DrawCommand};
    UicTheme theme = demo->theme;
    if (!libcocoa_canvas_focused(demo->canvas)) theme.focus = 0;
    uic_widgets_paint(demo->ui, &theme, &painter);
    const libcocoa_drawing_rect status = status_bounds(demo);
    Fill(drawing_ref, (libcocoa_drawing_rect){34, 239, status.width, 1}, 0xffdbe2ee);
    DrawCommand(drawing_ref, &(UicDrawCommand){
        .kind = UIC_TEXT, .bounds = {status.x, status.y, status.width, status.height},
        .clip = {0, 0, (float)demo->width, (float)demo->height}, .color = 0xff40516e,
        .text = demo->status, .font_size = 13
    });
}

static void finish_input(form *demo, UicId previous)
{
    libcocoa_canvas_redraw(demo->canvas);
    const UicId focus = uic_focus(demo->ui);
    if (focus != previous && libcocoa_canvas_key_window(demo->canvas)) {
        libcocoa_ref element = element_for(demo, focus);
        libcocoa_ax_post(element ? element : demo->canvas, LIBCOCOA_AX_FOCUS);
    }
}

static void pointer(void *context, libcocoa_pointer_event event, double x, double y)
{
    static const UicPointer kinds[] = {
        [LIBCOCOA_POINTER_DOWN] = UIC_POINTER_DOWN, [LIBCOCOA_POINTER_UP] = UIC_POINTER_UP,
        [LIBCOCOA_POINTER_MOVE] = UIC_POINTER_MOVE, [LIBCOCOA_POINTER_LEAVE] = UIC_POINTER_LEAVE
    };
    form *demo = context;
    const UicId previous = uic_focus(demo->ui);
    uic_pointer(demo->ui, kinds[event], (float)x, (float)y);
    finish_input(demo, previous);
}

static bool key(void *context, libcocoa_key code, bool down, bool shift, bool modified, bool repeat)
{
    static const UicKey keys[] = {
        [LIBCOCOA_KEY_TAB] = UIC_KEY_TAB, [LIBCOCOA_KEY_SPACE] = UIC_KEY_SPACE,
        [LIBCOCOA_KEY_ENTER] = UIC_KEY_ENTER, [LIBCOCOA_KEY_ESCAPE] = UIC_KEY_ESCAPE,
        [LIBCOCOA_KEY_LEFT] = UIC_KEY_LEFT, [LIBCOCOA_KEY_RIGHT] = UIC_KEY_RIGHT,
        [LIBCOCOA_KEY_DOWN] = UIC_KEY_DOWN, [LIBCOCOA_KEY_UP] = UIC_KEY_UP
    };
    if (down && modified) return false;
    form *demo = context;
    const UicId previous = uic_focus(demo->ui);
    const UicKey key = code == LIBCOCOA_KEY_TAB && shift ? UIC_KEY_BACK_TAB : keys[code];
    const bool handled = uic_key(demo->ui, key, down, repeat);
    finish_input(demo, previous);
    return handled || !modified;
}

static bool accessibility_info(void *context, uint32_t id, libcocoa_accessibility_info *out)
{
    form *demo = context;
    if (id == STATUS_ELEMENT) {
        *out = (libcocoa_accessibility_info){.bounds = status_bounds(demo), .text = demo->status,
                                            .enabled = true};
        return true;
    }
    UicWidgetInfo info;
    if (!uic_widget_info(demo->ui, id, &info)) return false;
    *out = (libcocoa_accessibility_info){
        .bounds = DrawingRect(info.entry.clip), .parent = element_for(demo, info.entry.parent),
        .label = info.entry.label, .enabled = info.entry.enabled, .checked = info.checked,
        .focused = libcocoa_canvas_focused(demo->canvas) && uic_focus(demo->ui) == id
    };
    return true;
}

static libcocoa_ref child(void *context, uint32_t id, bool selected, size_t index)
{
    const form *demo = context;
    if (!id) return index < sizeof(demo->roots) / sizeof(demo->roots[0]) ? demo->roots[index] : NULL;
    if (id != demo->group) return NULL;
    if (selected) return index == 0 ? element_for(demo, uic_radio_selected(demo->ui, id)) : NULL;
    return index < sizeof(demo->radios) / sizeof(demo->radios[0]) ? demo->radios[index] : NULL;
}

static libcocoa_ref focused_element(void *context)
{
    const form *demo = context;
    return libcocoa_canvas_focused(demo->canvas) ? element_for(demo, uic_focus(demo->ui)) : NULL;
}

static libcocoa_ref hit_test(void *context, double x, double y)
{
    const form *demo = context;
    UicId hit = uic_hit(demo->ui, (float)x, (float)y);
    if (hit) return element_for(demo, hit);
    const libcocoa_drawing_rect rect = status_bounds(demo);
    if (uic_contains((UicRect){rect.x, rect.y, rect.width, rect.height}, x, y)) {
        return element_for(demo, STATUS_ELEMENT);
    }
    UicWidgetInfo group;
    if (uic_widget_info(demo->ui, demo->group, &group) && uic_contains(group.entry.clip, x, y)) {
        return element_for(demo, demo->group);
    }
    return NULL;
}

static void focus_element(void *context, uint32_t id)
{
    form *demo = context;
    const UicId previous = uic_focus(demo->ui);
    if (!uic_set_focus(demo->ui, id)) return;
    libcocoa_canvas_take_focus(demo->canvas);
    finish_input(demo, previous);
}

static bool press_element(void *context, uint32_t id)
{
    form *demo = context;
    const bool handled = uic_activate(demo->ui, id);
    if (handled) libcocoa_canvas_redraw(demo->canvas);
    return handled;
}

static void notify(UicContext *ui, UicEvent event, void *context)
{
    form *demo = context;
    switch (event.kind) {
        case UIC_BUTTON_INVOKED: {
            const bool summary = uic_radio_selected(ui, demo->group) == demo->summary;
            bool details = false;
            uic_checkbox_get(ui, demo->checkbox, &details);
            ++demo->applications;
            if (demo->japanese) {
                snprintf(demo->status, sizeof(demo->status), "%s／詳細%s（%zu回適用）",
                         summary ? "要約" : "詳細レポート", details ? "あり" : "なし", demo->applications);
            } else {
                snprintf(demo->status, sizeof(demo->status), "%s · %s (%zu)",
                         summary ? "Summary" : "Full report", details ? "Details on" : "Details off", demo->applications);
            }
            libcocoa_ax_post(element_for(demo, STATUS_ELEMENT), LIBCOCOA_AX_VALUE);
            break;
        }
        case UIC_CHECKBOX_CHANGED:
            libcocoa_ax_post(element_for(demo, event.control), LIBCOCOA_AX_VALUE);
            break;
        case UIC_RADIO_CHANGED:
            libcocoa_ax_post(element_for(demo, demo->previous_selection), LIBCOCOA_AX_VALUE);
            libcocoa_ax_post(element_for(demo, event.selected), LIBCOCOA_AX_VALUE);
            libcocoa_ax_post(element_for(demo, event.control), LIBCOCOA_AX_SELECTION);
            demo->previous_selection = event.selected;
            break;
    }
}

static UicWidgetSpec spec(UicId parent, const char *label)
{
    return (UicWidgetSpec){.parent = parent, .label = label};
}

static bool setup(form *demo)
{
    static const libcocoa_canvas_callbacks callbacks = {
        .resize = layout, .draw = draw, .pointer = pointer, .key = key, .focus = focus_changed,
        .accessibility_info = accessibility_info, .child = child, .focused_element = focused_element,
        .hit_test = hit_test, .focus_element = focus_element, .press_element = press_element
    };
    demo->ui = uic_create(420, 294);
    if (!demo->ui) return false;
    demo->theme = uic_default_theme();
    const bool ja = demo->japanese;
    demo->checkbox = uic_checkbox(demo->ui, spec(0, ja ? "詳細を含める" : "Include details"), false, notify, demo);
    demo->group = uic_radio_group(demo->ui, spec(0, ja ? "出力形式" : "Output format"), notify, demo);
    demo->summary = uic_radio_option(demo->ui, spec(demo->group, ja ? "要約" : "Summary"));
    demo->full = uic_radio_option(demo->ui, spec(demo->group, ja ? "詳細レポート" : "Full report"));
    demo->archived = uic_radio_option(demo->ui, spec(demo->group, ja ? "アーカイブ" : "Archived"));
    demo->apply = uic_button(demo->ui, spec(0, ja ? "適用" : "Apply"), notify, demo);
    if (!demo->checkbox || !demo->group || !demo->summary || !demo->full || !demo->archived || !demo->apply)
        return false;
    uic_set_enabled(demo->ui, demo->archived, false);
    uic_radio_select(demo->ui, demo->group, demo->summary);
    demo->previous_selection = demo->summary;
    snprintf(demo->status, sizeof(demo->status), "%s", ja ? "適用待ち" : "Ready to apply");
    demo->canvas = libcocoa_canvas_create(420, 294, &callbacks, demo);
    if (!demo->canvas) return false;
    const UicId ids[] = {demo->checkbox, demo->group, demo->summary, demo->full, demo->archived,
                         demo->apply, STATUS_ELEMENT};
    const libcocoa_accessibility_role roles[] = {LIBCOCOA_AX_CHECKBOX, LIBCOCOA_AX_RADIO_GROUP,
        LIBCOCOA_AX_RADIO_BUTTON, LIBCOCOA_AX_RADIO_BUTTON, LIBCOCOA_AX_RADIO_BUTTON,
        LIBCOCOA_AX_BUTTON, LIBCOCOA_AX_STATIC_TEXT};
    for (size_t i = 0; i < sizeof(ids) / sizeof(ids[0]); ++i) {
        demo->elements[i] = (form_element){ids[i], libcocoa_canvas_ax_element(demo->canvas, ids[i], roles[i])};
        if (!demo->elements[i].ref) return false;
    }
    demo->roots[0] = element_for(demo, demo->checkbox);
    demo->roots[1] = element_for(demo, demo->group);
    demo->roots[2] = element_for(demo, demo->apply);
    demo->roots[3] = element_for(demo, STATUS_ELEMENT);
    demo->radios[0] = element_for(demo, demo->summary);
    demo->radios[1] = element_for(demo, demo->full);
    demo->radios[2] = element_for(demo, demo->archived);
    return true;
}

static void start(void *context)
{
    form *demo = context;
    demo->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 420, 294,
                                          demo->japanese ? "UI 部品の試作" : "UI Components");
    if (!demo->window || !setup(demo)) {
        fputs("Could not create the demo form.\n", stderr);
        libcocoa_application_terminate(NULL);
        return;
    }
    libcocoa_window_minimum(demo->window, 260, 294);
    libcocoa_window_set_content(demo->window, demo->canvas);
    libcocoa_window_center(demo->window);
    libcocoa_window_focus(demo->window);
    libcocoa_canvas_take_focus(demo->canvas);
}

static void shutdown(void *context)
{
    form *demo = context;
    libcocoa_canvas_invalidate(demo->canvas);
    for (size_t i = 0; i < sizeof(demo->elements) / sizeof(demo->elements[0]); ++i) {
        libcocoa_release(demo->elements[i].ref);
    }
    libcocoa_release(demo->canvas);
    libcocoa_release(demo->window);
    uic_destroy(demo->ui);
}

int main(int argc, char **argv)
{
    form demo = {.japanese = argc > 1 && strcmp(argv[1], "--ja") == 0};
    libcocoa_application_run(&(libcocoa_application_callbacks){
        .quit_title = "Quit UI Components", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &demo
    });
    return 0;
}
