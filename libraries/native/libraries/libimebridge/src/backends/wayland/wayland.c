#include <ime/ime_wayland.h>

#include "text_input_state.h"
#include "text-input-v3-client.h"

#include <math.h>
#include <stdlib.h>
#include <string.h>

typedef struct attachment {
    uint32_t id;
    struct attachment *next;
} attachment;

/* text-input と commit の通し番号は窓をまたいで座席に1つだけ持つ。 */
typedef struct {
    ime_runtime *runtime;
    struct wl_seat *seat;
    attachment *surfaces;
    uint32_t entered;
    struct zwp_text_input_v3 *input;
    ime_wayland_surrounding snapshot;
    ime_wayland_pending pending;
    uint32_t commits;
    uint32_t session_start;
    bool enabled;
    bool has_snapshot;
    bool has_surrounding;
    bool pending_failed;
    bool waiting_for_done;
} wayland_seat;

static ime_context *focused(const wayland_seat *state)
{
    ime_context *context = state->runtime->focused;
    if (context == NULL) {
        return NULL;
    }
    const attachment *window = context->surface->native;
    return window->id == state->entered ? context : NULL;
}

static void clear_pending(wayland_seat *state)
{
    free((void *)state->pending.preedit.text);
    free((void *)state->pending.commit.text);
    state->pending = (ime_wayland_pending){0};
    state->pending_failed = false;
}

static void commit_state(wayland_seat *state)
{
    zwp_text_input_v3_commit(state->input);
    ++state->commits;
}

static void disable(wayland_seat *state)
{
    clear_pending(state);
    if (state->enabled) {
        zwp_text_input_v3_disable(state->input);
        commit_state(state);
        state->enabled = false;
    }
}

static bool send_cursor(wayland_seat *state, ime_context *context)
{
    uint64_t caret;
    if (ime_has_preedit(context)) {
        caret = context->preedit.replacement.start + context->preedit.selection.cursor;
    } else {
        ime_document_info document;
        if (ime_get_document(context, &document) != IME_OK) {
            return false;
        }
        caret = document.selection.cursor;
    }
    ime_rect rect;
    ime_range actual;
    if (ime_get_rect(context, (ime_range){caret, caret}, &actual, &rect) != IME_OK ||
        actual.start > caret || actual.end < caret || !(rect.width >= 0 && rect.height >= 0)) {
        return false;
    }
    const double x = floor(rect.x);
    const double y = floor(rect.y);
    const double width = fmax(1, ceil(rect.x + rect.width) - x);
    const double height = fmax(1, ceil(rect.y + rect.height) - y);
    if (!(x >= INT32_MIN && x <= INT32_MAX && y >= INT32_MIN && y <= INT32_MAX &&
          width <= INT32_MAX && height <= INT32_MAX)) {
        return false;
    }
    zwp_text_input_v3_set_cursor_rectangle(state->input, (int32_t)x, (int32_t)y,
        (int32_t)width, (int32_t)height);
    return true;
}

static void capture_document(wayland_seat *state, ime_context *context)
{
    state->has_surrounding = ime_wayland_get_surrounding(context, &state->snapshot) == IME_OK;
    state->has_snapshot = state->has_surrounding;
    if (state->has_snapshot) {
        return;
    }
    /* Retain the selected range for commit and preedit without exposing text
       or accepting deletion outside that range. */
    ime_document_info document;
    if (ime_get_document(context, &document) != IME_OK) {
        return;
    }
    const ime_selection selection = document.selection;
    const bool forward = selection.anchor <= selection.cursor;
    const uint64_t start = forward ? selection.anchor : selection.cursor;
    const uint64_t end = forward ? selection.cursor : selection.anchor;
    state->snapshot.document_range = (ime_range){start, end};
    state->snapshot.selection = (ime_selection){selection.anchor - start, selection.cursor - start};
    state->snapshot.revision = document.revision;
    state->snapshot.generation = context->generation;
    state->has_snapshot = true;
}

static void send_document(wayland_seat *state, ime_context *context)
{
    if (state->has_surrounding) {
        zwp_text_input_v3_set_surrounding_text(state->input, state->snapshot.text,
            (int32_t)state->snapshot.selection.cursor, (int32_t)state->snapshot.selection.anchor);
    }
    send_cursor(state, context);
    commit_state(state);
}

static void enable(wayland_seat *state, ime_context *context)
{
    if (focused(state) != context || state->enabled) {
        return;
    }
    const bool sensitive = context->client.input_purpose == IME_INPUT_SENSITIVE;
    zwp_text_input_v3_enable(state->input);
    zwp_text_input_v3_set_content_type(state->input,
        sensitive ? ZWP_TEXT_INPUT_V3_CONTENT_HINT_HIDDEN_TEXT |
            ZWP_TEXT_INPUT_V3_CONTENT_HINT_SENSITIVE_DATA : ZWP_TEXT_INPUT_V3_CONTENT_HINT_NONE,
        sensitive ? ZWP_TEXT_INPUT_V3_CONTENT_PURPOSE_PASSWORD : ZWP_TEXT_INPUT_V3_CONTENT_PURPOSE_NORMAL);
    zwp_text_input_v3_set_text_change_cause(state->input, ZWP_TEXT_INPUT_V3_CHANGE_CAUSE_OTHER);
    capture_document(state, context);
    send_document(state, context);
    state->session_start = state->commits;
    state->enabled = true;
    state->waiting_for_done = false;
}

static void handle_enter(void *data, struct zwp_text_input_v3 *input, struct wl_surface *surface)
{
    (void)input;
    wayland_seat *state = data;
    state->entered = surface ? wl_proxy_get_id((struct wl_proxy *)surface) : 0;
    ime_context *context = focused(state);
    if (context != NULL) {
        enable(state, context);
    }
}

static void handle_leave(void *data, struct zwp_text_input_v3 *input, struct wl_surface *surface)
{
    (void)input;
    wayland_seat *state = data;
    if (surface && state->entered != wl_proxy_get_id((struct wl_proxy *)surface)) {
        return;
    }
    ime_context *context = focused(state);
    state->entered = 0;
    state->enabled = false;
    clear_pending(state);
    if (context != NULL) {
        ime_context_reset(context);
    }
}

static bool copy_event_text(ime_string *to, const char *text)
{
    free((void *)to->text);
    *to = (ime_string){0};
    if (text == NULL) {
        return true;
    }
    const size_t length = strlen(text);
    char *copy = malloc(length + 1);
    if (copy == NULL) {
        return false;
    }
    memcpy(copy, text, length + 1);
    *to = (ime_string){copy, length};
    return true;
}

static void handle_preedit(void *data, struct zwp_text_input_v3 *input, const char *text,
    int32_t begin, int32_t end)
{
    (void)input;
    wayland_seat *state = data;
    if (state->enabled) {
        state->pending_failed |= !copy_event_text(&state->pending.preedit, text);
        state->pending.cursor_begin = begin;
        state->pending.cursor_end = end;
    }
}

static void handle_commit(void *data, struct zwp_text_input_v3 *input, const char *text)
{
    (void)input;
    wayland_seat *state = data;
    if (state->enabled) {
        state->pending_failed |= !copy_event_text(&state->pending.commit, text);
        state->pending.has_commit = text != NULL;
    }
}

static void handle_delete(void *data, struct zwp_text_input_v3 *input, uint32_t before, uint32_t after)
{
    (void)input;
    wayland_seat *state = data;
    if (state->enabled) {
        state->pending.before_length = before;
        state->pending.after_length = after;
    }
}

static void handle_done(void *data, struct zwp_text_input_v3 *input, uint32_t serial)
{
    (void)input;
    wayland_seat *state = data;
    ime_context *context = focused(state);
    /* Ignore events queued for the previous field on this same proxy. */
    if (!state->enabled || context == NULL || state->pending_failed ||
        (serial - state->session_start) >= UINT32_C(0x80000000)) {
        clear_pending(state);
        return;
    }
    const ime_wayland_pending *pending = &state->pending;
    const bool has_edit = ime_has_preedit(context) || pending->preedit.length != 0 ||
        pending->has_commit || pending->before_length != 0 || pending->after_length != 0;
    const bool matched = serial == state->commits;
    bool update_state = matched;
    if (has_edit && state->has_snapshot) {
        const ime_result result = ime_wayland_apply_done(context, &state->snapshot, pending,
            serial, state->commits,
            &update_state);
        if (result != IME_OK && result != IME_STALE && !state->waiting_for_done) {
            clear_pending(state);
            return;
        }
        if (result != IME_OK) {
            update_state = matched;
        }
    }
    clear_pending(state);
    if (has_edit || state->waiting_for_done) {
        /* Even when the wire update is deferred, later edits use the current
           local cursor and revision. An idle acknowledgement needs no reply. */
        capture_document(state, context);
        if (update_state) {
            send_document(state, context);
        }
        state->waiting_for_done = !update_state;
    }
}

static const struct zwp_text_input_v3_listener listener = {
    .enter = handle_enter,
    .leave = handle_leave,
    .preedit_string = handle_preedit,
    .commit_string = handle_commit,
    .delete_surrounding_text = handle_delete,
    .done = handle_done
};

static void discard(ime_context *context)
{
    disable(context->surface->runtime->native);
}

static void focus_changed(ime_context *context, bool active)
{
    if (active) {
        enable(context->surface->runtime->native, context);
    }
}

static void layout_changed(ime_context *context)
{
    wayland_seat *state = context->surface->runtime->native;
    if (state->enabled && focused(state) == context && !state->waiting_for_done &&
        send_cursor(state, context)) {
        commit_state(state);
    }
}

static void release_surface(ime_surface *surface)
{
    ime_runtime *runtime = surface->runtime;
    wayland_seat *state = runtime->native;
    attachment **slot = &state->surfaces;
    while (*slot != surface->native) {
        slot = &(*slot)->next;
    }
    *slot = (*slot)->next;
    free(surface->native);
    if (!state->surfaces) {
        clear_pending(state);
        zwp_text_input_v3_destroy(state->input);
        free(state);
        runtime->native = NULL;
    }
}

static ime_capabilities capabilities(const ime_context *context)
{
    ime_capabilities flags = IME_CAP_PREEDIT | IME_CAP_REPLACE_TEXT | IME_CAP_NATIVE_CANDIDATE_UI;
    if (context->client.get_text_rect != NULL) {
        flags |= IME_CAP_CANDIDATE_POSITION;
    }
    if (context->client.input_purpose == IME_INPUT_TEXT) {
        flags |= IME_CAP_SURROUNDING_TEXT;
    }
    return flags;
}

const ime_backend_ops ime_wayland_ops = {
    .release_surface = release_surface,
    .discard = discard,
    .focus_changed = focus_changed,
    .layout_changed = layout_changed,
    .capabilities = capabilities
};

ime_result ime_wayland_attach(ime_runtime *runtime, struct wl_registry *registry,
    uint32_t manager_name, uint32_t manager_version, struct wl_seat *seat,
    struct wl_surface *native_surface, ime_surface **out)
{
    if (out == NULL) {
        return IME_INVALID_ARGUMENT;
    }
    *out = NULL;
    if (runtime == NULL || registry == NULL || seat == NULL || native_surface == NULL) {
        return IME_INVALID_ARGUMENT;
    }
    if (runtime->ops != &ime_wayland_ops || manager_version == 0) {
        return IME_UNSUPPORTED;
    }
    const ime_result check = ime_check_mutation(runtime);
    if (check != IME_OK) {
        return check;
    }
    wayland_seat *state = runtime->native;
    const uint32_t id = wl_proxy_get_id((struct wl_proxy *)native_surface);
    if (state) {
        if (seat != state->seat) {
            return IME_INVALID_ARGUMENT;
        }
        for (attachment *item = state->surfaces; item; item = item->next) {
            if (item->id == id) {
                return IME_BUSY;
            }
        }
    }
    attachment *item = calloc(1, sizeof(*item));
    if (!item) {
        return IME_OUT_OF_MEMORY;
    }
    if (!state) {
        state = calloc(1, sizeof(*state));
        if (!state) {
            free(item);
            return IME_OUT_OF_MEMORY;
        }
        state->runtime = runtime;
        state->seat = seat;
        struct zwp_text_input_manager_v3 *manager =
            wl_registry_bind(registry, manager_name, &zwp_text_input_manager_v3_interface, 1);
        if (manager) {
            state->input = zwp_text_input_manager_v3_get_text_input(manager, seat);
            zwp_text_input_manager_v3_destroy(manager);
        }
        if (!state->input) {
            free(item);
            free(state);
            return IME_OUT_OF_MEMORY;
        }
        zwp_text_input_v3_add_listener(state->input, &listener, state);
    }
    const ime_result result = ime_create_surface(runtime, item, out);
    if (result != IME_OK) {
        if (!runtime->native) {
            zwp_text_input_v3_destroy(state->input);
            free(state);
        }
        free(item);
        return result;
    }
    runtime->native = state;
    item->id = id;
    item->next = state->surfaces;
    state->surfaces = item;
    return IME_OK;
}
