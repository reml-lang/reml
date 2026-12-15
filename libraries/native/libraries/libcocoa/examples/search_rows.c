#include <libcocoa/interface.h>
#include <libcocoa/search_field.h>
#include <libcocoa/table_view.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref search;
    libcocoa_ref table;
    libcocoa_ref submit_only;
    libcocoa_ref recent;
    libcocoa_ref short_history;
} Example;

static const char *const fruit[] = {"りんご", "梨 🍐", "Orange", "Peach"};

static void filter_rows(void *context, const char *query)
{
    Example *example = context;
    const char *matches[sizeof(fruit) / sizeof(fruit[0])];
    size_t count = 0;
    for (size_t index = 0; index < sizeof(fruit) / sizeof(fruit[0]); ++index) {
        if (strstr(fruit[index], query)) {
            matches[count++] = fruit[index];
        }
    }
    if (libcocoa_table_replace_rows(example->table, matches, count)) {
        printf("Matches: %zu\n", count);
        fflush(stdout);
    }
}

static void change_search_mode(void *context)
{
    Example *example = context;
    libcocoa_search_field_set_submit_only(example->search, libcocoa_checkbox_checked(example->submit_only));
}

static void change_recent_menu(void *context)
{
    Example *example = context;
    const libcocoa_recent_search_menu menu = {"Recent Searches", "No Recent Searches", "Clear Recent Searches"};
    libcocoa_search_field_set_recent_menu(example->search,
        libcocoa_checkbox_checked(example->recent) ? &menu : NULL);
}

static void change_history_limit(void *context)
{
    Example *example = context;
    libcocoa_search_field_set_maximum_recents(example->search,
        libcocoa_checkbox_checked(example->short_history) ? 2 : -1);
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 450, 220, "Search Rows");
    example->search = libcocoa_search_field_create("Search fruit");
    example->table = libcocoa_table_create(fruit, sizeof(fruit) / sizeof(fruit[0]));
    example->submit_only = libcocoa_control_checkbox("Search on Return", false, change_search_mode, example);
    example->recent = libcocoa_control_checkbox("Recent Searches", true, change_recent_menu, example);
    example->short_history = libcocoa_control_checkbox("Keep Last Two", false, change_history_limit, example);
    if (!example->window || !example->search || !example->table || !example->submit_only ||
        !example->recent || !example->short_history) {
        fputs("Could not create the search window.\n", stderr);
        exit(EXIT_FAILURE);
    }
    libcocoa_search_field_set_callback(example->search, filter_rows, example);
    change_recent_menu(example);
    const libcocoa_ref options[] = {example->submit_only, example->recent, example->short_history};
    libcocoa_ref toolbar = libcocoa_stack_create(false, 12, options, 3);
    const libcocoa_ref controls[] = {example->search, toolbar};
    libcocoa_ref header = libcocoa_stack_create(true, 8, controls, 2);
    libcocoa_window_layout(example->window, header, example->table, 12, 8);
    libcocoa_release(header);
    libcocoa_release(toolbar);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
    libcocoa_window_focus_view(example->window, example->search);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_search_field_set_callback(example->search, NULL, NULL);
    libcocoa_release(example->window);
    libcocoa_release(example->search);
    libcocoa_release(example->table);
    libcocoa_release(example->submit_only);
    libcocoa_release(example->recent);
    libcocoa_release(example->short_history);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Search Rows", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
