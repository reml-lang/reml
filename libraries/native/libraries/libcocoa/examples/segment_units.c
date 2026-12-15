#include <libcocoa/context_menu.h>
#include <libcocoa/interface.h>
#include <libcocoa/segmented_control.h>
#include <libcocoa/windows.h>

#include <math.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref units;
    libcocoa_ref label;
    libcocoa_ref metric_only;
    libcocoa_ref adjust;
    double centimeters;
    libcocoa_ref long_labels;
    libcocoa_ref wide;
    libcocoa_ref menu_arrow;
    libcocoa_ref tint_units;
    libcocoa_ref separated;
    libcocoa_ref equal;
} Example;

static void update(void *context)
{
    Example *example = context;
    long selected = libcocoa_segmented_control_selection(example->units);
    char text[48];
    if (selected == 1) {
        snprintf(text, sizeof(text), "%.1f in", example->centimeters / 2.54);
    } else {
        snprintf(text, sizeof(text), "%.1f cm", example->centimeters);
    }
    libcocoa_control_text(example->label, text);
}

static void change_available_units(void *context)
{
    Example *example = context;
    bool metric_only = libcocoa_checkbox_checked(example->metric_only);
    if (metric_only) {
        libcocoa_segmented_control_select(example->units, 0);
        update(example);
    }
    libcocoa_segmented_control_set_enabled(example->units, 1, !metric_only);
}

static void adjust_length(void *context)
{
    Example *example = context;
    long selected = libcocoa_segmented_control_selection(example->adjust);
    if (selected < 0) return;
    example->centimeters = fmax(0, example->centimeters + (selected == 0 ? -2.54 : 2.54));
    update(example);
}

static void rename_units(void *context)
{
    Example *example = context;
    bool descriptive = libcocoa_checkbox_checked(example->long_labels);
    libcocoa_segmented_control_set_label(example->units, 0, descriptive ? "Centimeters" : "cm");
    libcocoa_segmented_control_set_label(example->units, 1, descriptive ? "Inches" : "in");
}

static void change_width(void *context)
{
    Example *example = context;
    double width = libcocoa_checkbox_checked(example->wide) ? 92 : 0;
    libcocoa_segmented_control_set_width(example->units, 0, width);
    libcocoa_segmented_control_set_width(example->units, 1, width);
}

static void change_equal(void *context)
{
    Example *example = context;
    libcocoa_segmented_control_set_distribution(example->units, libcocoa_checkbox_checked(example->equal) ? LIBCOCOA_SEGMENT_DISTRIBUTION_EQUAL : LIBCOCOA_SEGMENT_DISTRIBUTION_FILL);
}

static void change_separated(void *context)
{
    Example *example = context;
    libcocoa_segmented_control_set_style(example->units, libcocoa_checkbox_checked(example->separated) ? LIBCOCOA_SEGMENT_STYLE_SEPARATED : LIBCOCOA_SEGMENT_STYLE_AUTOMATIC);
}

static void change_tint_units(void *context)
{
    Example *example = context;
    const libcocoa_rgba color = {0.28, 0.57, 0.39, 1};
    libcocoa_segmented_control_set_selected_color(example->units,
        libcocoa_checkbox_checked(example->tint_units) ? &color : NULL);
}

static void reset_length(void *context)
{
    Example *example = context;
    example->centimeters = 25.4;
    update(example);
}

static void change_menu_arrow(void *context)
{
    Example *example = context;
    libcocoa_segmented_control_set_menu_indicator(example->units, 0, libcocoa_checkbox_checked(example->menu_arrow));
}

static void start(void *context)
{
    Example *example = context;
    const char *labels[] = {"cm", "in"};
    const char *adjustments[] = {"−", "+"};
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 580, 175, "Length");
    example->centimeters = 25.4;
    example->units = libcocoa_segmented_control_create(labels, 2);
    example->adjust = libcocoa_segmented_control_create(adjustments, 2);
    example->label = libcocoa_control_label("");
    example->metric_only = libcocoa_control_checkbox("Metric Only", false, change_available_units, example);
    example->long_labels = libcocoa_control_checkbox("Full Unit Names", false, rename_units, example);
    example->equal = libcocoa_control_checkbox("Equal Segments", false, change_equal, example);
    example->separated = libcocoa_control_checkbox("Separate Units", false, change_separated, example);
    example->tint_units = libcocoa_control_checkbox("Tint Selected Unit", false, change_tint_units, example);
    example->menu_arrow = libcocoa_control_checkbox("Menu Arrow", false, change_menu_arrow, example);
    example->wide = libcocoa_control_checkbox("Wide Units", false, change_width, example);
    if (!example->equal || !example->separated || !example->tint_units || !example->menu_arrow || !example->window || !example->label || !example->metric_only || !example->long_labels || !example->wide ||

        !libcocoa_segmented_control_set_momentary(example->adjust, true) ||
        !libcocoa_segmented_control_set_callback(example->adjust, adjust_length, example) ||
        !libcocoa_segmented_control_set_callback(example->units, update, example)) {
        fputs("Could not create the length controls.\n", stderr);
        exit(EXIT_FAILURE);
    }
    const libcocoa_context_menu_item actions_menu[] = {{"Reset Length", reset_length, example}};
    libcocoa_ref menu = libcocoa_context_menu_create(actions_menu, 1);
    if (!menu || !libcocoa_segmented_control_set_menu(example->units, 0, menu)) {
        fputs("Could not create the unit menu.\n", stderr);
        exit(EXIT_FAILURE);
    }
    libcocoa_release(menu);
    update(example);
    libcocoa_segmented_control_set_tooltip(example->units, 0, "Centimeters");
    libcocoa_segmented_control_set_tooltip(example->units, 1, "Inches");
    const libcocoa_ref items[] = {example->units, example->label, example->metric_only};
    libcocoa_ref row = libcocoa_stack_create(false, 12, items, 3);
    libcocoa_ref caption = libcocoa_control_label("Adjust Length");
    const libcocoa_ref actions[] = {caption, example->adjust, example->long_labels, example->wide};
    libcocoa_ref adjustments_row = libcocoa_stack_create(false, 8, actions, 4);
    const libcocoa_ref options[] = {example->equal, example->separated, example->tint_units, example->menu_arrow};
    libcocoa_ref option_row = libcocoa_stack_create(false, 8, options, sizeof(options) / sizeof(options[0]));
    const libcocoa_ref rows[] = {row, adjustments_row, option_row};
    libcocoa_ref header = libcocoa_stack_create(true, 8, rows, 3);
    libcocoa_release(option_row);
    libcocoa_window_layout(example->window, header, NULL, 12, 8);
    libcocoa_release(header);
    libcocoa_release(adjustments_row);
    libcocoa_release(caption);
    libcocoa_release(row);
    libcocoa_window_minimum(example->window, 510, 130);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_segmented_control_set_menu(example->units, 0, NULL);
    libcocoa_segmented_control_set_callback(example->units, NULL, NULL);
    libcocoa_segmented_control_set_callback(example->adjust, NULL, NULL);
    libcocoa_release(example->window);
    libcocoa_release(example->units);
    libcocoa_release(example->label);
    libcocoa_release(example->metric_only);
    libcocoa_release(example->adjust);
    libcocoa_release(example->long_labels);
    libcocoa_release(example->wide);
    libcocoa_release(example->menu_arrow);
    libcocoa_release(example->tint_units);
    libcocoa_release(example->separated);
    libcocoa_release(example->equal);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Length", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
