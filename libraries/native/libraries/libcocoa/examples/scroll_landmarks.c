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
    libcocoa_ref horizontal;
    libcocoa_ref vertical;
    libcocoa_ref viewport;
    libcocoa_ref light_knobs;
    libcocoa_ref paper;
    libcocoa_ref page_scroll;
    libcocoa_ref line_scroll;
    libcocoa_ref border;
    libcocoa_ref autohide;
    libcocoa_ref background;
    libcocoa_ref overlay;
    libcocoa_ref inset_bars;
    libcocoa_ref inset_content;
} Example;

static void show_viewport(Example *example)
{
    libcocoa_scroll_rect visible;
    if (!libcocoa_scroll_view_get_visible_rect(example->scroll, &visible)) return;
    char text[100];
    snprintf(text, sizeof(text), "Visible origin (%.0f, %.0f), %.0f × %.0f pt",
        visible.x, visible.y, visible.width, visible.height);
    libcocoa_control_text(example->viewport, text);
}

static void show_start(void *context)
{
    Example *example = context;
    libcocoa_scroll_view_reveal(example->scroll, 16, 744, 170, 24);
    show_viewport(example);
}

static void show_end(void *context)
{
    Example *example = context;
    libcocoa_scroll_view_reveal(example->scroll, 16, 24, 170, 24);
    show_viewport(example);
}

static void show_middle(void *context)
{
    Example *example = context;
    libcocoa_scroll_view_scroll_to(example->scroll, 0, 360);
    show_viewport(example);
}

static void change_bars(void *context)
{
    Example *example = context;
    libcocoa_scroll_view_set_scrollers(example->scroll, libcocoa_checkbox_checked(example->horizontal),
                                       libcocoa_checkbox_checked(example->vertical));
    show_viewport(example);
}

static void change_border(void *context)
{
    Example *example = context;
    libcocoa_scroll_view_set_border(example->scroll, libcocoa_checkbox_checked(example->border) ?
        LIBCOCOA_SCROLL_BORDER_LINE : LIBCOCOA_SCROLL_BORDER_NONE);
    show_viewport(example);
}

static void change_autohide(void *context)
{
    Example *example = context;
    libcocoa_scroll_view_set_autohides_scrollers(example->scroll, libcocoa_checkbox_checked(example->autohide));
    show_viewport(example);
}

static void change_background(void *context)
{
    Example *example = context;
    libcocoa_scroll_view_set_draws_background(example->scroll, libcocoa_checkbox_checked(example->background));
}

static void change_scroller_style(void *context)
{
    Example *example = context;
    libcocoa_scroll_view_set_scroller_style(example->scroll, libcocoa_checkbox_checked(example->overlay) ?
        LIBCOCOA_SCROLL_STYLE_OVERLAY : LIBCOCOA_SCROLL_STYLE_LEGACY);
    show_viewport(example);
}

static void change_scroller_insets(void *context)
{
    Example *example = context;
    double inset = libcocoa_checkbox_checked(example->inset_bars) ? 12 : 0;
    libcocoa_scroll_view_set_scroller_insets(example->scroll, inset, 0, inset, 0);
    show_viewport(example);
}

static void change_content_insets(void *context)
{
    Example *example = context;
    bool inset = libcocoa_checkbox_checked(example->inset_content);
    libcocoa_scroll_view_set_content_insets(example->scroll, inset ? 18 : 0, inset ? 10 : 0,
        inset ? 12 : 0, inset ? 10 : 0);
    show_viewport(example);
}

static void change_line_scroll(void *context)
{
    Example *example = context;
    bool larger = libcocoa_checkbox_checked(example->line_scroll);
    libcocoa_scroll_view_set_line_scroll(example->scroll, larger ? 28 : 10, larger ? 36 : 10);
}

static void change_page_scroll(void *context)
{
    Example *example = context;
    bool larger = libcocoa_checkbox_checked(example->page_scroll);
    libcocoa_scroll_view_set_page_overlap(example->scroll, larger ? 35 : 0, larger ? 50 : 0);
}

static void change_paper(void *context)
{
    Example *example = context;
    const libcocoa_rgba paper = {0.98, 0.91, 0.73, 1};
    libcocoa_scroll_view_set_background_color(example->scroll, libcocoa_checkbox_checked(example->paper) ? &paper : NULL);
}

static void change_light_knobs(void *context)
{
    Example *example = context;
    libcocoa_scroll_view_set_knob_style(example->scroll, libcocoa_checkbox_checked(example->light_knobs)
        ? LIBCOCOA_SCROLL_KNOB_LIGHT : LIBCOCOA_SCROLL_KNOB_DEFAULT);
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 525, 285, "Scroll Landmarks");
    libcocoa_ref document = libcocoa_view_create(0, 0, 450, 800);
    const libcocoa_ref landmarks[] = {
        libcocoa_control_label("First section"),
        libcocoa_control_label("Last section"),
    };
    NSView_setFrame((id)landmarks[0], CGRectMake(16, 744, 170, 24));
    NSView_setFrame((id)landmarks[1], CGRectMake(16, 24, 170, 24));
    libcocoa_view_attach(landmarks[0], document);
    libcocoa_view_attach(landmarks[1], document);
    libcocoa_release(landmarks[0]);
    libcocoa_release(landmarks[1]);
    example->scroll = libcocoa_scroll_view_create(document, false, true);
    libcocoa_scroll_view_set_scroller_style(example->scroll, LIBCOCOA_SCROLL_STYLE_LEGACY);
    libcocoa_release(document);
    example->horizontal = libcocoa_control_checkbox("Horizontal Bar", false, change_bars, example);
    example->vertical = libcocoa_control_checkbox("Vertical Bar", true, change_bars, example);
    example->border = libcocoa_control_checkbox("Show Border", false, change_border, example);
    example->autohide = libcocoa_control_checkbox("Auto Hide Bars", false, change_autohide, example);
    example->background = libcocoa_control_checkbox("Fill Background", true, change_background, example);
    example->overlay = libcocoa_control_checkbox("Overlay Bars", false, change_scroller_style, example);
    example->inset_bars = libcocoa_control_checkbox("Inset Bars", false, change_scroller_insets, example);
    example->inset_content = libcocoa_control_checkbox("Inset Content", false, change_content_insets, example);
    example->line_scroll = libcocoa_control_checkbox("Larger Line Steps", false, change_line_scroll, example);
    change_line_scroll(example);
    example->page_scroll = libcocoa_control_checkbox("Keep Page Context", false, change_page_scroll, example);
    change_page_scroll(example);
    example->paper = libcocoa_control_checkbox("Warm Paper", false, change_paper, example);
    example->light_knobs = libcocoa_control_checkbox("Light Knobs", false, change_light_knobs, example);
    example->viewport = libcocoa_control_label("");
    if (!example->window || !example->scroll || !example->horizontal || !example->vertical ||
        !example->line_scroll || !example->page_scroll || !example->paper || !example->light_knobs || !example->viewport || !example->border || !example->autohide || !example->background ||
        !example->overlay || !example->inset_bars || !example->inset_content) {
        fputs("Could not create the scroll window.\n", stderr);
        exit(EXIT_FAILURE);
    }

    const libcocoa_ref buttons[] = {
        libcocoa_control_button("Show Start", show_start, example),
        libcocoa_control_button("Show Middle", show_middle, example),
        libcocoa_control_button("Show End", show_end, example),
    };
    libcocoa_ref row = libcocoa_stack_create(false, 8, buttons, 3);
    const libcocoa_ref choices[] = {example->horizontal, example->vertical, example->autohide, example->overlay};
    libcocoa_ref bar_options = libcocoa_stack_create(false, 8, choices, 4);
    const libcocoa_ref style_choices[] = {example->border, example->background, example->inset_bars, example->inset_content};
    libcocoa_ref style_options = libcocoa_stack_create(false, 8, style_choices, 4);
    const libcocoa_ref behavior_controls[] = {example->line_scroll, example->page_scroll, example->paper, example->light_knobs};
    libcocoa_ref behavior = libcocoa_stack_create(false, 8, behavior_controls,
        sizeof(behavior_controls) / sizeof(behavior_controls[0]));
    const libcocoa_ref header_items[] = {row, bar_options, style_options, behavior, example->viewport};
    libcocoa_ref header = libcocoa_stack_create(true, 8, header_items, 5);
    libcocoa_window_layout(example->window, header, example->scroll, 12, 8);
    libcocoa_release(header);
    libcocoa_release(behavior);
    libcocoa_release(style_options);
    libcocoa_release(bar_options);
    libcocoa_release(row);
    libcocoa_release(buttons[0]);
    libcocoa_release(buttons[1]);
    libcocoa_release(buttons[2]);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
    show_start(example);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_release(example->window);
    libcocoa_release(example->scroll);
    libcocoa_release(example->horizontal);
    libcocoa_release(example->vertical);
    libcocoa_release(example->viewport);
    libcocoa_release(example->light_knobs);
    libcocoa_release(example->paper);
    libcocoa_release(example->page_scroll);
    libcocoa_release(example->line_scroll);
    libcocoa_release(example->border);
    libcocoa_release(example->autohide);
    libcocoa_release(example->background);
    libcocoa_release(example->overlay);
    libcocoa_release(example->inset_bars);
    libcocoa_release(example->inset_content);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Scroll Landmarks", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
