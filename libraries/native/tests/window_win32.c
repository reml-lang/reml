/* ホストの同じ HWND に入力と CPU または EGL の片方を接続する。 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <windowhost/win32.h>
#include <windowhost/input.h>
#include <uisurface/win32.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifdef REML_TEST_ANGLE
#include <gpusurface.h>
#include <GLES3/gl3.h>
#endif
#define CHECK(x) do { if (!(x)) { fprintf(stderr, "%d: %s\n", __LINE__, #x); exit(1); } } while (0)

void check_win32_ime(HWND hwnd);

#ifdef REML_TEST_ACCESSKIT
#include <accessibilitybridge/win32.h>

static bool press(void *data, ab_id target, ab_action action)
{
    if (target != 2 || action != AB_PRESS) return false;
    ++*(unsigned *)data;
    return true;
}
#endif

static bool move(void *context, const wh_key *key)
{
    if (key->native_code != VK_RIGHT || key->repeat) return false;
    *(unsigned *)context += 32;
    return true;
}

static void cpu_frame(uisurface *cpu, HWND hwnd, wh_metrics m, unsigned x)
{
    const uisurface_metrics metrics = uisurface_get_metrics(cpu);
    CHECK(metrics.pixel_width == m.pixel_width && metrics.pixel_height == m.pixel_height);
    const size_t stride = (size_t)m.pixel_width * 4;
    const size_t length = stride * m.pixel_height;
    uint8_t *bytes = malloc(length);
    CHECK(bytes);
    for (unsigned y = 0; y < m.pixel_height; ++y) {
        for (unsigned i = 0; i < m.pixel_width; ++i) {
            uint8_t *p = bytes + y * stride + i * 4;
            bool red = i >= x && i < x + 16 && y >= 8 && y < 24;
            p[0] = red ? 255 : 0;
            p[1] = 0;
            p[2] = red ? 0 : 255;
            p[3] = 255;
        }
    }
    CHECK(uisurface_update(cpu, metrics.generation, NULL, bytes, stride, length) == UISURFACE_OK);
    free(bytes);
    UpdateWindow(hwnd);
    HDC dc = GetDC(hwnd);
    HDC copy = CreateCompatibleDC(dc);
    HBITMAP bitmap = CreateCompatibleBitmap(dc, (int)m.pixel_width, (int)m.pixel_height);
    CHECK(dc && copy && bitmap);
    HGDIOBJ old = SelectObject(copy, bitmap);
    SendMessageW(hwnd, WM_PRINTCLIENT, (WPARAM)copy, PRF_CLIENT);
    CHECK(GetPixel(copy, x+8, 16) == RGB(255,0,0) && GetPixel(copy, 2, 2) == RGB(0,0,255));
    SelectObject(copy, old);
    DeleteObject(bitmap);
    DeleteDC(copy);
    ReleaseDC(hwnd, dc);
}

#ifdef REML_TEST_ANGLE
static void gpu_frame(gp_device *device, gp_surface *target, wh_metrics m, unsigned x)
{
    CHECK(gp_begin(target, m.pixel_width, m.pixel_height) == GP_OK);
    PFNGLCLEARCOLORPROC color = (PFNGLCLEARCOLORPROC)gp_lookup(device,"glClearColor");
    PFNGLCLEARPROC clear = (PFNGLCLEARPROC)gp_lookup(device,"glClear");
    PFNGLENABLEPROC enable = (PFNGLENABLEPROC)gp_lookup(device,"glEnable");
    PFNGLDISABLEPROC disable = (PFNGLDISABLEPROC)gp_lookup(device,"glDisable");
    PFNGLSCISSORPROC scissor = (PFNGLSCISSORPROC)gp_lookup(device,"glScissor");
    PFNGLREADPIXELSPROC read = (PFNGLREADPIXELSPROC)gp_lookup(device,"glReadPixels");
    PFNGLGETSTRINGPROC get = (PFNGLGETSTRINGPROC)gp_lookup(device,"glGetString");
    CHECK(color && clear && enable && disable && scissor && read && get);
    const char *renderer = (const char *)get(GL_RENDERER);
    CHECK(renderer && strstr(renderer,"Direct3D11"));
    printf("%s\n",renderer);
    color(0,0,1,1);
    clear(GL_COLOR_BUFFER_BIT);
    enable(GL_SCISSOR_TEST);
    scissor(x, m.pixel_height-24, 16,16);
    color(1,0,0,1);
    clear(GL_COLOR_BUFFER_BIT);
    disable(GL_SCISSOR_TEST);
    uint8_t fg[4] = {0}, bg[4] = {0};
    read(x+8,m.pixel_height-17,1,1,GL_RGBA,GL_UNSIGNED_BYTE,fg);
    read(2,2,1,1,GL_RGBA,GL_UNSIGNED_BYTE,bg);
    CHECK(fg[0]==255 && fg[2]==0 && bg[0]==0 && bg[2]==255);
    CHECK(gp_finish(target,true)==GP_OK);
}
#endif

int main(int argc, char **argv)
{
    CHECK(SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2));
    CHECK(wh_win32_initialize() == WH_OK);
    wh_context *host;
    wh_window *window;
    const wh_window_options options = {"Reml",192,128,NULL,NULL,NULL};
    CHECK(wh_context_create(&host) == WH_OK);
    CHECK(wh_window_create(host,&options,&window) == WH_OK);
    CHECK(wh_window_set_shown(window,true) == WH_OK);
    HWND hwnd = wh_win32_window(window);
    wh_input *input;
    const wh_input_callbacks callbacks = {.key=move};
    unsigned x = 8;
    CHECK(wh_input_create(window,&callbacks,&x,&input)==WH_OK);
    CHECK(wh_input_set_key_priority(input,true)==WH_OK);
    uisurface *cpu = NULL;
#ifdef REML_TEST_ANGLE
    gp_device *device = NULL;
    gp_surface *target = NULL;
    if (argc == 2) {
        CHECK(gp_open(argv[1],&device)==GP_OK);
        CHECK(gp_attach(device,hwnd,&target)==GP_OK);
    } else
#else
    (void)argv;
#endif
    {
        CHECK(argc == 1);
        cpu = uisurface_create();
        CHECK(cpu && uisurface_win32_attach(cpu,hwnd,NULL)==UISURFACE_OK);
    }
#ifdef REML_TEST_ACCESSKIT
    unsigned count = 0;
    ab_bridge *bridge = ab_create(press, &count);
    ab_node nodes[] = {
        {1, 0, "Reml", AB_GROUP, {0, 0, 192, 128}, 0, 0},
        {2, 1, "Add", AB_BUTTON, {8, 8, 16, 16}, 0, AB_PRESS}
    };
    CHECK(bridge && ab_replace(bridge, nodes, 2, 1, 2) == AB_OK);
    ab_win32 *adapter = ab_win32_attach(bridge, hwnd);
    CHECK(adapter && !ab_win32_attach(bridge, hwnd));
#endif
    check_win32_ime(hwnd);
    CHECK(x == 8);
    for (unsigned frame = 0; frame < 2; ++frame) {
        if (frame) {
            SendMessageW(hwnd,WM_KEYDOWN,VK_RIGHT,1);
            CHECK(x==40);
            CHECK(wh_window_set_content_size(window,288,224)==WH_OK);
        }
        wh_metrics metrics;
        CHECK(wh_window_get_metrics(window,&metrics)==WH_OK);
        CHECK(metrics.pixel_width >= 192 && metrics.pixel_height >= 128);
#ifdef REML_TEST_ACCESSKIT
        nodes[0].bounds = (ab_rect){0, 0, metrics.width, metrics.height};
        nodes[1].bounds.x = x / metrics.scale;
        nodes[1].bounds.y = 8 / metrics.scale;
        nodes[1].bounds.width = nodes[1].bounds.height = 16 / metrics.scale;
        nodes[1].state = frame ? AB_DISABLED : 0;
        CHECK(ab_replace(bridge, nodes, 2, 1, 2) == AB_OK);
        CHECK(ab_request(bridge, 2, AB_PRESS) == (frame ? AB_REJECTED : AB_OK));
        CHECK(count == 1);
#endif
        if (cpu) cpu_frame(cpu,hwnd,metrics,x);
#ifdef REML_TEST_ANGLE
        else gpu_frame(device,target,metrics,x);
#endif
    }
#ifdef REML_TEST_ACCESSKIT
    CHECK(ab_win32_detach(adapter) == AB_OK && ab_destroy(bridge) == AB_OK);
#endif
    if (cpu) uisurface_destroy(cpu);
#ifdef REML_TEST_ANGLE
    else { CHECK(gp_detach(target)==GP_OK); CHECK(gp_close(device)==GP_OK); }
#endif
    wh_input_destroy(input);
    CHECK(wh_window_destroy(window)==WH_OK);
    CHECK(wh_context_destroy(host)==WH_OK);
    return 0;
}
