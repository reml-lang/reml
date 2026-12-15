#define _POSIX_C_SOURCE 200809L
#include <accessibilitybridge/linux.h>

#include <atspi/atspi.h>
#include <gio/gio.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define CHECK(condition) do { \
    if (!(condition)) { fprintf(stderr, "%d: %s\n", __LINE__, #condition); exit(1); } \
} while (0)

enum { ROOT = 1, TREE, ROW, OPEN, MENU, UNAVAILABLE, DETAILS, SORT, SUBMENU, BY_NAME };

typedef struct {
    ab_bridge *bridge;
    bool menu_open, submenu_open, details;
    unsigned commands;
} fixture;

static void publish(fixture *test, ab_id focused)
{
    const ab_node nodes[] = {
        {ROOT, 0, "Producer AT-SPI fixture", AB_GROUP, {0, 0, 340, 210}, 0, 0},
        {TREE, ROOT, "Project Tree", AB_TREE, {10, 8, 220, 36}, 0, 0},
        {ROW, TREE, "Demo Project", AB_TREE_ROW, {14, 10, 210, 22}, AB_SELECTED, AB_FOCUS | AB_SELECT},
        {OPEN, ROOT, "Open Row Menu", AB_BUTTON, {14, 52, 190, 30}, 0, AB_PRESS},
        {MENU, ROOT, "Row actions", AB_MENU, {12, 92, 194, 100}, test->menu_open ? 0 : AB_HIDDEN, 0},
        {UNAVAILABLE, MENU, "Unavailable command", AB_MENU_ITEM, {14, 94, 190, 28}, AB_DISABLED, AB_PRESS},
        {DETAILS, MENU, "Include details", AB_MENU_ITEM, {14, 127, 190, 28},
            AB_CHECKABLE | (test->details ? AB_CHECKED : 0), AB_PRESS},
        {SORT, MENU, "Sort options", AB_MENU_ITEM, {14, 160, 190, 28},
            test->submenu_open ? AB_EXPANDED : 0, AB_PRESS | AB_SHOW_MENU},
        {SUBMENU, SORT, "Sort", AB_MENU, {212, 160, 110, 34}, test->submenu_open ? 0 : AB_HIDDEN, 0},
        {BY_NAME, SUBMENU, "By name", AB_MENU_ITEM, {216, 162, 100, 28}, 0, AB_PRESS},
    };
    CHECK(ab_replace(test->bridge, nodes, sizeof(nodes) / sizeof(*nodes), ROOT, focused) == AB_OK);
}

static bool command(void *opaque, ab_id id, ab_action action)
{
    fixture *test = opaque;
    CHECK(action == AB_PRESS);
    ++test->commands;
    ab_id focused = ROW;
    switch (id) {
        case OPEN: test->menu_open = true; focused = DETAILS; break;
        case DETAILS: test->details = !test->details; focused = DETAILS; break;
        case SORT: test->submenu_open = true; focused = BY_NAME; break;
        case BY_NAME: test->submenu_open = test->menu_open = false; break;
        default: CHECK(false);
    }
    publish(test, focused);
    return true;
}

static AtspiAccessible *named(AtspiAccessible *parent, const char *wanted, int depth)
{
    if (!parent || depth == 0) return NULL;
    atspi_accessible_clear_cache(parent);
    gchar *name = atspi_accessible_get_name(parent, NULL);
    const bool match = name && !strcmp(name, wanted);
    g_free(name);
    if (match) return g_object_ref(parent);
    const int count = atspi_accessible_get_child_count(parent, NULL);
    for (int i = 0; i < count; ++i) {
        AtspiAccessible *child = atspi_accessible_get_child_at_index(parent, i, NULL);
        if (!child) continue;
        AtspiAccessible *found = named(child, wanted, depth - 1);
        g_object_unref(child);
        if (found) return found;
    }
    return NULL;
}

static AtspiAccessible *wait_for(AtspiAccessible *parent, const char *name)
{
    AtspiAccessible *result = NULL;
    for (unsigned i = 0; i < 100 && !result; ++i) {
        result = named(parent, name, 12);
        if (!result) g_usleep(20000);
    }
    return result;
}

static bool state(AtspiAccessible *node, AtspiStateType flag)
{
    atspi_accessible_clear_cache(node);
    AtspiStateSet *states = atspi_accessible_get_state_set(node);
    CHECK(states);
    const bool set = atspi_state_set_contains(states, flag);
    g_object_unref(states);
    return set;
}

static void press(AtspiAccessible *node)
{
    AtspiAction *actions = atspi_accessible_get_action_iface(node);
    CHECK(actions);
    const int count = atspi_action_get_n_actions(actions, NULL);
    int click = -1;
    for (int i = 0; i < count; ++i) {
        gchar *name = atspi_action_get_action_name(actions, i, NULL);
        if (name && !strcmp(name, "click")) click = i;
        g_free(name);
    }
    CHECK(click >= 0 && atspi_action_do_action(actions, click, NULL));
    g_object_unref(actions);
}

static void enable_a11y_bus(void)
{
    GDBusConnection *session = g_bus_get_sync(G_BUS_TYPE_SESSION, NULL, NULL);
    CHECK(session);
    GVariant *reply = g_dbus_connection_call_sync(session, "org.a11y.Bus", "/org/a11y/bus",
        "org.freedesktop.DBus.Properties", "Set", g_variant_new("(ssv)", "org.a11y.Status", "IsEnabled",
        g_variant_new_boolean(TRUE)), G_VARIANT_TYPE_UNIT, G_DBUS_CALL_FLAGS_NONE, 3000, NULL, NULL);
    CHECK(reply);
    g_variant_unref(reply);
    g_object_unref(session);
}

static int probe(void)
{
    enable_a11y_bus();
    CHECK(atspi_init() == 0);
    AtspiAccessible *desktop = atspi_get_desktop(0);
    CHECK(desktop);
    AtspiAccessible *root = wait_for(desktop, "Producer AT-SPI fixture");
    CHECK(root);
    AtspiAccessible *row = wait_for(root, "Demo Project");
    CHECK(row && atspi_accessible_get_role(row, NULL) == ATSPI_ROLE_TREE_ITEM);
    AtspiComponent *component = atspi_accessible_get_component_iface(row);
    CHECK(component);
    AtspiRect *bounds = atspi_component_get_extents(component, ATSPI_COORD_TYPE_WINDOW, NULL);
    CHECK(bounds && bounds->x == 14 && bounds->y == 10 && bounds->width == 210 && bounds->height == 22);
    g_free(bounds);
    g_object_unref(component);
    AtspiAccessible *open = wait_for(root, "Open Row Menu");
    CHECK(open);
    press(open);
    AtspiAccessible *disabled = wait_for(root, "Unavailable command");
    CHECK(disabled);
    CHECK(!state(disabled, ATSPI_STATE_ENABLED));
    CHECK(!state(disabled, ATSPI_STATE_SENSITIVE));
    AtspiAction *disabled_actions = atspi_accessible_get_action_iface(disabled);
    if (disabled_actions) {
        CHECK(atspi_action_get_n_actions(disabled_actions, NULL) == 0);
        g_object_unref(disabled_actions);
    }

    AtspiAccessible *details = wait_for(root, "Include details");
    CHECK(details && state(details, ATSPI_STATE_CHECKED));
    press(details);
    for (unsigned i = 0; i < 100 && state(details, ATSPI_STATE_CHECKED); ++i) g_usleep(20000);
    CHECK(!state(details, ATSPI_STATE_CHECKED));
    AtspiAccessible *sort = wait_for(root, "Sort options");
    CHECK(sort);
    press(sort);
    AtspiAccessible *by_name = wait_for(root, "By name");
    CHECK(by_name);
    press(by_name);
    for (unsigned i = 0; i < 100 && !state(row, ATSPI_STATE_FOCUSED); ++i) g_usleep(20000);
    CHECK(state(row, ATSPI_STATE_FOCUSED));
    g_object_unref(by_name);
    g_object_unref(sort);
    g_object_unref(details);
    g_object_unref(disabled);
    g_object_unref(open);
    g_object_unref(row);
    g_object_unref(root);
    g_object_unref(desktop);
    atspi_exit();
    puts("External AT-SPI: row bounds, disabled action, checked state, submenu and focus return passed");
    return 0;
}

int main(void)
{
    int ready[2];
    CHECK(pipe(ready) == 0);
    const pid_t child = fork();
    CHECK(child >= 0);
    if (child == 0) {
        close(ready[1]);
        char started;
        CHECK(read(ready[0], &started, 1) == 1);
        close(ready[0]);
        return probe();
    }
    close(ready[0]);
    fixture test = {.details = true};
    test.bridge = ab_create(command, &test);
    CHECK(test.bridge);
    publish(&test, ROW);
    ab_linux *adapter = ab_linux_attach(test.bridge, true);
    CHECK(adapter);
    CHECK(write(ready[1], "x", 1) == 1);
    close(ready[1]);

    struct pollfd wake = {.fd = ab_linux_event_fd(adapter), .events = POLLIN};
    struct timespec start, now;
    CHECK(clock_gettime(CLOCK_MONOTONIC, &start) == 0);
    int status;
    pid_t finished;
    while ((finished = waitpid(child, &status, WNOHANG)) == 0) {
        if (poll(&wake, 1, 100) > 0) CHECK(ab_linux_dispatch(adapter) == AB_OK);
        CHECK(clock_gettime(CLOCK_MONOTONIC, &now) == 0);
        if (now.tv_sec - start.tv_sec > 15) {
            kill(child, SIGTERM);
            CHECK(waitpid(child, &status, 0) == child);
            break;
        }
    }
    if (finished != child || !WIFEXITED(status) || WEXITSTATUS(status) != 0)
        fprintf(stderr, "The provider received %u menu actions.\n", test.commands);
    CHECK(finished == child && WIFEXITED(status) && WEXITSTATUS(status) == 0);
    CHECK(test.commands == 4 && !test.menu_open && !test.details && ab_focus(test.bridge) == ROW);
    CHECK(ab_linux_detach(adapter) == AB_OK);
    CHECK(ab_destroy(test.bridge) == AB_OK);
    return 0;
}
