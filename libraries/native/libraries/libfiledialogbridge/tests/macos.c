#include <filedialogbridge/macos.h>
#include <libcocoa/panels.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#define CHECK(expression) do { \
    if (!(expression)) { \
        fprintf(stderr, "line %d: %s\n", __LINE__, #expression); \
        exit(EXIT_FAILURE); \
    } \
} while (0)

typedef struct {
    filedialogbridge_request *request;
    libcocoa_ref restart_parent;
    filedialogbridge_request *restarted_request;
    unsigned calls;
} Observations;

static const filedialogbridge_options open_options = {.title = "Open fixture"};
static const char *const save_filters[] = {"wav"};
static const filedialogbridge_options save_options = {
    .kind = FILEDIALOGBRIDGE_SAVE, .title = "Save fixture", .initial_directory = "/tmp",
    .default_filename = "C テスト.wav", .extensions = save_filters, .extension_count = 1,
};

static void on_cancel(filedialogbridge_request *request, const filedialogbridge_result *result, void *context)
{
    Observations *observations = context;
    CHECK(libcocoa_is_main_thread());
    CHECK(result->status == FILEDIALOGBRIDGE_CANCELLED && result->error == FILEDIALOGBRIDGE_OK);
    CHECK(result->path_count == 0 && result->paths == NULL);
    ++observations->calls;
    const bool first = observations->calls == 1;
    CHECK(request == (first ? observations->request : observations->restarted_request));
    CHECK(filedialogbridge_destroy(request) == FILEDIALOGBRIDGE_OK);
    if (first && observations->restart_parent) {
        CHECK(filedialogbridge_macos_start(observations->restart_parent, &save_options, on_cancel,
                                         observations, &observations->restarted_request) == FILEDIALOGBRIDGE_OK);
    }
}

static void start(libcocoa_ref parent, const filedialogbridge_options *options, Observations *observations)
{
    CHECK(filedialogbridge_macos_start(parent, options, on_cancel, observations,
                                     &observations->request) == FILEDIALOGBRIDGE_OK);
    CHECK(observations->request && observations->calls == 0);
}

static void reject(libcocoa_ref parent, const filedialogbridge_options *options, filedialogbridge_error expected)
{
    filedialogbridge_request *request = (filedialogbridge_request *)&request;
    CHECK(filedialogbridge_macos_start(parent, options, on_cancel, NULL, &request) == expected);
    CHECK(request == NULL);
}

static void wait_for_sheet(libcocoa_ref parent, bool shown)
{
    const time_t deadline = time(NULL) + 5;
    while (libcocoa_window_has_sheet(parent) != shown && time(NULL) < deadline) {
        libcocoa_run_loop_step(0.02);
    }
    CHECK(libcocoa_window_has_sheet(parent) == shown);
}

static void wait_for_callbacks(Observations *observations, unsigned count)
{
    const time_t deadline = time(NULL) + 5;
    while (observations->calls < count && time(NULL) < deadline) {
        libcocoa_run_loop_step(0.02);
    }
    CHECK(observations->calls == count);
}

static void mark_done(void *context) { *(bool *)context = true; }
static void next_turn(void *context) { libcocoa_enqueue_main(mark_done, context); }

static void drain_main_queue(void)
{
    bool done = false;
    const time_t deadline = time(NULL) + 5;
    libcocoa_enqueue_main(next_turn, &done);
    while (!done && time(NULL) < deadline) libcocoa_run_loop_step(0.02);
    CHECK(done);
}

static void check_cancel(libcocoa_ref parent)
{
    Observations queued = {0}, active = {0};
    const filedialogbridge_options invalid = {.initial_directory = "relative"};
    reject(NULL, &open_options, FILEDIALOGBRIDGE_INVALID_PARENT);
    reject(parent, &invalid, FILEDIALOGBRIDGE_INVALID_ARGUMENT);
    start(parent, &open_options, &queued);
    reject(parent, &open_options, FILEDIALOGBRIDGE_PARENT_BUSY);
    CHECK(!libcocoa_window_has_sheet(parent));
    CHECK(filedialogbridge_cancel(queued.request) == FILEDIALOGBRIDGE_OK && queued.calls == 0);
    wait_for_callbacks(&queued, 1);
    CHECK(!libcocoa_window_has_sheet(parent));

    start(parent, &save_options, &active);
    wait_for_sheet(parent, true);
    reject(parent, &open_options, FILEDIALOGBRIDGE_PARENT_BUSY);
    CHECK(filedialogbridge_cancel(active.request) == FILEDIALOGBRIDGE_OK && active.calls == 0);
    wait_for_callbacks(&active, 1);
    wait_for_sheet(parent, false);
    drain_main_queue();
    CHECK(queued.calls == 1 && active.calls == 1);
}

static void check_restart(libcocoa_ref parent)
{
    Observations observations = {.restart_parent = parent};
    start(parent, &open_options, &observations);
    CHECK(filedialogbridge_cancel(observations.request) == FILEDIALOGBRIDGE_OK);
    wait_for_callbacks(&observations, 1);
    CHECK(observations.restarted_request);
    wait_for_sheet(parent, true);
    CHECK(filedialogbridge_cancel(observations.restarted_request) == FILEDIALOGBRIDGE_OK);
    wait_for_callbacks(&observations, 2);
    wait_for_sheet(parent, false);
    drain_main_queue();
    CHECK(observations.calls == 2);
}

static void check_close(libcocoa_ref parent)
{
    Observations suppressed = {0}, active = {0};
    start(parent, &open_options, &suppressed);
    wait_for_sheet(parent, true);
    CHECK(filedialogbridge_destroy(suppressed.request) == FILEDIALOGBRIDGE_OK);
    wait_for_sheet(parent, false);
    drain_main_queue();
    CHECK(suppressed.calls == 0);

    start(parent, &open_options, &active);
    wait_for_sheet(parent, true);
    libcocoa_window_close(parent);
    wait_for_callbacks(&active, 1);
    wait_for_sheet(parent, false);
    reject(parent, &open_options, FILEDIALOGBRIDGE_INVALID_PARENT);
    drain_main_queue();
    CHECK(active.calls == 1);
}

int main(int argc, const char *argv[])
{
    CHECK(argc == 2);
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(libcocoa_application_initialize());
    libcocoa_ref parent = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 600, 400, "File dialog C test");
    CHECK(parent);
    libcocoa_window_set_opacity(parent, 0);
    libcocoa_window_present(parent, NULL, true);
    CHECK(libcocoa_window_visible(parent));
    if (strcmp(argv[1], "cancel") == 0) {
        check_cancel(parent);
    } else if (strcmp(argv[1], "restart") == 0) {
        check_restart(parent);
    } else {
        CHECK(strcmp(argv[1], "parent-close") == 0);
        check_close(parent);
    }
    if (libcocoa_window_visible(parent)) libcocoa_window_close(parent);
    libcocoa_release(parent);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
