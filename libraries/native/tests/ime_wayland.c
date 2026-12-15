/* 固定版の模擬コンポジターを共有し、文書側だけ Rust のクライアントに替える。 */
#define main ime_bridge_original_test
#include "../libraries/libimebridge/tests/test_wayland.c"
#undef main

typedef struct {
    struct wl_registry *registry;
    uint32_t name, version;
    struct wl_seat *seat;
    struct wl_surface *surface;
} connection;

typedef struct {
    compositor server;
    struct wl_display *display, *client;
    globals found;
    connection objects;
} fixture;

void *reml_text_start(connection *out)
{
    fixture *f = calloc(1, sizeof(*f));
    CHECK(f && (f->display = wl_display_create()));
    CHECK(wl_global_create(f->display, &wl_compositor_interface, 1, &f->server, bind_compositor));
    CHECK(wl_global_create(f->display, &wl_seat_interface, 1, NULL, bind_seat));
    CHECK(wl_global_create(f->display, &zwp_text_input_manager_v3_interface, 1, &f->server, bind_manager));
    int sockets[2];
    CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, sockets) == 0);
    CHECK(wl_client_create(f->display, sockets[0]));
    f->client = wl_display_connect_to_fd(sockets[1]);
    CHECK(f->client);
    struct wl_registry *registry = wl_display_get_registry(f->client);
    static const struct wl_registry_listener listener = {.global = handle_global};
    CHECK(registry && wl_registry_add_listener(registry, &listener, &f->found) == 0);
    exchange(f->display, f->client);
    CHECK(f->found.compositor && f->found.seat && f->found.manager_version == 1);
    f->objects = (connection){registry, f->found.manager_name, f->found.manager_version,
        f->found.seat, wl_compositor_create_surface(f->found.compositor)};
    CHECK(f->objects.surface);
    *out = f->objects;
    return f;
}

int reml_text_step(fixture *f, unsigned step)
{
    compositor *server = &f->server;
    switch (step) {
    case 0:
        exchange(f->display, f->client);
        break;
    case 1:
        zwp_text_input_v3_send_preedit_string(server->input, "にほん", 9, 9);
        break;
    case 2:
        zwp_text_input_v3_send_delete_surrounding_text(server->input, 3, 0);
        zwp_text_input_v3_send_commit_string(server->input, "日");
        break;
    case 3:
        /* Undo で再開したセッションには、直前の番号の確定を適用しない。 */
        zwp_text_input_v3_send_commit_string(server->input, "旧");
        break;
    default: CHECK(false);
    }
    if (step) {
        zwp_text_input_v3_send_done(server->input, server->serial);
        exchange(f->display, f->client);
    }
    exchange(f->display, f->client);
    fprintf(stderr, "IME %u 有効化 %u 解除 %u キャレット %d,%d %dx%d 周辺 %s\n",
        step, server->enables, server->disables, server->x, server->y,
        server->width, server->height, server->surrounding);
    CHECK(server->enables == (step == 3 ? 2u : 1u));
    CHECK(server->disables == (step == 3 ? 1u : 0u));
    CHECK(server->width >= 1 && server->height == 20);
    CHECK(server->y == 24);
    CHECK(!strcmp(server->surrounding, step == 2 ? "A日B" : "A漢B"));
    CHECK(server->cursor == 4 && server->anchor == 4);
    return server->x;
}

void reml_text_finish(fixture *f)
{
    wl_surface_destroy(f->objects.surface);
    wl_seat_destroy(f->objects.seat);
    wl_compositor_destroy(f->found.compositor);
    wl_registry_destroy(f->objects.registry);
    exchange(f->display, f->client);
    wl_display_disconnect(f->client);
    wl_display_destroy_clients(f->display);
    wl_display_destroy(f->display);
    free(f);
}
