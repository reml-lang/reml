#include <libcocoa/image_view.h>
#include <libcocoa/interface.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref apply;
    libcocoa_ref status;
    libcocoa_ref pack_icon;
    libcocoa_ref tint_content;
    libcocoa_ref toolbar_bezel;
    libcocoa_ref borderless;
    libcocoa_ref colored_bezel;
    libcocoa_ref icon_at_end;
    libcocoa_ref show_icon;
    libcocoa_ref icon;
    libcocoa_ref archived;
    libcocoa_ref archive_status;
    libcocoa_ref preview;
    libcocoa_ref preview_status;
} Example;

static void apply_filters(void *context)
{
    Example *example = context;
    libcocoa_control_text(example->status, "Filters applied");
}

static void change_icon_at_end(void *context);

static void change_icon(void *context)
{
    Example *example = context;
    libcocoa_button_set_image(example->apply,
        libcocoa_checkbox_checked(example->show_icon) ? example->icon : NULL);
    if (libcocoa_checkbox_checked(example->show_icon)) {
        change_icon_at_end(example);
    }
}

static void change_icon_at_end(void *context)
{
    Example *example = context;
    libcocoa_button_set_image_position(example->apply, libcocoa_checkbox_checked(example->icon_at_end)
        ? LIBCOCOA_BUTTON_IMAGE_TRAILING : LIBCOCOA_BUTTON_IMAGE_LEADING);
}

static void change_colored_bezel(void *context)
{
    Example *example = context;
    const libcocoa_rgba accent = {0.17, 0.56, 0.35, 1};
    libcocoa_button_set_bezel_color(example->apply,
        libcocoa_checkbox_checked(example->colored_bezel) ? &accent : NULL);
}

static void change_borderless(void *context)
{
    Example *example = context;
    libcocoa_button_set_bordered(example->apply, !libcocoa_checkbox_checked(example->borderless));
}

static void change_toolbar_bezel(void *context)
{
    Example *example = context;
    libcocoa_button_set_bezel_style(example->apply, libcocoa_checkbox_checked(example->toolbar_bezel)
        ? LIBCOCOA_BUTTON_BEZEL_TOOLBAR : LIBCOCOA_BUTTON_BEZEL_PUSH);
}

static void change_tint_content(void *context)
{
    Example *example = context;
    const libcocoa_rgba accent = {0.48, 0.19, 0.74, 1};
    libcocoa_button_set_content_tint(example->apply,
        libcocoa_checkbox_checked(example->tint_content) ? &accent : NULL);
}

static void change_pack_icon(void *context)
{
    Example *example = context;
    libcocoa_button_set_image_hugs_title(example->apply, libcocoa_checkbox_checked(example->pack_icon));
}

static void report_archive_status(void *context)
{
    Example *example = context;
    libcocoa_check_state state;
    if (libcocoa_checkbox_get_state(example->archived, &state)) {
        const char *labels[] = {"Some archives included", "No archives included", "All archives included"};
        libcocoa_control_text(example->archive_status, labels[state + 1]);
    }
}

static void show_preview(void *context)
{
    Example *example = context;
    libcocoa_control_text(example->preview_status, libcocoa_checkbox_checked(example->preview)
        ? "Preview running" : "Preview stopped");
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 495, 355, "Filter Controls");
    example->apply = libcocoa_control_button("Apply Filters", apply_filters, example);
    example->status = libcocoa_control_label("No filters applied");
    example->archived = libcocoa_control_checkbox("Include Archived", false, report_archive_status, example);
    example->archive_status = libcocoa_control_label("");
    example->preview = libcocoa_control_toggle_button("Start Preview", "Stop Preview", false, show_preview, example);
    example->preview_status = libcocoa_control_label("Preview stopped");
    example->pack_icon = libcocoa_control_checkbox("Keep Icon with Title", false, change_pack_icon, example);
    example->tint_content = libcocoa_control_checkbox("Tint Borderless Action", false, change_tint_content, example);
    example->toolbar_bezel = libcocoa_control_checkbox("Toolbar Style", false, change_toolbar_bezel, example);
    example->borderless = libcocoa_control_checkbox("Hide Action Border", false, change_borderless, example);
    example->colored_bezel = libcocoa_control_checkbox("Tint Action Border", false, change_colored_bezel, example);
    example->icon_at_end = libcocoa_control_checkbox("Icon After Title", false, change_icon_at_end, example);
    example->show_icon = libcocoa_control_checkbox("Show Action Icon", false, change_icon, example);
    example->icon = libcocoa_image_create_system_symbol("line.3.horizontal.decrease.circle", NULL);
    if (!example->preview || !example->preview_status || !example->archived || !example->archive_status || !example->pack_icon || !example->tint_content || !example->toolbar_bezel || !example->borderless || !example->colored_bezel || !example->icon_at_end || !example->window || !example->apply || !example->status || !example->show_icon) {
        fputs("Could not create the filter controls.\n", stderr);
        exit(EXIT_FAILURE);
    }
    libcocoa_control_set_enabled(example->show_icon, example->icon != NULL);
    change_toolbar_bezel(example);
    change_pack_icon(example);
    libcocoa_checkbox_set_allows_mixed(example->archived, true);
    libcocoa_checkbox_set_state(example->archived, LIBCOCOA_CHECK_MIXED);
    report_archive_status(example);
    libcocoa_ref start_icon = libcocoa_image_create_system_symbol("play.circle", "Start");
    libcocoa_ref stop_icon = libcocoa_image_create_system_symbol("stop.circle", "Stop");
    if (start_icon && stop_icon) {
        libcocoa_button_set_image(example->preview, start_icon);
        libcocoa_button_set_alternate_image(example->preview, stop_icon);
        libcocoa_button_set_image_position(example->preview, LIBCOCOA_BUTTON_IMAGE_LEADING);
    }
    libcocoa_release(start_icon);
    libcocoa_release(stop_icon);
    const libcocoa_ref options1[] = {example->show_icon, example->icon_at_end, example->pack_icon};
    libcocoa_ref row1 = libcocoa_stack_create(false, 8, options1, 3);
    const libcocoa_ref options2[] = {example->colored_bezel, example->borderless, example->toolbar_bezel};
    libcocoa_ref row2 = libcocoa_stack_create(false, 8, options2, 3);
    const libcocoa_ref options3[] = {example->tint_content};
    libcocoa_ref row3 = libcocoa_stack_create(false, 8, options3, 1);
    const libcocoa_ref archive_options[] = {example->archived, example->archive_status};
    libcocoa_ref archive_row = libcocoa_stack_create(false, 8, archive_options, 2);
    const libcocoa_ref preview_options[] = {example->preview, example->preview_status};
    libcocoa_ref preview_row = libcocoa_stack_create(false, 8, preview_options, 2);
    const libcocoa_ref rows[] = {row1, row2, row3, archive_row, preview_row, example->status};
    libcocoa_ref body = libcocoa_stack_create(true, 12, rows, 6);
    libcocoa_release(archive_row);
    libcocoa_release(preview_row);
    libcocoa_window_layout(example->window, body, example->apply, 16, 12);
    libcocoa_release(row1);
    libcocoa_release(row2);
    libcocoa_release(row3);
    libcocoa_release(body);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_release(example->window);
    libcocoa_release(example->apply);
    libcocoa_release(example->status);
    libcocoa_release(example->pack_icon);
    libcocoa_release(example->tint_content);
    libcocoa_release(example->toolbar_bezel);
    libcocoa_release(example->borderless);
    libcocoa_release(example->colored_bezel);
    libcocoa_release(example->icon_at_end);
    libcocoa_release(example->show_icon);
    libcocoa_release(example->icon);
    libcocoa_release(example->archived);
    libcocoa_release(example->archive_status);
    libcocoa_release(example->preview);
    libcocoa_release(example->preview_status);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Filter Controls", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
