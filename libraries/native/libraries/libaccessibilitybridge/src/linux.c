#include <accessibilitybridge/linux.h>
#include "accesskit_tree.h"

#include <errno.h>
#include <pthread.h>
#include <stdlib.h>
#include <sys/eventfd.h>
#include <unistd.h>

typedef struct queued_action {
    struct queued_action *next;
    ab_id id;
    accesskit_action action;
} queued_action;

struct ab_linux {
    ab_bridge *bridge;
    struct accesskit_unix_adapter *native;
    pthread_t owner;
    int event_fd;
    bool dispatching;

    /* AccessKit callbacks use only these fields under registry_lock. */
    uintptr_t token;
    struct ab_linux *next;
    struct accesskit_tree_update *snapshot;
    queued_action *first, *last;
    bool activated;
};

static pthread_mutex_t registry_lock = PTHREAD_MUTEX_INITIALIZER;
static ab_linux *registry;
static uintptr_t next_token;

static ab_linux *find_adapter(void *opaque)
{
    const uintptr_t token = (uintptr_t)opaque;
    ab_linux *adapter = registry;
    while (adapter && adapter->token != token) adapter = adapter->next;
    return adapter;
}

static void wake(const ab_linux *adapter)
{
    const uint64_t increment = 1;
    while (write(adapter->event_fd, &increment, sizeof(increment)) < 0 && errno == EINTR) {}
}

static struct accesskit_tree_update *activate(void *opaque)
{
    struct accesskit_tree_update *snapshot = NULL;
    pthread_mutex_lock(&registry_lock);
    ab_linux *adapter = find_adapter(opaque);
    if (adapter) {
        snapshot = adapter->snapshot;
        adapter->snapshot = NULL;
        adapter->activated = true;
        wake(adapter);
    }
    pthread_mutex_unlock(&registry_lock);
    return snapshot;
}

static void schedule(struct accesskit_action_request *request, void *opaque)
{
    queued_action *pending = malloc(sizeof(*pending));
    if (pending) {
        *pending = (queued_action){NULL, request->target_node, request->action};
        pthread_mutex_lock(&registry_lock);
        ab_linux *adapter = find_adapter(opaque);
        if (adapter) {
            if (adapter->last) adapter->last->next = pending;
            else adapter->first = pending;
            adapter->last = pending;
            wake(adapter);
            pending = NULL;
        }
        pthread_mutex_unlock(&registry_lock);
        free(pending);
    }
    accesskit_action_request_free(request);
}

static void deactivate(void *opaque) { (void)opaque; }

static struct accesskit_tree_update *make_update(void *opaque)
{
    const ab_linux *adapter = opaque;
    return ab_accesskit_tree(adapter->bridge, 1);
}

static void publish(ab_linux *adapter)
{
    struct accesskit_tree_update *next = make_update(adapter);
    pthread_mutex_lock(&registry_lock);
    struct accesskit_tree_update *previous = adapter->snapshot;
    adapter->snapshot = next;
    pthread_mutex_unlock(&registry_lock);
    if (previous) accesskit_tree_update_free(previous);
    if (adapter->native) accesskit_unix_adapter_update_if_active(adapter->native, make_update, adapter);
}

static void dispose(ab_linux *adapter)
{
    pthread_mutex_lock(&registry_lock);
    ab_linux **entry = &registry;
    while (*entry && *entry != adapter) entry = &(*entry)->next;
    if (*entry) *entry = adapter->next;
    pthread_mutex_unlock(&registry_lock);

    if (adapter->native) accesskit_unix_adapter_free(adapter->native);
    adapter->native = NULL;
    if (adapter->event_fd >= 0) close(adapter->event_fd);
    adapter->event_fd = -1;
    if (adapter->snapshot) accesskit_tree_update_free(adapter->snapshot);
    adapter->snapshot = NULL;
    while (adapter->first) {
        queued_action *next = adapter->first->next;
        free(adapter->first);
        adapter->first = next;
    }
    adapter->last = NULL;
}

static void destroy(ab_linux *adapter)
{
    dispose(adapter);
    free(adapter);
}

static void changed(void *opaque, const ab_event *events, size_t count)
{
    ab_linux *adapter = opaque;
    if (!count) return;
    if (events[0].changes & AB_DISCONNECTED) {
        adapter->bridge = NULL;
        dispose(adapter);
    } else {
        publish(adapter);
    }
}

ab_linux *ab_linux_attach(ab_bridge *bridge, bool focused)
{
    if (!ab_root(bridge)) return NULL;
    ab_linux *adapter = calloc(1, sizeof(*adapter));
    if (!adapter) return NULL;
    adapter->bridge = bridge;
    adapter->owner = pthread_self();
    adapter->event_fd = eventfd(0, EFD_NONBLOCK | EFD_CLOEXEC);
    if (adapter->event_fd < 0 || ab_observe(bridge, changed, adapter) != AB_OK) {
        destroy(adapter);
        return NULL;
    }

    publish(adapter);
    pthread_mutex_lock(&registry_lock);
    if (next_token < UINTPTR_MAX) {
        adapter->token = ++next_token;
        adapter->next = registry;
        registry = adapter;
    }
    pthread_mutex_unlock(&registry_lock);

    /* The numeric token remains valid if an old AT-SPI request outlives the adapter. */
    void *token = (void *)adapter->token;
    if (token) adapter->native = accesskit_unix_adapter_new(activate, token, schedule, token, deactivate, token);
    if (!adapter->native) {
        ab_unobserve(bridge, adapter);
        destroy(adapter);
        return NULL;
    }
    accesskit_unix_adapter_update_window_focus_state(adapter->native, focused);
    return adapter;
}

static bool on_owner(const ab_linux *adapter)
{
    return adapter && pthread_equal(adapter->owner, pthread_self());
}

ab_result ab_linux_detach(ab_linux *adapter)
{
    if (!adapter) return AB_OK;
    if (!on_owner(adapter)) return AB_INVALID;
    if (adapter->dispatching) return AB_BUSY;
    if (adapter->bridge) {
        const ab_result result = ab_unobserve(adapter->bridge, adapter);
        if (result != AB_OK) return result;
    }
    destroy(adapter);
    return AB_OK;
}

ab_result ab_linux_set_focus(ab_linux *adapter, bool focused)
{
    if (!on_owner(adapter)) return AB_INVALID;
    if (!adapter->native) return AB_GONE;
    accesskit_unix_adapter_update_window_focus_state(adapter->native, focused);
    return AB_OK;
}

int ab_linux_event_fd(const ab_linux *adapter)
{
    return on_owner(adapter) ? adapter->event_fd : -1;
}

ab_result ab_linux_dispatch(ab_linux *adapter)
{
    if (!on_owner(adapter)) return AB_INVALID;
    if (!adapter->native) return AB_GONE;
    if (adapter->dispatching) return AB_BUSY;
    uint64_t ready;
    ssize_t received;
    do { received = read(adapter->event_fd, &ready, sizeof(ready)); }
    while (received < 0 && errno == EINTR);
    if (received < 0 && errno != EAGAIN) return AB_INVALID;

    pthread_mutex_lock(&registry_lock);
    const bool activated = adapter->activated;
    adapter->activated = false;
    queued_action *pending = adapter->first;
    adapter->first = adapter->last = NULL;
    pthread_mutex_unlock(&registry_lock);

    adapter->dispatching = true;
    if (activated) publish(adapter);
    while (pending) {
        queued_action *next = pending->next;
        const ab_node *node = ab_find(adapter->bridge, pending->id);
        if (node) {
            const ab_action action = ab_accesskit_action(node, pending->action);
            if (action) ab_request(adapter->bridge, pending->id, action);
        }
        free(pending);
        pending = next;
    }
    adapter->dispatching = false;
    return AB_OK;
}
