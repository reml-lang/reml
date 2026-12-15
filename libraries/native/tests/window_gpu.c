#include <windowhost/macos_input.h>
#include <gpusurface_macos.h>
#include <objc/message.h>
#include <objc/runtime.h>
#include <gpusurface.h>
#include <libcocoa/windows.h>
#include <capi/reskia_ffi.h>
#include <draw/draw.h>
#include <uisurface/uisurface.h>
#include <stdlib.h>
#include <GLES3/gl3.h>
#include <stdio.h>
#include <string.h>

#define CHECK(condition) do { if (!(condition)) { \
    fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
    goto cleanup; \
} } while (0)

typedef struct {
    unsigned moves, closed, requested;
} events;

static void record(wh_window *window, const wh_event *event, void *user)
{
    (void)window;
    events *log = user;
    if (event->kind == WH_CLOSED) log->closed++;
    if (event->kind == WH_CLOSE_REQUESTED) log->requested++;
}

static bool move(void *user, wh_command command, bool extend)
{
    if (command != WH_COMMAND_MOVE_RIGHT || extend) return false;
    ((events *)user)->moves++;
    return true;
}

static bool minimize(wh_window *window, bool value)
{
    libcocoa_window_set_minimized(wh_macos_window(window), value);
    for (int i = 0; i < 250; ++i) {
        wh_state state;
        libcocoa_run_loop_step(0.01);
        if (wh_window_get_state(window, &state) == WH_OK && state.minimized == value) return true;
    }
    return false;
}

static bool paint_scene(dr_context *dr, tl_line *line, dr_image *image, int x, int w, int h)
{
    const dr_command scene[] = {
        {DR_FILL, 0xff0000ff, {0, 0, w, h}},
        {DR_FILL, 0xffff0000, {x, 8, 16, 16}},
        {DR_SAVE},
        {DR_TRANSLATE, 0, {64, 8}},
        {DR_CLIP, 0, {0, 0, 8, 12}},
        {DR_FILL, 0x80ff0000, {0, 0, 16, 16}},
        {DR_RESTORE},
        {DR_STROKE, 0xff00ffff, {8, 30, 40, 30, 2}},
        {DR_SAVE},
        {DR_TRANSLATE, 0, {64, 4}},
        {DR_FILL, 0xffff0000, {20, 4, 4, 4}},
        {DR_SAVE},
        {DR_TRANSLATE, 0, {20, 4}},
        {DR_IMAGE, 0, {0, 0}, image},
        {DR_RESTORE},
        {DR_RESTORE},
        {DR_TEXT, 0xffffffff, {8, 56}, line, dr}
    };
    return dr_execute(dr, scene, sizeof(scene) / sizeof(scene[0]));
}

static bool compare(const uisurface_image *cpu, const uint8_t *gpu, int w, int h)
{
    const int points[][2] = {{67,12}, {76,12}, {20,30}, {84,8}, {84,9}};
    const uint8_t colors[][4] = {{128,0,127,255}, {0,0,255,255}, {0,255,255,255},
                                  {0,255,0,255}, {255,255,0,255}};
    for (int i = 0; i < 5; ++i) {
        int x = points[i][0], y = points[i][1];
        const uint8_t *a = cpu->rgba + cpu->stride * y + x * 4;
        const uint8_t *b = gpu + ((h - 1 - y) * w + x) * 4;
        for (int k = 0; k < 4; ++k) {
            if (abs(a[k] - colors[i][k]) > 1 || abs(b[k] - colors[i][k]) > 1) {
                fprintf(stderr, "画素 (%d,%d) 成分%d CPU=%d GPU=%d 期待=%d\n",
                        x, y, k, a[k], b[k], colors[i][k]);
                return false;
            }
        }
    }
    /* 文字の縁の濃度は実装により変わるため、描画された行の上下端を照合する。 */
    unsigned differing = 0, maximum = 0;
    int top[2] = {h,h}, bottom[2] = {-1,-1};
    for (int y = 34; y < 68; ++y) {
        for (int x = 0; x < w; ++x) {
            uint8_t red[] = {cpu->rgba[cpu->stride*y + x*4], gpu[((h-1-y)*w+x)*4]};
            unsigned delta = abs(red[0] - red[1]);
            differing += delta != 0;
            if (maximum < delta) maximum = delta;
            for (int p = 0; p < 2; ++p) if (red[p] > 96) {
                if (top[p] == h) top[p] = y;
                bottom[p] = y;
            }
        }
    }
    printf("文字範囲の赤成分の差 %u画素 最大%u\n", differing, maximum);
    printf("文字の上下端 CPU=%d..%d GPU=%d..%d\n", top[0], bottom[0], top[1], bottom[1]);
    return bottom[0] > top[0] && bottom[1] > top[1] &&
           abs(top[0]-top[1]) <= 1 && abs(bottom[0]-bottom[1]) <= 1;
}

/* 画素の読み戻しはこの試験だけで行う。 */
static bool draw(gp_device *device, reskia_direct_context_t *context, int w, int h, int x)
{
    bool ok = false;
    sk_surface_t surface = 0;
    sk_color_space_t space = 0;
    size_t size = (size_t)w * h * 4;
    uint8_t *pixels = malloc(size);
    uisurface *cpu = uisurface_create();
    tl_engine *fonts = tl_engine_create(NULL, 15);
    const char text[] = "得点 42";
    tl_line *line = fonts ? tl_line_create(fonts, text, strlen(text)) : NULL;
    dr_context *dr = dr_create(fonts);
    const uint8_t icon[] = {0,255,0,255, 255,255,0,255};
    dr_image *image = dr_image_create(icon, sizeof(icon), 1, 2);
    CHECK(pixels && cpu && fonts && line && dr && image);
    CHECK(tl_line_offset(line, tl_line_x(line, 3)) == 3);
    CHECK(uisurface_resize(cpu, w, h, 1) == UISURFACE_OK);
    CHECK(dr_begin(dr, pixels, w, h, w * 4, 0, 0, 1));
    CHECK(paint_scene(dr, line, image, x, w, h));
    dr_end(dr);
    uint64_t generation = uisurface_get_metrics(cpu).generation;
    CHECK(uisurface_update(cpu, generation, NULL, pixels, w * 4, size) == UISURFACE_OK);
    uisurface_image output;
    CHECK(uisurface_get_image(cpu, &output));
    PFNGLGETINTEGERVPROC get = (PFNGLGETINTEGERVPROC)gp_lookup(device, "glGetIntegerv");
    PFNGLBINDFRAMEBUFFERPROC bind = (PFNGLBINDFRAMEBUFFERPROC)gp_lookup(device, "glBindFramebuffer");
    PFNGLREADPIXELSPROC read = (PFNGLREADPIXELSPROC)gp_lookup(device, "glReadPixels");
    PFNGLGETERRORPROC error = (PFNGLGETERRORPROC)gp_lookup(device, "glGetError");
    CHECK(get && bind && read && error);
    bind(GL_FRAMEBUFFER, 0);
    reskia_gpu_gl_framebuffer_t fb = {0, w, h, GL_RGBA8, 0, 0};
    get(GL_SAMPLES, &fb.sample_count);
    get(GL_STENCIL_BITS, &fb.stencil_bits);
    GrDirectContext_resetContext(context, UINT32_MAX);
    space = SkColorSpace_MakeSRGB();
    CHECK(space);
    const reskia_image_info_color_type_t rgba8888 = 4;
    CHECK(Reskia_GaneshSurface_WrapGLFramebuffer(context, &fb, RESKIA_GPU_SURFACE_ORIGIN_BOTTOM_LEFT,
        rgba8888, space, NULL, &surface) == RESKIA_GPU_SURFACE_STATUS_OK && surface);
    reskia_canvas_t *canvas = SkSurface_getCanvas(reskia_surface_borrow_from_handle(surface));
    CHECK(dr_begin_canvas(dr, canvas, 1));
    CHECK(paint_scene(dr, line, image, x, w, h));
    dr_end(dr);
    CHECK(GrDirectContext_flushAndSubmitWithResult(context, true).success);
    bind(GL_FRAMEBUFFER, 0);
    read(0, 0, w, h, GL_RGBA, GL_UNSIGNED_BYTE, pixels);
    CHECK(error() == GL_NO_ERROR && compare(&output, pixels, w, h));
    uint8_t bg[4] = {0}, fg[4] = {0};
    read(16, x == 8 ? 16 : h - 17, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, bg);
    read(x + 8, h - 17, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, fg);
    CHECK(error() == GL_NO_ERROR);
    printf("%dx%d x=%d 背景=(%u,%u,%u,%u) 矩形=(%u,%u,%u,%u)\n",
        w, h, x, bg[0], bg[1], bg[2], bg[3], fg[0], fg[1], fg[2], fg[3]);
    CHECK(memcmp(bg, (uint8_t[]){0, 0, 255, 255}, 4) == 0);
    CHECK(memcmp(fg, (uint8_t[]){255, 0, 0, 255}, 4) == 0);
    ok = true;
cleanup:
    dr_destroy(dr);
    dr_image_destroy(image);
    tl_line_destroy(line);
    tl_engine_destroy(fonts);
    uisurface_destroy(cpu);
    free(pixels);
    if (surface) static_sk_surface_delete(surface);
    if (space) static_sk_color_space_delete(space);
    return ok;
}

static bool run(const char *path)
{
    bool ok = false, active = false;
    wh_context *host = NULL;
    wh_window *window = NULL;
    wh_input *input = NULL;
    gp_metal_view *view = NULL;
    gp_device *device = NULL;
    gp_surface *surface = NULL;
    reskia_direct_context_t *context = NULL;
    events log = {0};
    const wh_window_options options = {"Reml GPU", 192, 128, NULL, record, &log};
    const wh_input_callbacks callbacks = {.command = move};
    CHECK(wh_context_create(&host) == WH_OK);
    CHECK(wh_window_create(host, &options, &window) == WH_OK);
    CHECK(wh_input_create(window, &callbacks, &log, &input) == WH_OK);
    view = gp_metal_attach(wh_macos_content_view(window));
    CHECK(view);
    CHECK(wh_window_set_shown(window, true) == WH_OK);
    CHECK(gp_open("", &device) == GP_INVALID && !device);
    CHECK(gp_open(path, &device) == GP_OK);
    uint64_t cancel = 0, accept = 0;
    for (int frame = 0; frame < 8; ++frame) {
        wh_metrics metrics;
        CHECK(wh_window_get_metrics(window, &metrics) == WH_OK && metrics.scale > 0);
        uint32_t w = frame < 2 ? 192 : 288, h = frame < 2 ? 128 : 224;
        if (frame == 0 || frame == 2) {
            CHECK(wh_window_set_content_size(window, w / metrics.scale, h / metrics.scale) == WH_OK);
            CHECK(wh_window_get_metrics(window, &metrics) == WH_OK);
        }
        CHECK(metrics.pixel_width == w && metrics.pixel_height == h);
        /* 画面が1台でも、窓の論理寸法を維持したまま描画先の倍率変更を試す。 */
        double scale = metrics.scale;
        if (frame == 4) {
            scale = metrics.scale == 1 ? 2 : 1;
            w = (uint32_t)(metrics.width * scale);
            h = (uint32_t)(metrics.height * scale);
        }
        printf("画面倍率 %.2f 描画倍率 %.2f\n", metrics.scale, scale);
        void *layer = gp_metal_layer(view, scale, w, h);
        CHECK(layer);
        if (frame == 6) {
            /* 窓と入力を維持したまま描画資源を一式再作成する。 */
            Reskia_DirectContext_Release(context);
            context = NULL;
            gp_result detached = gp_detach(surface);
            surface = NULL;
            CHECK(detached == GP_OK);
            gp_result closed = gp_close(device);
            device = NULL;
            CHECK(closed == GP_OK);
            CHECK(gp_open(path, &device) == GP_OK);
        }
        if (!surface) {
            CHECK(gp_attach(device, layer, &surface) == GP_OK);
            CHECK(gp_close(device) == GP_BUSY);
        }
        if (frame == 1) {
            ((BOOL (*)(void *, SEL, SEL, id))objc_msgSend)(wh_macos_input_view(input),
                sel_registerName("tryToPerform:with:"), sel_registerName("moveRight:"), nil);
            CHECK(log.moves == 1);
        }
        if (frame == 3) {
            CHECK(minimize(window, true));
            CHECK(gp_begin(surface, 0, 0) == GP_SUSPENDED);
            CHECK(minimize(window, false));
            CHECK(wh_window_request_close(window, &cancel) == WH_OK && cancel);
            CHECK(wh_window_resolve_close(window, cancel, WH_CLOSE_CANCEL) == WH_OK);
        }
        CHECK(gp_begin(surface, w, h) == GP_OK);
        active = true;
        CHECK(gp_begin(surface, w, h) == GP_BUSY && gp_detach(surface) == GP_BUSY);
        if (!context) {
            PFNGLGETSTRINGPROC get = (PFNGLGETSTRINGPROC)gp_lookup(device, "glGetString");
            CHECK(get);
            const char *renderer = (const char *)get(GL_RENDERER);
            CHECK(renderer && strstr(renderer, "ANGLE") && strstr(renderer, "Metal"));
            printf("GL_RENDERER=%s\n", renderer);
            context = Reskia_GaneshContext_MakeGLES(gp_lookup, device);
            CHECK(context);
        }
        CHECK(draw(device, context, w, h, 8 + (int)log.moves * 32));
        gp_result result = gp_finish(surface, true);
        active = false;
        CHECK(result == GP_OK && gp_finish(surface, true) == GP_INVALID);
    }
    CHECK(gp_begin(surface, 288, 224) == GP_OK);
    active = true;
    CHECK(wh_window_request_close(window, &accept) == WH_OK && accept && accept != cancel);
    CHECK(wh_window_resolve_close(window, cancel, WH_CLOSE_ACCEPT) == WH_STALE_CLOSE_REQUEST);
    CHECK(gp_finish(surface, false) == GP_OK);
    active = false;
    CHECK(gp_finish(surface, true) == GP_INVALID);
    ok = true;
cleanup:
    if (active) gp_finish(surface, false);
    if (context) Reskia_DirectContext_Release(context);
    if (surface && gp_detach(surface) != GP_OK) ok = false;
    if (device && gp_close(device) != GP_OK) ok = false;
    if (view) gp_metal_release(view);
    wh_input_destroy(input);
    if (ok && (wh_window_resolve_close(window, accept, WH_CLOSE_ACCEPT) != WH_OK ||
               log.closed != 1 || log.requested != 2)) ok = false;
    if (window && wh_window_destroy(window) != WH_OK) ok = false;
    if (host && wh_context_destroy(host) != WH_OK) ok = false;
    printf("操作=%u 閉鎖要求=%u 閉鎖=%u\n", log.moves, log.requested, log.closed);
    return ok;
}

int main(int argc, char **argv)
{
    libcocoa_ref pool = libcocoa_pool_create();
    bool ok = argc == 2 && libcocoa_application_initialize() && run(argv[1]);
    libcocoa_release(pool);
    return ok ? 0 : 1;
}
