#include "task.h"

#include <libcocoa/panels.h>
#include <libcocoa/watch.h>

#include <stdlib.h>

/* Reads per notification, so a flood of output does not starve the window. */
enum { CHUNK = 16 * 1024, CHUNKS = 4 };

typedef struct {
    task *owner;
    pb_stream stream;
    libcocoa_watch *watch;
} reader;

struct task {
    pb_process *process;
    reader readers[2];
    libcocoa_watch *exit_watch;
    task_callbacks callbacks;
    bool running, stop_requested;
    int references;     /* The owner and a pending enqueued check. */
    bool destroyed;
};

static bool read_some(task *job, pb_stream stream)
{
    char buffer[CHUNK];
    size_t count;
    const pb_result result = pb_read(job->process, stream, buffer, sizeof(buffer), &count);
    if (result == PB_OK) {
        job->callbacks.output(job->callbacks.context, buffer, count);
        return true;
    }
    if (result != PB_AGAIN) {
        libcocoa_watch_cancel(job->readers[stream].watch);
        job->readers[stream].watch = NULL;
    }
    return false;
}

static void readable(void *context)
{
    reader *source = context;
    for (int i = 0; i < CHUNKS && read_some(source->owner, source->stream); ++i) {}
}

static void cancel_watches(task *job)
{
    for (int i = 0; i < 2; ++i) {
        libcocoa_watch_cancel(job->readers[i].watch);
        job->readers[i].watch = NULL;
    }
    libcocoa_watch_cancel(job->exit_watch);
    job->exit_watch = NULL;
}

static void exited(void *context)
{
    task *job = context;
    pb_status status;
    if (!job->running || pb_poll(job->process, &status) != PB_OK) return;
    job->running = false;
    /* Take what is left. Processes the command left behind may still hold the
     * pipes open, so stop at the first empty read, and bound a busy one. */
    for (pb_stream stream = PB_STDOUT; stream <= PB_STDERR; ++stream) {
        for (int i = 0; i < 256 && read_some(job, stream); ++i) {}
    }
    cancel_watches(job);
    job->callbacks.done(job->callbacks.context, status);
}

static void release(task *job)
{
    if (--job->references == 0) free(job);
}

/* The command may have exited before it could be watched. */
static void check_exit(void *context)
{
    task *job = context;
    if (!job->destroyed) exited(job);
    release(job);
}

task *task_start(const char *const *argv, const char *directory, const task_callbacks *callbacks,
                 int *os_error)
{
    task *job = calloc(1, sizeof(*job));
    if (!job) return NULL;
    const pb_options options = {.argv = argv, .directory = directory};
    if (pb_start(&options, &job->process, os_error) != PB_OK) {
        free(job);
        return NULL;
    }
    job->callbacks = *callbacks;
    job->running = true;
    job->references = 2;
    for (pb_stream stream = PB_STDOUT; stream <= PB_STDERR; ++stream) {
        job->readers[stream] = (reader){job, stream, NULL};
        job->readers[stream].watch = libcocoa_watch_readable(pb_descriptor(job->process, stream), readable,
                                                             &job->readers[stream]);
    }
    job->exit_watch = libcocoa_watch_exit(pb_id(job->process), exited, job);
    libcocoa_enqueue_main(check_exit, job);
    return job;
}

bool task_running(const task *job) { return job && job->running; }

void task_stop(task *job)
{
    if (!task_running(job)) return;
    pb_stop(job->process, job->stop_requested);
    job->stop_requested = true;
}

void task_destroy(task *job)
{
    if (!job || job->destroyed) return;
    job->destroyed = true;
    job->running = false;
    cancel_watches(job);
    pb_destroy(job->process);
    job->process = NULL;
    release(job);
}
