#include <uisurface/macos.h>
#include <libcocoa/windows.h>
#include <stdio.h>
#include <stdlib.h>

#define CHECK(x) do { if (!(x)) { fprintf(stderr, "line %d: %s\n", __LINE__, #x); exit(1); } } while (0)

static void geometry(void *context, uisurface *surface, uisurface_result result)
{
    (void)surface;
    CHECK(result == UISURFACE_OK);
    ++*(unsigned *)context;
}

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(libcocoa_application_initialize());
    libcocoa_ref window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 60, 60, "Surface test");
    CHECK(window);
    uisurface *surface = uisurface_create();
    CHECK(surface);
    unsigned changes = 0;
    const uisurface_macos_options options = {0x222222, geometry, &changes};
    CHECK(uisurface_macos_attach(surface, libcocoa_window_content(window), &options) == UISURFACE_OK);
    CHECK(changes == 1);
    CHECK(uisurface_get_metrics(surface).width == 60);
    CHECK(uisurface_macos_attach(surface, libcocoa_window_content(window), &options) == UISURFACE_BUSY);
    const uisurface_metrics old = uisurface_get_metrics(surface);
    libcocoa_window_size(window, 80, 70);
    CHECK(changes > 1 && uisurface_get_metrics(surface).width == 80);
    CHECK(uisurface_update(surface, old.generation, NULL, NULL, 0, 0) == UISURFACE_STALE);
    uisurface_detach(surface);
    uisurface_macos_stats stats;
    CHECK(!uisurface_macos_get_stats(surface, &stats));
    CHECK(uisurface_macos_attach(surface, libcocoa_window_content(window), &options) == UISURFACE_OK);
    CHECK(uisurface_macos_get_stats(surface, &stats) && !stats.presentations);
    uisurface_destroy(surface);
    libcocoa_window_close(window);
    libcocoa_release(window);
    libcocoa_pool_drain(pool);
}
