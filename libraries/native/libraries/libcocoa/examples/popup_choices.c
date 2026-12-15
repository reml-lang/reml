#include <libcocoa/interface.h>
#include <libcocoa/popup_button.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref popup;
    libcocoa_ref coffee;
    libcocoa_ref open_right;
    libcocoa_ref hide_coffee;
    libcocoa_ref choose_id;
    libcocoa_ref tips;
    libcocoa_ref insert;
    libcocoa_ref status;
    bool matcha_inserted;
    libcocoa_ref long_title;
    libcocoa_ref add_tea;
    libcocoa_ref remove_tea;
} Example;

static void show_choice(void *context)
{
    Example *example = context;
    const char *title = libcocoa_popup_button_selected_title(example->popup);
    char text[96];
    long tag;
    if (title && libcocoa_popup_button_selected_tag(example->popup, &tag)) {
        snprintf(text, sizeof(text), "Choice %td: %s (ID %ld)", libcocoa_popup_button_selected_index(example->popup), title, tag);
    } else {
        snprintf(text, sizeof(text), "No choice");
    }
    libcocoa_control_text(example->status, text);
}

static void change_coffee(void *context)
{
    Example *example = context;
    bool available = libcocoa_checkbox_checked(example->coffee);
    if (!available && libcocoa_popup_button_selected_index(example->popup) == 1) {
        libcocoa_popup_button_select(example->popup, 0);
        show_choice(example);
    }
    libcocoa_popup_button_set_item_enabled(example->popup, 1, available);
}

static void rename_coffee(void *context)
{
    Example *example = context;
    libcocoa_popup_button_set_item_title(example->popup, 1,
        libcocoa_checkbox_checked(example->long_title) ? "Freshly Brewed Coffee" : "Coffee");
    show_choice(example);
}

static void add_tea(void *context)
{
    Example *example = context;
    if (libcocoa_popup_button_append(example->popup, "Herbal Tea")) {
        libcocoa_control_set_enabled(example->add_tea, false);
        libcocoa_control_set_enabled(example->remove_tea, true);
    }
    show_choice(example);
}

static void remove_tea(void *context)
{
    Example *example = context;
    if (libcocoa_popup_button_remove(example->popup, example->matcha_inserted ? 4 : 3)) {
        libcocoa_control_set_enabled(example->add_tea, true);
        libcocoa_control_set_enabled(example->remove_tea, false);
    }
    show_choice(example);
}

static void change_insert(void *context)
{
    Example *example = context;
    if (libcocoa_popup_button_insert(example->popup, 2, "抹茶")) {
        example->matcha_inserted = true;
        libcocoa_control_set_enabled(example->insert, false);
    }
    show_choice(example);
}

static void change_tips(void *context)
{
    Example *example = context;
    libcocoa_popup_button_set_item_tooltip(example->popup, 1,
        libcocoa_checkbox_checked(example->tips) ? "Freshly brewed, served hot" : NULL);
}

static void change_choose_id(void *context)
{
    Example *example = context;
    if (libcocoa_popup_button_select_tag(example->popup, 102)) {
        show_choice(example);
    }
}

static void change_hide_coffee(void *context)
{
    Example *example = context;
    bool hidden = libcocoa_checkbox_checked(example->hide_coffee);
    if (hidden && libcocoa_popup_button_selected_index(example->popup) == 1) {
        libcocoa_popup_button_select(example->popup, 0);
    }
    libcocoa_popup_button_set_item_hidden(example->popup, 1, hidden);
    show_choice(example);
}

static void change_open_right(void *context)
{
    Example *example = context;
    libcocoa_popup_button_set_preferred_edge(example->popup, libcocoa_checkbox_checked(example->open_right)
        ? LIBCOCOA_POPUP_EDGE_RIGHT : LIBCOCOA_POPUP_EDGE_BOTTOM);
}

static void start(void *context)
{
    Example *example = context;
    const char *titles[] = {"抹茶", "Coffee", "抹茶"};
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 460, 171, "Pop-up Choices");
    example->popup = libcocoa_popup_button_create(titles, sizeof(titles) / sizeof(titles[0]));
    example->insert = libcocoa_control_button("Insert Matcha", change_insert, example);
    example->tips = libcocoa_control_checkbox("Coffee Description", false, change_tips, example);
    example->choose_id = libcocoa_control_button("Choose Matcha 102", change_choose_id, example);
    example->hide_coffee = libcocoa_control_checkbox("Hide Coffee", false, change_hide_coffee, example);
    example->open_right = libcocoa_control_checkbox("Prefer Right", false, change_open_right, example);
    example->coffee = libcocoa_control_checkbox("Coffee Available", true, change_coffee, example);
    example->long_title = libcocoa_control_checkbox("Long Coffee Title", false, rename_coffee, example);
    example->add_tea = libcocoa_control_button("Add Tea", add_tea, example);
    example->remove_tea = libcocoa_control_button("Remove Tea", remove_tea, example);
    libcocoa_control_set_enabled(example->remove_tea, false);
    example->status = libcocoa_control_label("");
    if (!example->insert || !example->tips || !example->choose_id || !example->hide_coffee || !example->open_right || !example->window || !example->popup || !example->coffee || !example->status ||
        !example->long_title || !example->add_tea || !example->remove_tea ||
        !libcocoa_popup_button_set_callback(example->popup, show_choice, example)) {
        fputs("Could not create the pop-up window.\n", stderr);
        exit(EXIT_FAILURE);
    }
    libcocoa_popup_button_set_item_tag(example->popup, 0, 101);
    libcocoa_popup_button_set_item_tag(example->popup, 1, 200);
    libcocoa_popup_button_set_item_tag(example->popup, 2, 102);
    show_choice(example);
    const libcocoa_ref items[] = {example->popup, example->coffee, example->hide_coffee, example->open_right};
    libcocoa_ref row = libcocoa_stack_create(false, 8, items, 4);
    const libcocoa_ref options[] = {example->long_title, example->add_tea, example->remove_tea};
    libcocoa_ref actions = libcocoa_stack_create(false, 8, options, 3);
    const libcocoa_ref extra[] = {example->insert, example->tips, example->choose_id};
    libcocoa_ref options_row = libcocoa_stack_create(false, 8, extra, sizeof(extra) / sizeof(extra[0]));
    const libcocoa_ref header_items[] = {row, actions, options_row};
    libcocoa_ref header = libcocoa_stack_create(true, 8, header_items, 3);
    libcocoa_release(options_row);
    libcocoa_window_layout(example->window, header, example->status, 12, 8);
    libcocoa_release(header);
    libcocoa_release(actions);
    libcocoa_release(row);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_popup_button_set_callback(example->popup, NULL, NULL);
    libcocoa_release(example->window);
    libcocoa_release(example->popup);
    libcocoa_release(example->coffee);
    libcocoa_release(example->open_right);
    libcocoa_release(example->hide_coffee);
    libcocoa_release(example->choose_id);
    libcocoa_release(example->tips);
    libcocoa_release(example->insert);
    libcocoa_release(example->long_title);
    libcocoa_release(example->add_tea);
    libcocoa_release(example->remove_tea);
    libcocoa_release(example->status);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Choices", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
