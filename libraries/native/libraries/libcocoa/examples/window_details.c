#include <libcocoa/appkit/view.h>
#include <libcocoa/interface.h>
#include <libcocoa/popover.h>
#include <libcocoa/views.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref anchor;
    libcocoa_ref panel;
    libcocoa_ref message;
    libcocoa_ref keep_open;
    libcocoa_ref below;
    libcocoa_ref animate;
    libcocoa_ref larger;
    libcocoa_ref left_anchor;
    libcocoa_ref summary_mode;
    bool showing_summary;
} Example;

static libcocoa_ref create_details(Example *example, libcocoa_ref *message);

static void hide_details(void *context)
{
    Example *example = context;
    libcocoa_popover_close(example->panel);
}

static void show_details(void *context)
{
    Example *example = context;
    libcocoa_window_metrics metrics = libcocoa_window_get_metrics(example->window);
    char text[96];
    snprintf(text, sizeof(text), "Content size: %.0f × %.0f pt", metrics.width, metrics.height);
    bool summary = libcocoa_checkbox_checked(example->summary_mode);
    if (!libcocoa_popover_is_shown(example->panel) && summary != example->showing_summary) {
        libcocoa_ref message;
        libcocoa_ref content = create_details(example, &message);
        bool replaced = content && libcocoa_popover_set_content(example->panel, content);
        libcocoa_release(content);
        if (!replaced) return;
        example->message = message;
        example->showing_summary = summary;
    }
    libcocoa_control_text(example->message, example->showing_summary ? "This window can be resized." : text);
    libcocoa_popover_edge edge = libcocoa_checkbox_checked(example->below)
        ? LIBCOCOA_POPOVER_BELOW : LIBCOCOA_POPOVER_RIGHT;
    if (libcocoa_checkbox_checked(example->left_anchor)) {
        libcocoa_popover_show_relative_to_rect(example->panel, example->anchor, edge, 4, 4, 12, 12);
    } else {
        libcocoa_popover_show_at_edge(example->panel, example->anchor, edge);
    }
}

static void change_dismissal(void *context)
{
    Example *example = context;
    libcocoa_popover_set_behavior(example->panel, libcocoa_checkbox_checked(example->keep_open)
        ? LIBCOCOA_POPOVER_APPLICATION_DEFINED : LIBCOCOA_POPOVER_TRANSIENT);
}

static void change_animation(void *context)
{
    Example *example = context;
    libcocoa_popover_set_animates(example->panel, libcocoa_checkbox_checked(example->animate));
}

static void change_content_size(void *context)
{
    Example *example = context;
    bool large = libcocoa_checkbox_checked(example->larger);
    libcocoa_popover_set_content_size(example->panel, large ? 322 : 250, large ? 124 : 90);
}

static libcocoa_ref create_details(Example *example, libcocoa_ref *message)
{
    *message = NULL;
    libcocoa_ref view = libcocoa_view_create(0, 0, 250, 90);
    libcocoa_ref label = libcocoa_control_label("");
    libcocoa_ref close = libcocoa_control_button("Close Details", hide_details, example);
    if (!view || !label || !close) {
        libcocoa_release(view);
        libcocoa_release(label);
        libcocoa_release(close);
        return NULL;
    }
    NSView_setFrame((id)label, CGRectMake(12, 52, 226, 22));
    NSView_setFrame((id)close, CGRectMake(12, 12, 116, 28));
    libcocoa_view_attach(label, view);
    libcocoa_view_attach(close, view);
    *message = label;
    libcocoa_release(label);
    libcocoa_release(close);
    return view;
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 500, 150, "Window Details");
    example->anchor = libcocoa_control_button("Details", show_details, example);
    example->keep_open = libcocoa_control_checkbox("Keep Details Open", false, change_dismissal, example);
    example->below = libcocoa_control_checkbox("Show Below", false, NULL, NULL);
    example->animate = libcocoa_control_checkbox("Animate Details", true, change_animation, example);
    example->larger = libcocoa_control_checkbox("Larger Details", false, change_content_size, example);
    example->left_anchor = libcocoa_control_checkbox("Anchor to Left Side", false, NULL, NULL);
    example->summary_mode = libcocoa_control_checkbox("Summary Only", false, NULL, NULL);
    libcocoa_ref content = create_details(example, &example->message);
    example->panel = libcocoa_popover_create(content, 250, 90);
    libcocoa_release(content);
    if (!example->window || !example->anchor || !example->panel || !example->keep_open ||
        !example->below || !example->animate || !example->larger || !example->left_anchor ||
        !example->summary_mode) {
        fputs("Could not create the details popover.\n", stderr);
        exit(EXIT_FAILURE);
    }

    const libcocoa_ref controls[] = {example->anchor, example->keep_open, example->below, example->animate};
    libcocoa_ref toolbar = libcocoa_stack_create(false, 8, controls, 4);
    const libcocoa_ref settings[] = {example->larger, example->left_anchor, example->summary_mode};
    libcocoa_ref options = libcocoa_stack_create(false, 8, settings, 3);
    const libcocoa_ref rows[] = {toolbar, options};
    libcocoa_ref layout = libcocoa_stack_create(true, 6, rows, 2);
    libcocoa_window_layout(example->window, layout, NULL, 12, 8);
    libcocoa_release(layout);
    libcocoa_release(options);
    libcocoa_release(toolbar);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_popover_close(example->panel);
    libcocoa_release(example->panel);
    libcocoa_release(example->window);
    libcocoa_release(example->anchor);
    libcocoa_release(example->keep_open);
    libcocoa_release(example->below);
    libcocoa_release(example->animate);
    libcocoa_release(example->larger);
    libcocoa_release(example->left_anchor);
    libcocoa_release(example->summary_mode);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Window Details", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
