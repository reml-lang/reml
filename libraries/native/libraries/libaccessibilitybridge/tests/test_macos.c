#include <accessibilitybridge/macos.h>
#include <libcocoa/canvas.h>
#include <libcocoa/views.h>
#include <libcocoa/windows.h>
#include <stdio.h>
#include <stdlib.h>

#define CHECK(x) do { if (!(x)) { fprintf(stderr, "line %d: %s\n", __LINE__, #x); exit(1); } } while (0)

static void verify_attachment(bool canvas)
{
    libcocoa_ref window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 120, 90, "AX fixture");
    CHECK(window);
    libcocoa_ref view = libcocoa_window_content(window);
    if (canvas) {
        const libcocoa_canvas_callbacks callbacks = {0};
        view = libcocoa_canvas_create(120, 90, &callbacks, NULL);
        CHECK(view);
        libcocoa_window_set_content(window, view);
    }

    ab_bridge *bridge = ab_create(NULL, NULL);
    CHECK(bridge);
    const ab_id button = (UINT64_C(1) << 32) + 1;
    ab_node nodes[] = {{1, 0, "Window", AB_GROUP, {0, 0, 120, 90}, 0, 0},
                      {button, 1, "Open", AB_BUTTON, {0, 0, 40, 20}, 0, AB_PRESS | AB_FOCUS}};
    CHECK(ab_replace(bridge, nodes, 2, 1, button) == AB_OK);
    ab_macos *(*attach)(ab_bridge *, void *, bool) = canvas ? ab_macos_attach_canvas : ab_macos_attach;
    ab_macos *mac = attach(bridge, view, false);
    CHECK(mac);
    CHECK(!attach(bridge, view, false));
    ab_macos_focus(mac, true);
    nodes[1].state = AB_DISABLED;
    CHECK(ab_replace(bridge, nodes, 2, 1, button) == AB_OK);
    nodes[1].state = AB_HIDDEN;
    CHECK(ab_replace(bridge, nodes, 2, 1, 1) == AB_OK);
    CHECK(ab_destroy(bridge) == AB_OK);
    CHECK(ab_macos_detach(mac) == AB_OK);
    libcocoa_window_close(window);
    libcocoa_release(window);
    if (canvas) libcocoa_release(view);
}

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(libcocoa_application_initialize());
    verify_attachment(false);
    verify_attachment(true);
    libcocoa_pool_drain(pool);
}
