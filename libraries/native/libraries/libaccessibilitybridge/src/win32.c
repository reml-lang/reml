#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <commctrl.h>

#include <accessibilitybridge/win32.h>
#include "accesskit_tree.h"

#include <stdlib.h>

typedef struct queued_action {
    struct queued_action *next;
    ab_id id;
    accesskit_action action;
} queued_action;

struct ab_win32 {
    ab_bridge *bridge;
    struct accesskit_windows_adapter *native;
    HWND window;
    DWORD thread;
    UINT deliver;
    UINT_PTR token;
    double scale;
    /* The registry and queued requests are protected by queue_lock. All
     * other state, including native tree updates, belongs to the UI thread. */
    struct ab_win32 *next;
    queued_action *first, *last;
};

static SRWLOCK queue_lock = SRWLOCK_INIT;
static ab_win32 *adapters;
static UINT_PTR next_token;
static const unsigned subclass_id;
static const wchar_t window_slot[] = L"accessibilitybridge.win32.attachment";
static LRESULT CALLBACK handle_message(HWND, UINT, WPARAM, LPARAM, UINT_PTR, DWORD_PTR);

static struct accesskit_tree_update *make_update(void *opaque)
{
    const ab_win32 *adapter = opaque;
    return ab_accesskit_tree(adapter->bridge, adapter->scale);
}

static void raise(struct accesskit_windows_queued_events *events)
{
    if (events) accesskit_windows_queued_events_raise(events);
}

static void update(ab_win32 *adapter)
{
    if (adapter->native)
        raise(accesskit_windows_adapter_update_if_active(adapter->native, make_update, adapter));
}

static double window_scale(HWND window)
{
    const UINT dpi = GetDpiForWindow(window);
    return (dpi ? dpi : USER_DEFAULT_SCREEN_DPI) / 96.0;
}

static void update_scale(ab_win32 *adapter, double scale)
{
    if (adapter->scale == scale) return;
    adapter->scale = scale;
    update(adapter);
}

static queued_action *take_actions(ab_win32 *adapter)
{
    queued_action *first = adapter->first;
    adapter->first = adapter->last = NULL;
    return first;
}

static void schedule(struct accesskit_action_request *request, void *opaque)
{
    /* A numeric token stays safe even if a UI Automation client retains a
     * provider and makes a request after the native adapter is freed. */
    const UINT_PTR token = (UINT_PTR)opaque;
    queued_action *pending = malloc(sizeof(*pending));
    if (pending) {
        *pending = (queued_action){NULL, request->target_node, request->action};
        AcquireSRWLockExclusive(&queue_lock);
        ab_win32 *adapter = adapters;
        while (adapter && adapter->token != token) adapter = adapter->next;
        if (adapter && (adapter->last || PostMessageW(adapter->window, adapter->deliver, token, 0))) {
            if (adapter->last) adapter->last->next = pending;
            else adapter->first = pending;
            adapter->last = pending;
            pending = NULL;
        }
        ReleaseSRWLockExclusive(&queue_lock);
        free(pending);
    }
    accesskit_action_request_free(request);
}

static void deliver_actions(ab_win32 *adapter)
{
    AcquireSRWLockExclusive(&queue_lock);
    queued_action *pending = take_actions(adapter);
    ReleaseSRWLockExclusive(&queue_lock);
    while (pending) {
        queued_action *next = pending->next;
        const ab_node *node = adapter->native ? ab_find(adapter->bridge, pending->id) : NULL;
        if (node) {
            const ab_action action = ab_accesskit_action(node, pending->action);
            if (action) ab_request(adapter->bridge, pending->id, action);
        }
        free(pending);
        pending = next;
    }
}

static void dispose_native(ab_win32 *adapter)
{
    if (!adapter->window) return;
    RemoveWindowSubclass(adapter->window, handle_message, (UINT_PTR)&subclass_id);
    RemovePropW(adapter->window, window_slot);

    AcquireSRWLockExclusive(&queue_lock);
    ab_win32 **entry = &adapters;
    while (*entry && *entry != adapter) entry = &(*entry)->next;
    if (*entry) *entry = adapter->next;
    queued_action *pending = take_actions(adapter);
    ReleaseSRWLockExclusive(&queue_lock);
    while (pending) {
        queued_action *next = pending->next;
        free(pending);
        pending = next;
    }

    adapter->window = NULL;
    if (adapter->native) accesskit_windows_adapter_free(adapter->native);
    adapter->native = NULL;
}

static void changed(void *opaque, const ab_event *events, size_t count)
{
    ab_win32 *adapter = opaque;
    if (!count) return;
    if (events[0].changes & AB_DISCONNECTED) {
        adapter->bridge = NULL;
        dispose_native(adapter);
        return;
    }
    update(adapter);
}

static LRESULT CALLBACK handle_message(HWND window, UINT message, WPARAM wparam, LPARAM lparam,
                                       UINT_PTR subclass, DWORD_PTR user)
{
    (void)subclass;
    ab_win32 *adapter = (ab_win32 *)user;
    if (message == adapter->deliver && wparam == adapter->token) {
        deliver_actions(adapter);
        return 0;
    }
    switch (message) {
        case WM_GETOBJECT:
            if (adapter->native) {
                accesskit_opt_lresult result = accesskit_windows_adapter_handle_wm_getobject(
                    adapter->native, wparam, lparam, make_update, adapter);
                if (result.has_value) return result.value;
            }
            break;
        case WM_SETFOCUS: case WM_KILLFOCUS:
        case WM_EXITMENULOOP: case WM_ENTERMENULOOP:
        case WM_EXITSIZEMOVE: case WM_ENTERSIZEMOVE:
            if (adapter->native) {
                const bool focused = message == WM_SETFOCUS ||
                    ((message == WM_EXITMENULOOP || message == WM_EXITSIZEMOVE) && GetFocus() == window);
                raise(accesskit_windows_adapter_update_window_focus_state(adapter->native, focused));
            }
            break;
        case WM_DPICHANGED:
            update_scale(adapter, HIWORD(wparam) / 96.0);
            break;
        case WM_DPICHANGED_AFTERPARENT:
            update_scale(adapter, window_scale(window));
            break;
        case WM_NCDESTROY:
            if (ab_unobserve(adapter->bridge, adapter) == AB_OK) adapter->bridge = NULL;
            dispose_native(adapter);
            break;
    }
    return DefSubclassProc(window, message, wparam, lparam);
}

ab_win32 *ab_win32_attach(ab_bridge *bridge, void *window)
{
    HWND hwnd = window;
    const DWORD thread = GetCurrentThreadId();
    if (!hwnd || GetWindowThreadProcessId(hwnd, NULL) != thread || !ab_root(bridge)) return NULL;
    ab_win32 *adapter = calloc(1, sizeof(*adapter));
    if (!adapter) return NULL;
    adapter->bridge = bridge;
    adapter->window = hwnd;
    adapter->thread = thread;
    adapter->scale = window_scale(hwnd);
    adapter->deliver = RegisterWindowMessageW(L"accessibilitybridge.action.v1");
    if (!adapter->deliver || GetPropW(hwnd, window_slot) ||
        ab_observe(bridge, changed, adapter) != AB_OK) {
        free(adapter);
        return NULL;
    }

    AcquireSRWLockExclusive(&queue_lock);
    if (next_token < UINTPTR_MAX) {
        adapter->token = ++next_token;
        adapter->next = adapters;
        adapters = adapter;
    }
    ReleaseSRWLockExclusive(&queue_lock);
    if (!adapter->token || !SetPropW(hwnd, window_slot, adapter) ||
        !SetWindowSubclass(hwnd, handle_message, (UINT_PTR)&subclass_id, (DWORD_PTR)adapter)) {
        ab_unobserve(bridge, adapter);
        dispose_native(adapter);
        free(adapter);
        return NULL;
    }
    adapter->native = accesskit_windows_adapter_new(hwnd, GetFocus() == hwnd, schedule, (void *)adapter->token);
    if (!adapter->native) {
        ab_win32_detach(adapter);
        return NULL;
    }
    return adapter;
}

ab_result ab_win32_detach(ab_win32 *adapter)
{
    if (!adapter) return AB_OK;
    if (GetCurrentThreadId() != adapter->thread) return AB_INVALID;
    if (adapter->bridge) {
        const ab_result result = ab_unobserve(adapter->bridge, adapter);
        if (result != AB_OK) return result;
    }
    dispose_native(adapter);
    free(adapter);
    return AB_OK;
}
