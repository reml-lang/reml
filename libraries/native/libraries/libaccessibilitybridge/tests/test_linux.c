#include <accessibilitybridge/linux.h>

#include <fcntl.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>

#define CHECK(condition) do { \
    if (!(condition)) { fprintf(stderr, "%d: %s\n", __LINE__, #condition); exit(1); } \
} while (0)

static void *check_thread_ownership(void *opaque)
{
    ab_linux *adapter = opaque;
    CHECK(ab_linux_event_fd(adapter) == -1);
    CHECK(ab_linux_dispatch(adapter) == AB_INVALID);
    CHECK(ab_linux_set_focus(adapter, false) == AB_INVALID);
    CHECK(ab_linux_detach(adapter) == AB_INVALID);
    return NULL;
}

int main(void)
{
    const ab_node nodes[] = {
        {1, 0, "AT-SPI contract", AB_GROUP, {0, 0, 200, 100}, 0, 0},
        {2, 1, "Apply changes", AB_CHECKBOX, {8, 12, 100, 28}, AB_CHECKED, AB_PRESS | AB_FOCUS},
        {3, 1, "Unavailable command", AB_BUTTON, {8, 45, 100, 28}, AB_DISABLED, AB_PRESS},
    };
    ab_bridge *bridge = ab_create(NULL, NULL);
    CHECK(bridge && !ab_linux_attach(bridge, false));
    CHECK(ab_replace(bridge, nodes, 3, 1, 2) == AB_OK);
    ab_linux *adapter = ab_linux_attach(bridge, true);
    CHECK(adapter && !ab_linux_attach(bridge, false));
    const int fd = ab_linux_event_fd(adapter);
    CHECK(fd >= 0 && (fcntl(fd, F_GETFL) & O_NONBLOCK) && (fcntl(fd, F_GETFD) & FD_CLOEXEC));

    pthread_t worker;
    CHECK(!pthread_create(&worker, NULL, check_thread_ownership, adapter));
    CHECK(!pthread_join(worker, NULL));

    CHECK(ab_linux_dispatch(adapter) == AB_OK);
    CHECK(ab_replace(bridge, nodes, 2, 1, 2) == AB_OK);
    CHECK(ab_linux_set_focus(adapter, false) == AB_OK);
    CHECK(ab_linux_detach(adapter) == AB_OK);

    adapter = ab_linux_attach(bridge, true);
    CHECK(adapter);
    CHECK(ab_disconnect(bridge) == AB_OK);
    CHECK(ab_linux_event_fd(adapter) == -1 && ab_linux_dispatch(adapter) == AB_GONE);
    CHECK(ab_linux_detach(adapter) == AB_OK);
    CHECK(ab_destroy(bridge) == AB_OK);
    return 0;
}
