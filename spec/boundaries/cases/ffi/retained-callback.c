#include "reml_retained_callback.h"
#include <uv.h>

struct Timer {
    uv_timer_t timer;
    void *token;
    int32_t result;
    unsigned notifications;
    unsigned completions;
};

static uv_loop_t loop;
static struct Timer timers[2];
static void *rejected;
static bool initialized;
static bool error;

static void timer_closed(uv_handle_t *handle) {
    struct Timer *timer = handle->data;
    if (!reml_retained_callback_closed_v1(timer->token)
        || reml_retained_callback_closed_v1(timer->token)
        || reml_retained_callback_invoke_v1(timer->token) != 0) {
        error = true;
    }
    ++timer->completions;
}

static void timer_fired(uv_timer_t *handle) {
    struct Timer *timer = handle->data;
    ++timer->notifications;
    timer->result = reml_retained_callback_invoke_v1(timer->token);
    if (!reml_retained_callback_ready_to_close_v1(timer->token)) {
        error = true;
        reml_retained_callback_request_close_v1(timer->token);
    }
    uv_close((uv_handle_t *)handle, timer_closed);
}

int32_t register_timer(void *token, int32_t index) {
    if (index < 0 || index >= 2 || timers[index].token != NULL) {
        rejected = token;
        return -7;
    }
    if (!initialized) {
        if (uv_loop_init(&loop) != 0) { return -8; }
        initialized = true;
    }
    struct Timer *timer = &timers[index];
    if (uv_timer_init(&loop, &timer->timer) != 0) { return -9; }
    timer->timer.data = timer;
    if (uv_timer_start(&timer->timer, timer_fired, 0, 0) != 0
        || !reml_retained_callback_accept_v1(token)) {
        uv_close((uv_handle_t *)&timer->timer, NULL);
        return -10;
    }
    timer->token = token;
    return 0;
}

int32_t request_timer_close(int32_t index, bool allow) {
    if (index < 0 || index >= 2 || !allow) { return -1; }
    void *token = timers[index].token;
    if (!reml_retained_callback_request_close_v1(token)
        || !reml_retained_callback_request_close_v1(token)
        || reml_retained_callback_ready_to_close_v1(token)
        || reml_retained_callback_invoke_v1(token) != 0) {
        error = true;
        return -2;
    }
    return 0;
}

struct ForeignThreadProbe { void *token; int32_t result; };

static void invoke_from_wrong_thread(void *data) {
    struct ForeignThreadProbe *probe = data;
    probe->result = reml_retained_callback_invoke_v1(probe->token);
}

int32_t run_timers(void) {
    if (!initialized || rejected == NULL || reml_retained_callback_accept_v1(rejected)
        || reml_retained_callback_invoke_v1(rejected) != 0
        || timers[0].notifications != 0 || timers[1].notifications != 0) {
        return 1;
    }
    struct ForeignThreadProbe probe = {timers[0].token, -1};
    uv_thread_t worker;
    if (uv_thread_create(&worker, invoke_from_wrong_thread, &probe) != 0
        || uv_thread_join(&worker) != 0 || probe.result != 0) {
        return 4;
    }
    uv_run(&loop, UV_RUN_DEFAULT);
    if (uv_loop_close(&loop) != 0 || error) { return 2; }
    for (unsigned index = 0; index < 2; ++index) {
        if (timers[index].notifications != 1 || timers[index].completions != 1
            || timers[index].result != (int32_t)index + 1) {
            return 3;
        }
    }
    return 42;
}
