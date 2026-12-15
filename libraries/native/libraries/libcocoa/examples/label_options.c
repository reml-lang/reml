#include <libcocoa/interface.h>
#include <libcocoa/segmented_control.h>
#include <libcocoa/views.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

enum { NarrowExplanationWidth = 220, StandardExplanationWidth = 350 };

typedef struct {
    libcocoa_ref window;
    libcocoa_ref label;
    libcocoa_ref explanation;
    libcocoa_ref selectable;
    libcocoa_ref accent;
    libcocoa_ref compact;
    libcocoa_ref ellipsis;
    libcocoa_ref narrow;
    double explanation_font_size;
    libcocoa_ref tint;
    libcocoa_ref large_text;
    libcocoa_ref center_text;
    libcocoa_ref line_break;
} Example;

static void set_selectable(void *context)
{
    Example *example = context;
    libcocoa_label_set_selectable(example->label, libcocoa_checkbox_checked(example->selectable));
}

static void set_compact(void *context)
{
    Example *example = context;
    libcocoa_label_set_line_limit(example->explanation, libcocoa_checkbox_checked(example->compact) ? 2 : 0);
}

static void set_ellipsis(void *context)
{
    Example *example = context;
    libcocoa_label_set_last_line_ellipsis(example->explanation, libcocoa_checkbox_checked(example->ellipsis));
}

static void set_explanation_width(void *context)
{
    Example *example = context;
    double points = libcocoa_checkbox_checked(example->narrow) ? NarrowExplanationWidth : StandardExplanationWidth;
    libcocoa_label_set_preferred_width(example->explanation, points);
}

static void print_measured_heights(void *context)
{
    Example *example = context;
    const int widths[] = {NarrowExplanationWidth, StandardExplanationWidth};
    for (size_t i = 0; i < sizeof(widths) / sizeof(widths[0]); ++i) {
        double height;
        if (libcocoa_label_measure_height(example->explanation, widths[i], &height)) {
            printf("At %d pt wide, the explanation needs %.1f pt of height.\n", widths[i], height);
        } else {
            fputs("Could not measure the explanation.\n", stderr);
        }
    }
    fflush(stdout);
}

static void set_accent(void *context)
{
    Example *example = context;
    const libcocoa_rgba accent = {0.18, 0.52, 0.74, 1};
    libcocoa_label_set_text_color(example->label, libcocoa_checkbox_checked(example->accent) ? &accent : NULL);
}

static void set_explanation_tint(void *context)
{
    Example *example = context;
    const libcocoa_rgba tint = {0.30, 0.55, 0.70, 0.35};
    libcocoa_label_set_background_color(example->explanation, libcocoa_checkbox_checked(example->tint) ? &tint : NULL);
}

static void set_line_break(void *context)
{
    Example *example = context;
    const libcocoa_label_truncation positions[] = {
        LIBCOCOA_LABEL_TRUNCATE_HEAD, LIBCOCOA_LABEL_TRUNCATE_MIDDLE, LIBCOCOA_LABEL_TRUNCATE_TAIL,
    };
    const size_t truncation_count = sizeof(positions) / sizeof(positions[0]);
    long selected = libcocoa_segmented_control_selection(example->line_break);
    if (selected < 0) {
        return;
    }
    if ((size_t)selected < truncation_count) {
        libcocoa_label_set_truncation(example->label, positions[selected]);
    } else if ((size_t)selected == truncation_count) {
        libcocoa_label_set_wrapping(example->label, LIBCOCOA_LABEL_WRAP_CHARACTER);
    }
}

static void set_center_text(void *context)
{
    Example *example = context;
    libcocoa_label_set_alignment(example->explanation, libcocoa_checkbox_checked(example->center_text)
        ? LIBCOCOA_LABEL_ALIGN_CENTER : LIBCOCOA_LABEL_ALIGN_NATURAL);
}

static void set_large_text(void *context)
{
    Example *example = context;
    double points = example->explanation_font_size;
    if (libcocoa_checkbox_checked(example->large_text)) {
        points += 3;
    }
    libcocoa_label_set_font_size(example->explanation, points);
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 525, 355, "Label Options");
    example->label = libcocoa_control_label(
        "ReferenceAX4812RegionalSupportReplacementOrderWS90352WarehouseDispatchConfirmationTokyoWarehouseInboundCoordinator");
    example->explanation = libcocoa_control_wrapping_label(
        "Keep this reference number so support can look up the details of your request after the window closes. "
        "If you contact support again, include the number and the date of your last update.");
    example->compact = libcocoa_control_checkbox("Limit to Two Lines", false, set_compact, example);
    example->ellipsis = libcocoa_control_checkbox("Last-Line Ellipsis", false, set_ellipsis, example);
    example->narrow = libcocoa_control_checkbox("Narrow Explanation", false, set_explanation_width, example);
    example->center_text = libcocoa_control_checkbox("Center Explanation", false, set_center_text, example);
    example->large_text = libcocoa_control_checkbox("Large Text", false, set_large_text, example);
    example->tint = libcocoa_control_checkbox("Tint Explanation", false, set_explanation_tint, example);
    example->accent = libcocoa_control_checkbox("Highlight Reference", false, set_accent, example);
    example->selectable = libcocoa_control_checkbox("Selectable Reference", false, set_selectable, example);
    const char *line_breaks[] = {"Omit Start", "Omit Middle", "Omit End", "Wrap by Character"};
    example->line_break = libcocoa_segmented_control_create(line_breaks, sizeof(line_breaks) / sizeof(line_breaks[0]));
    libcocoa_ref preview = libcocoa_view_create(0, 0, 0, 0);
    libcocoa_ref measure = libcocoa_control_button("Print Measured Heights", print_measured_heights, example);
    if (!example->explanation || !example->compact || !example->ellipsis || !example->narrow || !example->accent ||
        !example->window || !example->label || !example->selectable || !example->tint || !example->large_text || !example->center_text || !preview || !measure ||
        !libcocoa_segmented_control_select(example->line_break, 2) ||
        !libcocoa_segmented_control_set_callback(example->line_break, set_line_break, example)) {
        fputs("Could not create the label window.\n", stderr);
        exit(EXIT_FAILURE);
    }
    example->explanation_font_size = libcocoa_label_font_size(example->explanation);
    set_compact(example);
    set_ellipsis(example);
    set_explanation_width(example);
    const libcocoa_ref controls[] = {example->accent, example->selectable};
    libcocoa_ref options = libcocoa_stack_create(false, 8, controls, sizeof(controls) / sizeof(controls[0]));
    const libcocoa_ref explanation_controls[] = {example->compact, example->ellipsis, example->narrow};
    libcocoa_ref explanation_options = libcocoa_stack_create(false, 8, explanation_controls, 3);
    const libcocoa_ref style_controls[] = {example->tint, example->center_text, example->large_text};
    libcocoa_ref style_options = libcocoa_stack_create(false, 8, style_controls, sizeof(style_controls) / sizeof(style_controls[0]));
    const libcocoa_ref header_items[] = {
        options, example->line_break, explanation_options, style_options, example->explanation, measure,
    };
    libcocoa_ref header = libcocoa_stack_create(true, 8, header_items, sizeof(header_items) / sizeof(header_items[0]));
    libcocoa_view_attach_fill(example->label, preview);
    libcocoa_window_layout(example->window, header, preview, 12, 8);
    libcocoa_release(preview);
    libcocoa_release(header);
    libcocoa_release(options);
    libcocoa_release(explanation_options);
    libcocoa_release(style_options);
    libcocoa_release(measure);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_segmented_control_set_callback(example->line_break, NULL, NULL);
    libcocoa_release(example->window);
    libcocoa_release(example->label);
    libcocoa_release(example->explanation);
    libcocoa_release(example->selectable);
    libcocoa_release(example->accent);
    libcocoa_release(example->compact);
    libcocoa_release(example->ellipsis);
    libcocoa_release(example->narrow);
    libcocoa_release(example->tint);
    libcocoa_release(example->large_text);
    libcocoa_release(example->center_text);
    libcocoa_release(example->line_break);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Label Options", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
