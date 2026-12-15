#include <filedialogbridge/macos.h>
#include <libcocoa/interface.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct sample_window sample_window;
typedef void (*sample_action)(sample_window *sample);
typedef struct { sample_window *sample; sample_action action; } sample_button;

struct sample_window {
    const char *name;
    libcocoa_ref window, log;
    sample_window *other;
    filedialogbridge_request *request;
    size_t count;
    sample_button buttons[8];
};

static void record(sample_window *sample, const char *message)
{
    libcocoa_text_log_write(sample->log, message, true);
    libcocoa_text_log_write(sample->log, "\n", true);
    fprintf(stderr, "%s: %s\n", sample->name, message);
}

static void dialog_finished(filedialogbridge_request *request,
                            const filedialogbridge_result *result, void *context)
{
    sample_window *sample = context;
    sample->request = NULL;
    if (result->status == FILEDIALOGBRIDGE_SELECTED) {
        char summary[80];
        snprintf(summary, sizeof(summary), "Selected %zu path(s)", result->path_count);
        record(sample, summary);
        for (size_t i = 0; i < result->path_count; ++i) record(sample, result->paths[i]);
    } else if (result->status == FILEDIALOGBRIDGE_CANCELLED) {
        record(sample, "Cancelled");
    } else {
        char summary[120];
        snprintf(summary, sizeof(summary), "Failed: %s", filedialogbridge_error_message(result->error));
        record(sample, summary);
    }
    filedialogbridge_destroy(request);
}

static void start_dialog(sample_window *sample, filedialogbridge_options options)
{
    options.initial_directory = getenv("FILEDIALOGBRIDGE_SAMPLE_DIR");
    filedialogbridge_request *started = NULL;
    const filedialogbridge_error error = filedialogbridge_macos_start(
        sample->window, &options, dialog_finished, sample, &started);
    if (error == FILEDIALOGBRIDGE_OK) {
        sample->request = started;
    } else {
        char summary[120];
        snprintf(summary, sizeof(summary), "Start rejected: %s", filedialogbridge_error_message(error));
        record(sample, summary);
    }
}

static void open_wav(sample_window *sample)
{
    start_dialog(sample, (filedialogbridge_options){
        .kind = FILEDIALOGBRIDGE_OPEN, .title = "Open a WAV file",
        .extensions = (const char *[]){"wav"}, .extension_count = 1
    });
}

static void open_many(sample_window *sample)
{
    start_dialog(sample, (filedialogbridge_options){
        .kind = FILEDIALOGBRIDGE_OPEN, .title = "Open WAV, PRO, and SGP files",
        .extensions = (const char *[]){"wav", ".pro", "sgp"}, .extension_count = 3, .allow_multiple = 1
    });
}

static void save_wav(sample_window *sample)
{
    start_dialog(sample, (filedialogbridge_options){
        .kind = FILEDIALOGBRIDGE_SAVE, .title = "Choose where to save a WAV file",
        .extensions = (const char *[]){"wav"}, .extension_count = 1, .default_filename = "既存 file.wav"
    });
}

static void save_pro(sample_window *sample)
{
    start_dialog(sample, (filedialogbridge_options){
        .kind = FILEDIALOGBRIDGE_SAVE, .title = "Choose where to save a PRO file",
        .extensions = (const char *[]){"pro"}, .extension_count = 1, .default_filename = "新規 project"
    });
}

static void count_click(sample_window *sample)
{
    char message[80];
    snprintf(message, sizeof(message), "Clicks: %zu", ++sample->count);
    record(sample, message);
}

static void cancel_other(sample_window *sample) { filedialogbridge_cancel(sample->other->request); }
static void close_other(sample_window *sample) { libcocoa_window_close(sample->other->window); }
static void show_other(sample_window *sample) { libcocoa_window_focus(sample->other->window); }

static void click(void *context)
{
    const sample_button *button = context;
    button->action(button->sample);
}

static bool setup(sample_window *sample, double x)
{
    static const struct { const char *title; sample_action action; } buttons[] = {
        {"Open WAV", open_wav}, {"Open Multiple (WAV / PRO / SGP)", open_many},
        {"Save WAV", save_wav}, {"Save PRO", save_pro}, {"Count Click", count_click},
        {"Cancel Other Dialog", cancel_other}, {"Close Other Window", close_other},
        {"Show Other Window", show_other}
    };
    sample->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 430, 360, sample->name);
    if (!sample->window) return false;
    libcocoa_window_content_origin(sample->window, x, 160);
    libcocoa_window_minimum(sample->window, 420, 220);
    libcocoa_ref controls[sizeof(buttons) / sizeof(buttons[0])];
    for (size_t i = 0; i < sizeof(buttons) / sizeof(buttons[0]); ++i) {
        sample->buttons[i] = (sample_button){sample, buttons[i].action};
        controls[i] = libcocoa_control_button(buttons[i].title, click, &sample->buttons[i]);
    }
    libcocoa_ref rows[] = {
        libcocoa_stack_create(false, 8, controls, 2),
        libcocoa_stack_create(false, 8, controls + 2, 3),
        libcocoa_stack_create(false, 8, controls + 5, 3)
    };
    libcocoa_ref panel = libcocoa_stack_create(true, 8, rows, 3);
    libcocoa_ref scroll = libcocoa_text_log("Dialog results", 12, 0, &sample->log);
    libcocoa_window_layout(sample->window, panel, scroll, 12, 10);
    libcocoa_release(scroll);
    libcocoa_release(panel);
    for (size_t i = 0; i < 3; ++i) libcocoa_release(rows[i]);
    for (size_t i = 0; i < sizeof(controls) / sizeof(controls[0]); ++i) libcocoa_release(controls[i]);
    return true;
}

static void start(void *context)
{
    sample_window *windows = context;
    libcocoa_menu_install_window_list();
    if (!setup(&windows[0], 30) || !setup(&windows[1], 490)) {
        libcocoa_application_terminate(NULL);
        return;
    }
    libcocoa_window_present(windows[1].window, NULL, true);
    libcocoa_window_focus(windows[0].window);
}

static void shutdown(void *context)
{
    sample_window *windows = context;
    for (size_t i = 0; i < 2; ++i) {
        filedialogbridge_destroy(windows[i].request);
        libcocoa_release(windows[i].window);
    }
}

int main(void)
{
    sample_window windows[] = {{.name = "Window A"}, {.name = "Window B"}};
    windows[0].other = &windows[1];
    windows[1].other = &windows[0];
    libcocoa_application_run(&(libcocoa_application_callbacks){
        .quit_title = "Quit libfiledialogbridge Example",
        .start = start, .shutdown = shutdown, .context = windows
    });
    return 0;
}
