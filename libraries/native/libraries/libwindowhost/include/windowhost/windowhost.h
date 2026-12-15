#ifndef WINDOWHOST_H
#define WINDOWHOST_H

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct wh_context wh_context;
typedef struct wh_window wh_window;

typedef enum {
    WH_OK,
    WH_INVALID_ARGUMENT,
    WH_WRONG_THREAD,
    WH_INVALID_STATE,
    WH_STALE_CLOSE_REQUEST,
    WH_BUSY,
    WH_PLATFORM_ERROR,
    WH_OUT_OF_MEMORY
} wh_result;

typedef struct {
    double width, height;        /* Logical content units, excluding the title bar. */
    uint32_t pixel_width, pixel_height;
    double scale;
} wh_metrics;

typedef struct {
    bool shown;                  /* Presentation requested and permitted by the owner's state. */
    bool focused;                /* The OS reports this as the key window. */
    bool minimized;
    bool closed;
    uint64_t pending_close;
} wh_state;

typedef enum {
    WH_CLOSE_REQUESTED,
    WH_CLOSED,
    WH_METRICS_CHANGED,
    WH_STATE_CHANGED
} wh_event_kind;

typedef struct {
    wh_event_kind kind;
    wh_state state;
    wh_metrics metrics;
} wh_event;

typedef void (*wh_event_handler)(wh_window *window, const wh_event *event, void *userdata);

typedef struct {
    const char *title;           /* Copied at creation. UTF-8. */
    double width, height;
    wh_window *owner;            /* A live window in the same context, or NULL. */
    wh_event_handler handler;    /* NULL accepts close requests immediately. */
    void *userdata;
} wh_window_options;

typedef enum { WH_CLOSE_CANCEL, WH_CLOSE_ACCEPT } wh_close_decision;

/* The application initializes the native GUI and runs its event loop. Call on
   the UI thread. Events are synchronous, and their data is borrowed during the
   callback. Handlers may query state and metrics, read an existing pending
   close ID with wh_window_request_close, and resolve the request currently
   being delivered by WH_CLOSE_REQUESTED. Defer other mutations on this
   context to the event loop (WH_BUSY). The application owns userdata. */
wh_result wh_context_create(wh_context **out);
wh_result wh_context_destroy(wh_context *context);
wh_result wh_window_create(wh_context *context, const wh_window_options *options, wh_window **out);
/* Explicit destruction closes the window and its owned windows. Closed owned
   windows retain their handles and must each be destroyed by their caller. */
wh_result wh_window_destroy(wh_window *window);

wh_result wh_window_set_shown(wh_window *window, bool shown);
/* OS activation is a request. Observe the focused field for the actual result. */
wh_result wh_window_request_focus(wh_window *window);
wh_result wh_window_set_content_size(wh_window *window, double width, double height);
wh_result wh_window_get_state(const wh_window *window, wh_state *out);
wh_result wh_window_get_metrics(const wh_window *window, wh_metrics *out);

/* Repeated requests while one is pending return the same ID without a second
   callback. IDs are window-local. A callback may resolve before this returns. */
wh_result wh_window_request_close(wh_window *window, uint64_t *out_request);
wh_result wh_window_resolve_close(wh_window *window, uint64_t request, wh_close_decision decision);

#ifdef __cplusplus
}
#endif

#endif
