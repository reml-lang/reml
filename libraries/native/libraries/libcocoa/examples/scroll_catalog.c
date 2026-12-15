#include <libcocoa/appkit/view.h>
#include <libcocoa/interface.h>
#include <libcocoa/scroll_view.h>
#include <libcocoa/views.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref scroll;
    libcocoa_ref stock;
    libcocoa_ref schedule;
    libcocoa_ref show_schedule;
    libcocoa_ref summary;
    libcocoa_ref estimate;
    libcocoa_ref flash;
    libcocoa_ref manual;
    libcocoa_ref no_bounce;
    libcocoa_ref bottom;
    libcocoa_ref top;
    libcocoa_ref zoom;
    libcocoa_ref measure;
} Example;

static void add_text(libcocoa_ref document, const char *text, double x, double y, double width, double size)
{
    libcocoa_ref label = libcocoa_control_label(text);
    libcocoa_label_set_font_size(label, size);
    NSView_setFrame((id)label, CGRectMake(x, y, width, 35));
    libcocoa_view_attach(label, document);
    libcocoa_release(label);
}

static libcocoa_ref make_document(bool schedule)
{
    libcocoa_ref document = libcocoa_view_create(0, 0, 680, 600);
    add_text(document, schedule ? "Dispatch Schedule" : "Inventory Catalog", 22, 550, 300, 22);
    add_text(document, schedule ? "14:00 · Local courier" : "F-241 · Replacement filter kit", 22, 455, 290, 15);
    add_text(document, schedule ? "15:45 · Transfer to South Dock" : "B-102 · Insulated packing sleeves", 22, 275, 290, 15);
    add_text(document, schedule ? "18:00 · Close collection" : "C-885 · Packing labels", 22, 28, 290, 15);
    add_text(document, "Warehouse Dispatch", 410, 550, 240, 15);
    return document;
}

static void update_document(void *context)
{
    Example *example = context;
    libcocoa_ref selected = libcocoa_checkbox_checked(example->show_schedule) ? example->schedule : example->stock;
    if (libcocoa_scroll_view_set_document(example->scroll, selected)) {
        libcocoa_scroll_view_scroll_to(example->scroll, 0, 0);
        libcocoa_scroll_view_go_to_edge(example->scroll, LIBCOCOA_SCROLL_TOP);
    }
}

static void change_measure(void *context)
{
    Example *example = context;
    libcocoa_scroll_size viewport;
    libcocoa_scroll_rect document;
    if (libcocoa_scroll_view_get_content_size(example->scroll, &viewport) &&
        libcocoa_scroll_view_get_visible_rect(example->scroll, &document)) {
        char text[125];
        snprintf(text, sizeof(text), "Viewport %.0f × %.0f pt · Visible document %.0f × %.0f pt",
            viewport.width, viewport.height, document.width, document.height);
        libcocoa_control_text(example->summary, text);
    }
}

static void change_zoom(void *context)
{
    Example *example = context;
    libcocoa_scroll_view_set_magnification(example->scroll,
        libcocoa_checkbox_checked(example->zoom) ? 2 : 1.25);
}

static void change_top(void *context)
{
    Example *example = context;
    libcocoa_scroll_view_go_to_edge(example->scroll, LIBCOCOA_SCROLL_TOP);
}

static void change_bottom(void *context)
{
    Example *example = context;
    libcocoa_scroll_view_go_to_edge(example->scroll, LIBCOCOA_SCROLL_BOTTOM);
}

static void change_no_bounce(void *context)
{
    Example *example = context;
    libcocoa_scroll_view_set_elasticity(example->scroll, LIBCOCOA_SCROLL_ELASTIC_AUTOMATIC,
        libcocoa_checkbox_checked(example->no_bounce) ? LIBCOCOA_SCROLL_ELASTIC_NONE
                                                     : LIBCOCOA_SCROLL_ELASTIC_AUTOMATIC);
}

static void change_manual(void *context)
{
    Example *example = context;
    if (libcocoa_checkbox_checked(example->manual)) {
        libcocoa_scroll_view_set_content_insets(example->scroll, 18, 12, 7, 12);
    } else {
        libcocoa_scroll_view_set_automatic_content_insets(example->scroll, true);
    }
}

static void change_flash(void *context)
{
    Example *example = context;
    libcocoa_scroll_view_set_scroller_style(example->scroll, LIBCOCOA_SCROLL_STYLE_OVERLAY);
    libcocoa_scroll_view_flash_scrollers(example->scroll);
}

static void change_estimate(void *context)
{
    Example *example = context;
    libcocoa_scroll_size outer;
    if (libcocoa_scroll_view_frame_size_for_content((libcocoa_scroll_size){320, 180}, true, true,
            LIBCOCOA_SCROLL_BORDER_LINE, LIBCOCOA_SCROLL_STYLE_LEGACY, &outer)) {
        char text[100];
        snprintf(text, sizeof(text), "Standard frame %.0f × %.0f pt for 320 × 180 pt", outer.width, outer.height);
        libcocoa_control_text(example->summary, text);
    }
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 570, 375, "Warehouse Documents");
    example->stock = make_document(false);
    example->schedule = make_document(true);
    example->scroll = libcocoa_scroll_view_create(example->stock, true, true);
    example->show_schedule = libcocoa_control_checkbox("Show Dispatch Schedule", false, update_document, example);
    example->summary = libcocoa_control_label("");
    example->estimate = libcocoa_control_button("Estimate Frame", change_estimate, example);
    example->flash = libcocoa_control_button("Show Scrollbars", change_flash, example);
    example->manual = libcocoa_control_checkbox("Use Custom Margins", false, change_manual, example);
    example->no_bounce = libcocoa_control_checkbox("Stop Vertical Bounce", false, change_no_bounce, example);
    example->bottom = libcocoa_control_button("Document Bottom", change_bottom, example);
    example->top = libcocoa_control_button("Document Top", change_top, example);
    example->zoom = libcocoa_control_checkbox("Zoom Catalog", false, change_zoom, example);
    example->measure = libcocoa_control_button("Measure Viewport", change_measure, example);
    if (!example->estimate || !example->flash || !example->manual || !example->no_bounce || !example->bottom || !example->top || !example->zoom || !example->measure || !example->window || !example->stock || !example->schedule || !example->scroll ||
        !example->show_schedule || !example->summary) {
        fputs("Could not create the warehouse documents.\n", stderr);
        exit(EXIT_FAILURE);
    }
    libcocoa_scroll_view_enable_magnification(example->scroll, 1, 2);
    libcocoa_scroll_view_set_magnification(example->scroll, 1.25);
    const libcocoa_ref choices1[] = {example->show_schedule, example->zoom, example->no_bounce};
    libcocoa_ref row1 = libcocoa_stack_create(false, 8, choices1, 3);
    const libcocoa_ref choices2[] = {example->measure, example->top, example->bottom};
    libcocoa_ref row2 = libcocoa_stack_create(false, 8, choices2, 3);
    const libcocoa_ref choices3[] = {example->manual, example->flash, example->estimate};
    libcocoa_ref row3 = libcocoa_stack_create(false, 8, choices3, 3);
    const libcocoa_ref header_items[] = {row1, row2, row3, example->summary};
    libcocoa_ref header = libcocoa_stack_create(true, 8, header_items, 4);
    libcocoa_window_layout(example->window, header, example->scroll, 16, 12);
    libcocoa_release(row1);
    libcocoa_release(row2);
    libcocoa_release(row3);
    libcocoa_release(header);
    update_document(example);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_release(example->window);
    libcocoa_release(example->scroll);
    libcocoa_release(example->stock);
    libcocoa_release(example->schedule);
    libcocoa_release(example->show_schedule);
    libcocoa_release(example->summary);
    libcocoa_release(example->estimate);
    libcocoa_release(example->flash);
    libcocoa_release(example->manual);
    libcocoa_release(example->no_bounce);
    libcocoa_release(example->bottom);
    libcocoa_release(example->top);
    libcocoa_release(example->zoom);
    libcocoa_release(example->measure);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Warehouse Documents", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
