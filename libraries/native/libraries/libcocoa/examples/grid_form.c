#include <libcocoa/entry.h>
#include <libcocoa/grid_view.h>
#include <libcocoa/interface.h>
#include <libcocoa/views.h>
#include <libcocoa/windows.h>

#include <CoreFoundation/CoreFoundation.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref name;
    libcocoa_ref email;
    libcocoa_ref status;
    libcocoa_ref preview;
    libcocoa_ref clear;
    libcocoa_ref review;
    libcocoa_ref work;
    libcocoa_ref select;
    libcocoa_ref preview_selection;
    libcocoa_ref right_align;
    libcocoa_ref align_labels;
    libcocoa_ref roomy_email;
    libcocoa_ref grid;
    libcocoa_ref email_only;
} Example;

static void preview_email(void *context)
{
    Example *example = context;
    bool selected = libcocoa_checkbox_checked(example->preview_selection);
    libcocoa_ref text = selected ? libcocoa_entry_copy_selected_text(example->email)
                                 : libcocoa_entry_copy_text(example->email);
    const char *email = libcocoa_string_utf8(text);
    const char *empty = selected ? "No selection" : "No email entered";
    libcocoa_control_text(example->status, email && *email ? email : empty);
    libcocoa_release(text);
}

static void mark_email_edit(void *context)
{
    Example *example = context;
    libcocoa_ref text = libcocoa_entry_copy_text(example->email);
    const char *characters = libcocoa_string_utf8(text);
    bool has_email = characters && *characters;
    libcocoa_control_set_enabled(example->preview, has_email);
    libcocoa_control_set_enabled(example->select, has_email);
    libcocoa_control_text(example->status, has_email ? "Email edited" : "No email entered");
    libcocoa_release(text);
}

static void select_email(void *context)
{
    Example *example = context;
    libcocoa_entry_select_all(example->email);
}

static bool select_domain_range(Example *example)
{
    bool selected = false;
    libcocoa_ref text = libcocoa_entry_copy_text(example->email);
    const char *bytes = libcocoa_string_utf8(text);
    const char *separator = bytes ? strrchr(bytes, '@') : NULL;
    if (separator && separator[1]) {
        libcocoa_ref prefix = libcocoa_string_from_bytes(bytes, (size_t)(separator + 1 - bytes));
        if (prefix) {
            size_t start = (size_t)CFStringGetLength((CFStringRef)prefix);
            size_t length = (size_t)CFStringGetLength((CFStringRef)text);
            selected = libcocoa_entry_select_range(example->email, (libcocoa_text_range){start, length - start});
        }
    }
    libcocoa_release(text);
    return selected;
}

static void select_domain(void *context)
{
    select_domain_range(context);
}

static void replace_domain(void *context)
{
    Example *example = context;
    if (select_domain_range(example)) libcocoa_entry_replace_selection(example->email, "example.org");
}

static void clear_form(void *context)
{
    Example *example = context;
    libcocoa_entry_set_text(example->name, "");
    libcocoa_entry_set_text(example->email, "");
    mark_email_edit(example);
}

static void change_review_mode(void *context)
{
    Example *example = context;
    bool reviewing = libcocoa_checkbox_checked(example->review);
    libcocoa_entry_set_read_only(example->name, reviewing);
    libcocoa_entry_set_read_only(example->email, reviewing);
    libcocoa_control_set_enabled(example->clear, !reviewing);
}

static void change_placeholder(void *context)
{
    Example *example = context;
    bool work = libcocoa_checkbox_checked(example->work);
    libcocoa_entry_set_placeholder(example->email, work ? "name@company.example" : "name@example.com");
    libcocoa_view_set_tooltip(example->email, work ? "Use your company email address." : "Return previews the address.");
    libcocoa_view_set_accessibility_label(example->email, work ? "Work email address" : "Email address");
}

static void change_alignment(void *context)
{
    Example *example = context;
    libcocoa_entry_set_alignment(example->email, libcocoa_checkbox_checked(example->right_align)
        ? LIBCOCOA_ENTRY_ALIGN_RIGHT : LIBCOCOA_ENTRY_ALIGN_NATURAL);
}

static void update_email_only(void *context)
{
    Example *example = context;
    libcocoa_grid_row_set_hidden(example->grid, 0, libcocoa_checkbox_checked(example->email_only));
}

static void update_roomy_email(void *context)
{
    Example *example = context;
    libcocoa_grid_row_set_padding(example->grid, 1, libcocoa_checkbox_checked(example->roomy_email) ? 18 : 0, 0);
}

static void update_align_labels(void *context)
{
    Example *example = context;
    libcocoa_grid_column_set_placement(example->grid, 0, libcocoa_checkbox_checked(example->align_labels)
        ? LIBCOCOA_GRID_PLACEMENT_TRAILING : LIBCOCOA_GRID_PLACEMENT_INHERITED);
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 520, 330, "Contact Form");
    example->name = libcocoa_control_entry("Your name", 170);
    example->email = libcocoa_control_entry("name@example.com", 170);
    example->status = libcocoa_control_label("");
    const libcocoa_ref cells[] = {
        libcocoa_control_label("Name"), example->name,
        libcocoa_control_label("Email address"), example->email,
    };
    example->grid = libcocoa_grid_create(2, 2, cells, 10, 12);
    example->preview = libcocoa_control_button("Preview Email", preview_email, example);
    example->clear = libcocoa_control_button("Clear Form", clear_form, example);
    example->select = libcocoa_control_button("Select Email", select_email, example);
    libcocoa_ref domain = libcocoa_control_button("Select Domain", select_domain, example);
    libcocoa_ref replace = libcocoa_control_button("Use Example Domain", replace_domain, example);
    example->review = libcocoa_control_checkbox("Review Only", false, change_review_mode, example);
    example->work = libcocoa_control_checkbox("Work Address", false, change_placeholder, example);
    example->preview_selection = libcocoa_control_checkbox("Selection Only", false, NULL, NULL);
    example->right_align = libcocoa_control_checkbox("Right Align", false, change_alignment, example);
    example->align_labels = libcocoa_control_checkbox("Right Align Labels", false, update_align_labels, example);
    example->roomy_email = libcocoa_control_checkbox("Space Above Email", false, update_roomy_email, example);
    example->email_only = libcocoa_control_checkbox("Email Only", false, update_email_only, example);
    if (!example->window || !example->grid || !example->preview || !example->clear || !example->select || !example->review ||
        !example->work || !example->status || !example->preview_selection || !domain || !replace ||
        !example->right_align || !example->email_only || !example->roomy_email || !example->align_labels ||
        !libcocoa_entry_set_change_callback(example->email, mark_email_edit, example) ||
        !libcocoa_entry_set_submit_callback(example->email, preview_email, example)) {
        fputs("Could not create the contact form.\n", stderr);
        exit(EXIT_FAILURE);
    }
    mark_email_edit(example);
    change_placeholder(example);
    libcocoa_view_set_accessibility_label(example->name, "Contact name");
    libcocoa_view_set_accessibility_identifier(example->name, "contact.name");
    libcocoa_view_set_accessibility_identifier(example->email, "contact.email");
    const libcocoa_ref buttons[] = {example->preview, example->clear, example->right_align};
    libcocoa_ref actions = libcocoa_stack_create(false, 8, buttons, 3);
    const libcocoa_ref ranges[] = {example->select, domain, replace};
    libcocoa_ref selection = libcocoa_stack_create(false, 8, ranges, 3);
    const libcocoa_ref choices[] = {example->review, example->work, example->preview_selection};
    libcocoa_ref options = libcocoa_stack_create(false, 8, choices, 3);
    const libcocoa_ref layout_choices[] = {example->email_only, example->roomy_email, example->align_labels};
    libcocoa_ref layout_options = libcocoa_stack_create(false, 8, layout_choices, 3);
    const libcocoa_ref items[] = {example->grid, actions, selection, options, layout_options, example->status};
    libcocoa_ref body = libcocoa_stack_create(true, 8, items, 6);
    libcocoa_window_layout(example->window, body, NULL, 12, 0);
    libcocoa_release(body);
    libcocoa_release(actions);
    libcocoa_release(options);
    libcocoa_release(layout_options);
    libcocoa_release(selection);
    libcocoa_release(domain);
    libcocoa_release(replace);
    libcocoa_release(cells[0]);
    libcocoa_release(cells[2]);
    libcocoa_window_minimum(example->window, 460, 290);
    libcocoa_window_center(example->window);
    libcocoa_window_set_initial_focus(example->window, example->email);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_entry_set_change_callback(example->email, NULL, NULL);
    libcocoa_entry_set_submit_callback(example->email, NULL, NULL);
    libcocoa_release(example->window);
    libcocoa_release(example->grid);
    libcocoa_release(example->name);
    libcocoa_release(example->email);
    libcocoa_release(example->status);
    libcocoa_release(example->preview);
    libcocoa_release(example->clear);
    libcocoa_release(example->review);
    libcocoa_release(example->work);
    libcocoa_release(example->select);
    libcocoa_release(example->preview_selection);
    libcocoa_release(example->right_align);
    libcocoa_release(example->align_labels);
    libcocoa_release(example->roomy_email);
    libcocoa_release(example->email_only);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Contact Form", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
