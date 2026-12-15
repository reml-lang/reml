#include <libcocoa/watch.h>

#include <dispatch/dispatch.h>
#include <signal.h>
#include <stdbool.h>
#include <stdlib.h>
#include <unistd.h>

struct libcocoa_watch {
    dispatch_source_t source;
    libcocoa_watch_callback callback;
    void *context;
    int descriptor; /* A duplicate that lives as long as the source. */
};

static void handle(void *context)
{
    libcocoa_watch *watch = context;
    if (watch->callback) watch->callback(watch->context);
}

/* Runs after the last event handler, so the watch can be freed. */
static void release(void *context)
{
    libcocoa_watch *watch = context;
    if (watch->descriptor >= 0) close(watch->descriptor);
    dispatch_release(watch->source);
    free(watch);
}

static libcocoa_watch *prepare(dispatch_source_type_t type, uintptr_t handle_value, unsigned long mask,
                               int descriptor, libcocoa_watch_callback callback, void *context)
{
    libcocoa_watch *watch = malloc(sizeof(*watch));
    dispatch_source_t source = watch ? dispatch_source_create(type, handle_value, mask,
                                                              dispatch_get_main_queue()) : NULL;
    if (!source) {
        free(watch);
        if (descriptor >= 0) close(descriptor);
        return NULL;
    }
    *watch = (libcocoa_watch){source, callback, context, descriptor};
    dispatch_set_context(source, watch);
    dispatch_source_set_event_handler_f(source, handle);
    dispatch_source_set_cancel_handler_f(source, release);
    return watch;
}

static libcocoa_watch *start(dispatch_source_type_t type, uintptr_t handle_value, unsigned long mask,
                             int descriptor, libcocoa_watch_callback callback, void *context)
{
    libcocoa_watch *watch = prepare(type, handle_value, mask, descriptor, callback, context);
    if (watch) dispatch_resume(watch->source);
    return watch;
}

libcocoa_watch *libcocoa_watch_readable(int descriptor, libcocoa_watch_callback callback, void *context)
{
    if (!callback) return NULL;
    const int copy = dup(descriptor);
    if (copy < 0) return NULL;
    return start(DISPATCH_SOURCE_TYPE_READ, (uintptr_t)copy, 0, copy, callback, context);
}

libcocoa_watch *libcocoa_watch_writable(int descriptor, libcocoa_watch_callback callback, void *context)
{
    if (!callback) return NULL;
    const int copy = dup(descriptor);
    if (copy < 0) return NULL;
    return start(DISPATCH_SOURCE_TYPE_WRITE, (uintptr_t)copy, 0, copy, callback, context);
}

libcocoa_watch *libcocoa_watch_after(double seconds, libcocoa_watch_callback callback, void *context)
{
    if (!callback || !(seconds >= 0) || seconds > 86400) return NULL;
    libcocoa_watch *watch = prepare(DISPATCH_SOURCE_TYPE_TIMER, 0, 0, -1, callback, context);
    if (!watch) return NULL;
    dispatch_source_set_timer(watch->source,
                              dispatch_time(DISPATCH_TIME_NOW, (int64_t)(seconds * NSEC_PER_SEC)),
                              DISPATCH_TIME_FOREVER, NSEC_PER_MSEC);
    dispatch_resume(watch->source);
    return watch;
}

libcocoa_watch *libcocoa_watch_exit(long process_id, libcocoa_watch_callback callback, void *context)
{
    if (!callback || process_id <= 0) return NULL;
    return start(DISPATCH_SOURCE_TYPE_PROC, (uintptr_t)process_id, DISPATCH_PROC_EXIT, -1, callback, context);
}

void libcocoa_watch_cancel(libcocoa_watch *watch)
{
    if (!watch) return;
    watch->callback = NULL;
    dispatch_source_cancel(watch->source);
}
