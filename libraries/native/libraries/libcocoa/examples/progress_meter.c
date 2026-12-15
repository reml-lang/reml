#include <libcocoa/interface.h>
#include <libcocoa/progress_indicator.h>
#include <libcocoa/windows.h>

#include <math.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref progress;
    libcocoa_ref advance;
    libcocoa_ref reset;
    libcocoa_ref working;
} Example;

static void show_progress(Example *example, double fraction)
{
    if (libcocoa_progress_indicator_set_fraction(example->progress, fraction)) {
        printf("Progress: %.0f%%\n", 100 * fraction);
        fflush(stdout);
    }
}

static void advance(void *context)
{
    Example *example = context;
    double current = libcocoa_progress_indicator_fraction(example->progress);
    show_progress(example, fmin(current + 0.25, 1));
}

static void reset(void *context)
{
    show_progress(context, 0);
}

static void change_activity(void *context)
{
    Example *example = context;
    bool working = libcocoa_checkbox_checked(example->working);
    if (libcocoa_progress_indicator_set_indeterminate(example->progress, working)) {
        libcocoa_control_set_enabled(example->advance, !working);
        libcocoa_control_set_enabled(example->reset, !working);
    }
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 360, 96, "Progress Meter");
    example->progress = libcocoa_progress_indicator_create();
    example->advance = libcocoa_control_button("Advance", advance, example);
    example->reset = libcocoa_control_button("Reset", reset, example);
    example->working = libcocoa_control_checkbox("Working", false, change_activity, example);
    if (!example->window || !example->progress || !example->advance || !example->reset || !example->working) {
        fputs("Could not create the progress window.\n", stderr);
        exit(EXIT_FAILURE);
    }
    const libcocoa_ref buttons[] = {example->advance, example->reset, example->working};
    libcocoa_ref row = libcocoa_stack_create(false, 8, buttons, 3);
    libcocoa_window_layout(example->window, row, example->progress, 12, 8);
    libcocoa_release(row);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_progress_indicator_set_indeterminate(example->progress, false);
    libcocoa_release(example->window);
    libcocoa_release(example->progress);
    libcocoa_release(example->advance);
    libcocoa_release(example->reset);
    libcocoa_release(example->working);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Progress Meter", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
