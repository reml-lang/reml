#include <uisurface/wayland.h>

#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>
#include <wayland-client.h>
#include <wayland-server.h>

#define CHECK(condition) do { \
    if (!(condition)) { fprintf(stderr, "%d: %s\n", __LINE__, #condition); exit(1); } \
} while (0)

typedef struct {
    struct wl_display *display;
    struct wl_resource *attached, *current;
    uisurface_pixels damage;
    unsigned frames;
} compositor;

static const uint8_t background[4] = {35, 70, 140, 255};
static const uint8_t red[4] = {200, 35, 7, 220};
static const uint8_t gold[4] = {215, 65, 15, 255};
static const uisurface_pixels first_patch = {1, 1, 3, 2};
static const uisurface_pixels second_patch = {0, 0, 2, 2};

static bool within(uisurface_pixels area, uint32_t x, uint32_t y)
{
    return x >= area.x && y >= area.y && x < area.x + area.width && y < area.y + area.height;
}

static void destroy_resource(struct wl_client *client, struct wl_resource *resource)
{
    (void)client;
    wl_resource_destroy(resource);
}

static void attach(struct wl_client *client, struct wl_resource *surface, struct wl_resource *buffer, int32_t x, int32_t y)
{
    (void)client;
    CHECK(x == 0 && y == 0 && buffer);
    compositor *server = wl_resource_get_user_data(surface);
    server->attached = buffer;
}

static void damage(struct wl_client *client, struct wl_resource *surface, int32_t x, int32_t y, int32_t w, int32_t h)
{
    (void)client;
    CHECK(x >= 0 && y >= 0 && w > 0 && h > 0);
    compositor *server = wl_resource_get_user_data(surface);
    server->damage = (uisurface_pixels){(uint32_t)x, (uint32_t)y, (uint32_t)w, (uint32_t)h};
}

static void commit(struct wl_client *client, struct wl_resource *surface)
{
    (void)client;
    compositor *server = wl_resource_get_user_data(surface);
    const unsigned frame = ++server->frames;
    CHECK(frame <= 4);
    const uint32_t width = frame == 4 ? 8 : 5, height = frame == 4 ? 4 : 5;
    const uisurface_pixels expected_damage = frame == 2 ? first_patch : frame == 3 ? second_patch
        : (uisurface_pixels){0, 0, width, height};
    CHECK(server->damage.x == expected_damage.x && server->damage.y == expected_damage.y &&
          server->damage.width == expected_damage.width && server->damage.height == expected_damage.height);
    struct wl_shm_buffer *buffer = wl_shm_buffer_get(server->attached);
    CHECK(buffer && wl_shm_buffer_get_format(buffer) == WL_SHM_FORMAT_ARGB8888);
    CHECK(wl_shm_buffer_get_width(buffer) == (int32_t)width && wl_shm_buffer_get_height(buffer) == (int32_t)height);
    const int32_t stride = wl_shm_buffer_get_stride(buffer);
    CHECK(stride == (int32_t)(width * 4));
    wl_shm_buffer_begin_access(buffer);
    const uint8_t *pixels = wl_shm_buffer_get_data(buffer);
    for (uint32_t y = 0; y < height; ++y) {
        for (uint32_t x = 0; x < width; ++x) {
            const uint8_t *rgba = frame == 3 && within(second_patch, x, y) ? gold
                : (frame == 2 || frame == 3) && within(first_patch, x, y) ? red : background;
            const uint8_t expected[] = {rgba[2], rgba[1], rgba[0], rgba[3]};
            CHECK(memcmp(pixels + y * (size_t)stride + x * 4, expected, sizeof(expected)) == 0);
        }
    }
    wl_shm_buffer_end_access(buffer);
    if (server->current) wl_buffer_send_release(server->current);
    server->current = server->attached;
    server->attached = NULL;
}

static void create_surface(struct wl_client *client, struct wl_resource *compositor_resource, uint32_t id)
{
    struct wl_resource *surface = wl_resource_create(client, &wl_surface_interface,
                                                     wl_resource_get_version(compositor_resource), id);
    CHECK(surface);
    static const struct wl_surface_interface implementation = {
        .destroy = destroy_resource, .attach = attach, .damage_buffer = damage, .commit = commit};
    wl_resource_set_implementation(surface, &implementation, wl_resource_get_user_data(compositor_resource), NULL);
}

static void bind_compositor(struct wl_client *client, void *data, uint32_t version, uint32_t id)
{
    struct wl_resource *resource = wl_resource_create(client, &wl_compositor_interface, (int)version, id);
    CHECK(resource);
    static const struct wl_compositor_interface implementation = {.create_surface = create_surface};
    wl_resource_set_implementation(resource, &implementation, data, NULL);
}

static void *run_server(void *opaque)
{
    compositor *server = opaque;
    wl_display_run(server->display);
    return NULL;
}

static int stop_server(int fd, uint32_t mask, void *opaque)
{
    (void)fd;
    (void)mask;
    wl_display_terminate(opaque);
    return 0;
}

typedef struct { struct wl_compositor *compositor; struct wl_shm *shm; } client_globals;

static void global(void *opaque, struct wl_registry *registry, uint32_t name, const char *interface, uint32_t version)
{
    client_globals *globals = opaque;
    if (!strcmp(interface, wl_compositor_interface.name)) {
        CHECK(version >= 4);
        globals->compositor = wl_registry_bind(registry, name, &wl_compositor_interface, 4);
    } else if (!strcmp(interface, wl_shm_interface.name)) {
        globals->shm = wl_registry_bind(registry, name, &wl_shm_interface, 1);
    }
}

static void remove_global(void *opaque, struct wl_registry *registry, uint32_t name)
{
    (void)opaque;
    (void)registry;
    (void)name;
}

static void paint(uisurface *surface, const uisurface_rect *rect, const uint8_t *rgba)
{
    const uisurface_metrics metrics = uisurface_get_metrics(surface);
    uisurface_pixels pixels = {0, 0, metrics.pixel_width, metrics.pixel_height};
    if (rect) CHECK(uisurface_project(surface, *rect, &pixels) == UISURFACE_OK);
    uint8_t tile[8 * 5 * 4];
    const size_t stride = pixels.width * 4, size = stride * pixels.height;
    CHECK(size <= sizeof(tile));
    for (size_t i = 0; i < size; i += 4) memcpy(tile + i, rgba, 4);
    CHECK(uisurface_update(surface, metrics.generation, rect, tile, stride, size) == UISURFACE_OK);
}

int main(void)
{
    compositor server = {.display = wl_display_create()};
    CHECK(server.display && wl_display_init_shm(server.display) == 0);
    CHECK(wl_global_create(server.display, &wl_compositor_interface, 4, &server, bind_compositor));
    int sockets[2], stop[2];
    CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, sockets) == 0 && pipe(stop) == 0);
    CHECK(wl_client_create(server.display, sockets[0]));
    struct wl_event_source *stop_source = wl_event_loop_add_fd(wl_display_get_event_loop(server.display), stop[0],
        WL_EVENT_READABLE, stop_server, server.display);
    CHECK(stop_source);
    pthread_t thread;
    CHECK(!pthread_create(&thread, NULL, run_server, &server));

    struct wl_display *client = wl_display_connect_to_fd(sockets[1]);
    CHECK(client);
    struct wl_registry *registry = wl_display_get_registry(client);
    client_globals globals = {0};
    static const struct wl_registry_listener listener = {global, remove_global};
    CHECK(wl_registry_add_listener(registry, &listener, &globals) == 0);
    CHECK(wl_display_roundtrip(client) >= 0 && globals.shm && globals.compositor);
    struct wl_surface *window = wl_compositor_create_surface(globals.compositor);
    uisurface *surface = uisurface_create();
    CHECK(window && surface && uisurface_wayland_attach(surface, globals.shm, window) == UISURFACE_OK);
    CHECK(uisurface_wayland_present(surface) == UISURFACE_STALE);

    CHECK(uisurface_resize(surface, 4, 4, 1.25) == UISURFACE_OK);
    paint(surface, NULL, background);
    CHECK(uisurface_wayland_present(surface) == UISURFACE_OK);
    const uisurface_rect red_rect = {1, 1, 2, 1}, gold_rect = {0, 0, 1, 1};
    paint(surface, &red_rect, red);
    CHECK(uisurface_wayland_present(surface) == UISURFACE_OK);
    paint(surface, &gold_rect, gold);
    CHECK(uisurface_wayland_present(surface) == UISURFACE_BUSY);
    CHECK(wl_display_roundtrip(client) >= 0);
    CHECK(uisurface_wayland_present(surface) == UISURFACE_OK);
    CHECK(wl_display_roundtrip(client) >= 0);

    CHECK(uisurface_resize(surface, 8, 4, 1) == UISURFACE_OK);
    paint(surface, NULL, background);
    CHECK(uisurface_wayland_present(surface) == UISURFACE_OK);
    CHECK(uisurface_wayland_present(surface) == UISURFACE_OK);
    CHECK(wl_display_roundtrip(client) >= 0);
    uisurface_destroy(surface);
    wl_surface_destroy(window);
    wl_registry_destroy(registry);
    wl_compositor_destroy(globals.compositor);
    wl_shm_destroy(globals.shm);
    wl_display_disconnect(client);
    CHECK(write(stop[1], "x", 1) == 1);
    CHECK(!pthread_join(thread, NULL) && server.frames == 4);
    wl_event_source_remove(stop_source);
    close(stop[0]);
    close(stop[1]);
    wl_display_destroy_clients(server.display);
    wl_display_destroy(server.display);
    return 0;
}
