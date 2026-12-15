#include <libcocoa/context_menu.h>
#include <libcocoa/appkit/view.h>
#include <libcocoa/image_view.h>
#include <libcocoa/interface.h>
#include <libcocoa/segmented_control.h>
#include <libcocoa/views.h>
#include <libcocoa/windows.h>
#include <libcocoa/workspace.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    const char *path;
    libcocoa_ref window;
    libcocoa_ref file;
    libcocoa_ref preview;
    libcocoa_ref scaling;
    libcocoa_ref frame;
    libcocoa_ref top_left;
    libcocoa_ref menu;
    libcocoa_ref descriptive_menu;
    libcocoa_ref animate;
    libcocoa_ref show_thumbnail;
    libcocoa_ref thumbnail;
} Example;

static void reveal(void *context)
{
    Example *example = context;
    libcocoa_ref urls = libcocoa_array_create(&example->file, 1);
    if (!libcocoa_workspace_reveal_file_urls(urls)) {
        fputs("Could not request Finder selection.\n", stderr);
    }
}

static void change_scaling(void *context)
{
    Example *example = context;
    const libcocoa_image_scaling modes[] = {
        LIBCOCOA_IMAGE_SCALE_FIT, LIBCOCOA_IMAGE_SCALE_ACTUAL_SIZE, LIBCOCOA_IMAGE_SCALE_SHRINK_ONLY,
        LIBCOCOA_IMAGE_SCALE_STRETCH,
    };
    long selected = libcocoa_segmented_control_selection(example->scaling);
    size_t count = sizeof(modes) / sizeof(modes[0]);
    if (selected < 0 || (size_t)selected >= count) return;
    libcocoa_image_view_set_scaling(example->preview, modes[selected]);
    for (size_t index = 0; index < count; ++index) {
        libcocoa_context_menu_set_item_enabled(example->menu, index, index != (size_t)selected);
    }
}

static void fit_image(void *context)
{
    Example *example = context;
    libcocoa_segmented_control_select(example->scaling, 0);
    change_scaling(example);
}

static void show_actual_size(void *context)
{
    Example *example = context;
    libcocoa_segmented_control_select(example->scaling, 1);
    change_scaling(example);
}

static void shrink_image(void *context)
{
    Example *example = context;
    libcocoa_segmented_control_select(example->scaling, 2);
    change_scaling(example);
}

static void stretch_image(void *context)
{
    Example *example = context;
    libcocoa_segmented_control_select(example->scaling, 3);
    change_scaling(example);
}

static void change_frame(void *context)
{
    Example *example = context;
    libcocoa_image_view_set_frame_style(example->preview, libcocoa_checkbox_checked(example->frame)
        ? LIBCOCOA_IMAGE_FRAME_PHOTO : LIBCOCOA_IMAGE_FRAME_NONE);
}

static void change_alignment(void *context)
{
    Example *example = context;
    libcocoa_image_view_set_alignment(example->preview, libcocoa_checkbox_checked(example->top_left)
        ? LIBCOCOA_IMAGE_ALIGN_TOP_LEFT : LIBCOCOA_IMAGE_ALIGN_CENTER);
}

static void rename_menu(void *context)
{
    Example *example = context;
    bool detailed = libcocoa_checkbox_checked(example->descriptive_menu);
    libcocoa_context_menu_set_item_title(example->menu, 0, detailed ? "Fit in Preview" : "Fit");
    libcocoa_context_menu_set_item_title(example->menu, 1, detailed ? "Show Original Size" : "Actual Size");
    libcocoa_context_menu_set_item_title(example->menu, 2, detailed ? "Fit Without Enlarging" : "Shrink Only");
    libcocoa_context_menu_set_item_title(example->menu, 3, detailed ? "Stretch to Fill Preview" : "Stretch");
}

static void change_animation(void *context)
{
    Example *example = context;
    libcocoa_image_view_set_animates(example->preview, libcocoa_checkbox_checked(example->animate));
}

static void update_thumbnail(void *context)
{
    Example *example = context;
    bool shown = libcocoa_checkbox_checked(example->show_thumbnail);
    libcocoa_ref image = shown ? libcocoa_image_view_copy_image(example->preview) : NULL;
    libcocoa_image_view_set_image(example->thumbnail, image);
    libcocoa_view_set_hidden(example->thumbnail, image == NULL);
    libcocoa_release(image);
}

static void start(void *context)
{
    Example *example = context;
    libcocoa_ref path = libcocoa_string_from_utf8(example->path);
    libcocoa_ref url = path ? libcocoa_url_from_path(path) : NULL;
    example->preview = libcocoa_image_view_create();
    if (!url || !libcocoa_image_view_set_file(example->preview, url)) {
        fprintf(stderr, "Could not open image: %s\n", example->path);
        libcocoa_release(example->preview);
        exit(EXIT_FAILURE);
    }

    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 420, 270, "Image Preview");
    libcocoa_ref button = libcocoa_control_button("Show in Finder", reveal, example);
    const char *modes[] = {"Fit", "Actual Size", "Shrink Only", "Stretch"};
    example->scaling = libcocoa_segmented_control_create(modes, sizeof(modes) / sizeof(modes[0]));
    example->frame = libcocoa_control_checkbox("Photo Frame", false, change_frame, example);
    example->top_left = libcocoa_control_checkbox("Align Top Left", false, change_alignment, example);
    example->descriptive_menu = libcocoa_control_checkbox("Descriptive Menu", false, rename_menu, example);
    example->animate = libcocoa_control_checkbox("Animate GIF", true, change_animation, example);
    example->show_thumbnail = libcocoa_control_checkbox("Show Thumbnail", false, update_thumbnail, example);
    example->thumbnail = libcocoa_image_view_create();
    libcocoa_ref body = libcocoa_view_create(0, 0, 0, 0);
    if (!button || !example->frame || !example->top_left || !example->descriptive_menu ||
        !example->animate || !example->show_thumbnail || !example->thumbnail || !body ||
        !libcocoa_window_set_represented_file(example->window, url) ||
        !libcocoa_segmented_control_set_callback(example->scaling, change_scaling, example)) {
        fputs("Could not create the image window.\n", stderr);
        libcocoa_release(example->preview);
        exit(EXIT_FAILURE);
    }
    const libcocoa_context_menu_item menu_items[] = {
        {"Fit", fit_image, example}, {"Actual Size", show_actual_size, example},
        {"Shrink Only", shrink_image, example}, {"Stretch", stretch_image, example},
    };
    example->menu = libcocoa_context_menu_create(menu_items, sizeof(menu_items) / sizeof(menu_items[0]));
    if (!example->menu || !libcocoa_view_set_context_menu(example->preview, example->menu)) {
        fputs("Could not create the image menu.\n", stderr);
        exit(EXIT_FAILURE);
    }
    change_scaling(example);
    example->file = libcocoa_retain(url);
    const libcocoa_ref actions[] = {button, example->scaling};
    libcocoa_ref toolbar = libcocoa_stack_create(false, 10, actions, 2);
    const libcocoa_ref options[] = {example->frame, example->top_left, example->descriptive_menu};
    libcocoa_ref display_options = libcocoa_stack_create(false, 10, options, 3);
    const libcocoa_ref more_options[] = {example->animate, example->show_thumbnail};
    libcocoa_ref more = libcocoa_stack_create(false, 10, more_options, 2);
    const libcocoa_ref header_items[] = {toolbar, display_options, more};
    libcocoa_ref header = libcocoa_stack_create(true, 8, header_items, 3);
    libcocoa_view_attach_fill(example->preview, body);
    NSView_setFrame((id)example->thumbnail, CGRectMake(8, 8, 68, 47));
    libcocoa_image_view_set_frame_style(example->thumbnail, LIBCOCOA_IMAGE_FRAME_GRAY_BEZEL);
    libcocoa_view_attach(example->thumbnail, body);
    update_thumbnail(example);
    libcocoa_window_layout(example->window, header, body, 12, 8);
    libcocoa_release(body);
    libcocoa_release(more);
    libcocoa_release(display_options);
    libcocoa_release(header);
    libcocoa_release(toolbar);
    libcocoa_release(button);
    libcocoa_window_minimum(example->window, 385, 175);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_segmented_control_set_callback(example->scaling, NULL, NULL);
    libcocoa_view_set_context_menu(example->preview, NULL);
    libcocoa_release(example->menu);
    libcocoa_release(example->window);
    libcocoa_release(example->file);
    libcocoa_release(example->preview);
    libcocoa_release(example->scaling);
    libcocoa_release(example->frame);
    libcocoa_release(example->top_left);
    libcocoa_release(example->descriptive_menu);
    libcocoa_release(example->animate);
    libcocoa_release(example->show_thumbnail);
    libcocoa_release(example->thumbnail);
}

int main(int argc, char **argv)
{
    if (argc != 2 || argv[1][0] == '\0') {
        fprintf(stderr, "Usage: %s IMAGE_PATH\n", argv[0]);
        return EXIT_FAILURE;
    }
    Example example = {.path = argv[1]};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Image Preview", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
