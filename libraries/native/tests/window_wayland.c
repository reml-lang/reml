#define _POSIX_C_SOURCE 200809L
#include <pthread.h>
#include <sys/eventfd.h>
#include <unistd.h>
#include <time.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
#include <wayland-client.h>
#include <windowhost/wayland.h>
#include <windowhost/input.h>
#include <uisurface/wayland.h>
#include <gamehost.h>
#define CHECK(x) do { if (!(x)) { fprintf(stderr,"%d: %s\n",__LINE__,#x); exit(1); } } while (0)

static void *worker(void *data)
{
    (void)data;
    CHECK(wh_wayland_dispatch(0) == WH_WRONG_THREAD);
    const struct timespec delay = {.tv_nsec = 25000000};
    nanosleep(&delay,NULL);
    CHECK(wh_wayland_wake() == WH_OK);
    return NULL;
}
static void frame_done(void *data)
{
    CHECK(!*(bool *)data);
    *(bool *)data = true;
}
static void cancelled_frame(void *data)
{
    (void)data;
    fprintf(stderr,"取り消した表示通知が届きました\n");
    exit(1);
}
static void schedule_frame(struct wl_surface *surface, bool *ready)
{
    CHECK(!gh_wayland_request(NULL,frame_done,ready));
    CHECK(!gh_wayland_request(surface,NULL,ready));
    gh_frame *cancel = gh_wayland_request(surface,cancelled_frame,NULL);
    CHECK(cancel);
    gh_wayland_cancel(cancel);
    CHECK(gh_wayland_request(surface,frame_done,ready));
}

#ifdef REML_TEST_RESKIA
#include <draw/draw.h>
static void score(uint8_t *bytes, wh_metrics m, size_t stride)
{
    tl_engine *fonts = tl_engine_create(NULL, 16);
    const char label[] = "得点 42";
    tl_line *line = tl_line_create(fonts, label, sizeof(label)-1);
    dr_context *draw = dr_create(fonts);
    CHECK(fonts && line && draw);
    CHECK(dr_begin(draw, bytes, m.pixel_width, m.pixel_height, stride, 0, 0, m.scale));
    const dr_command cmd = {.op=DR_TEXT, .args={8,38}, .color=0xffffffff, .resource=line, .fonts=draw};
    CHECK(dr_execute(draw, &cmd, 1));
    dr_end(draw);
    size_t ink = 0;
    for (size_t p=1; p < stride*m.pixel_height; p+=4) ink += bytes[p] != 0;
    CHECK(ink);
    printf("Wayland Reskia 得点の画素 %zu\n", ink);
    dr_destroy(draw);
    tl_line_destroy(line);
    tl_engine_destroy(fonts);
}
#endif

static void cpu(wh_window *window, struct wl_surface *native)
{
    uisurface *surface = uisurface_create();
    CHECK(surface && uisurface_wayland_attach(surface,wh_wayland_shm(),native)==UISURFACE_OK);
    for (unsigned i=0; i<2; ++i) {
        wh_metrics m;
        CHECK(wh_window_get_metrics(window,&m)==WH_OK && m.pixel_width>=80 && m.pixel_height>=40);
        CHECK(uisurface_resize(surface,m.width,m.height,m.scale)==UISURFACE_OK);
        uisurface_metrics geometry = uisurface_get_metrics(surface);
        CHECK(geometry.pixel_width == m.pixel_width && geometry.pixel_height == m.pixel_height);
        size_t stride = m.pixel_width*4u, size = stride*m.pixel_height;
        uint8_t *bytes = malloc(size);
        CHECK(bytes);
        unsigned start = i ? 40 : 8;
        for (unsigned y=0;y<m.pixel_height;++y) {
            for (unsigned x=0;x<m.pixel_width;++x) {
                uint8_t *pixel = bytes + y*stride + x*4;
                bool red = x>=start && x<start+16 && y>=8 && y<24;
                pixel[0]=red?255:0;
                pixel[1]=0;
                pixel[2]=red?0:255;
                pixel[3]=255;
            }
        }
#ifdef REML_TEST_RESKIA
        score(bytes, m, stride);
#endif
        CHECK(uisurface_update(surface,geometry.generation,NULL,bytes,stride,size)==UISURFACE_OK);
        free(bytes);
        bool ready=false;
        schedule_frame(native,&ready);
        CHECK(uisurface_wayland_present(surface)==UISURFACE_OK);
        for (int n=0;n<40 && !ready;n++) CHECK(wh_wayland_dispatch(100)==WH_OK);
        CHECK(ready);
        printf("Wayland CPU %ux%u %.1fx x=%u\n",m.pixel_width,m.pixel_height,m.scale,start);
    }
    const char *expected = getenv("REML_TEST_SCALE");
    if (expected) CHECK(uisurface_get_metrics(surface).scale == strtod(expected,NULL));
    uisurface_destroy(surface);
}
static void close_notice(wh_window *window, const wh_event *event, void *data)
{
    if (event->kind != WH_CLOSE_REQUESTED) return;
    unsigned *calls = data;
    CHECK(wh_window_resolve_close(window,event->state.pending_close,(*calls)++ ? WH_CLOSE_ACCEPT : WH_CLOSE_CANCEL)==WH_OK);
}
#ifdef REML_TEST_ANGLE
#include <wayland-egl.h>
#include <gpusurface.h>
#include <GLES3/gl3.h>
static void draw_rect(gp_device *device, int x, int height)
{
    PFNGLGETSTRINGPROC get = (PFNGLGETSTRINGPROC)gp_lookup(device,"glGetString");
    PFNGLCLEARCOLORPROC color = (PFNGLCLEARCOLORPROC)gp_lookup(device,"glClearColor");
    PFNGLCLEARPROC clear = (PFNGLCLEARPROC)gp_lookup(device,"glClear");
    PFNGLENABLEPROC enable = (PFNGLENABLEPROC)gp_lookup(device,"glEnable");
    PFNGLDISABLEPROC disable = (PFNGLDISABLEPROC)gp_lookup(device,"glDisable");
    PFNGLSCISSORPROC scissor = (PFNGLSCISSORPROC)gp_lookup(device,"glScissor");
    PFNGLREADPIXELSPROC read = (PFNGLREADPIXELSPROC)gp_lookup(device,"glReadPixels");
    CHECK(get && color && clear && read && enable && disable && scissor);
    const char *renderer = (const char *)get(GL_RENDERER);
    CHECK(renderer && strstr(renderer,"ANGLE") && strstr(renderer,"Vulkan"));
    printf("%s\n",renderer);
    color(0,0,1,1);
    clear(GL_COLOR_BUFFER_BIT);
    enable(GL_SCISSOR_TEST);
    scissor(x,height-24,16,16);
    color(1,0,0,1);
    clear(GL_COLOR_BUFFER_BIT);
    disable(GL_SCISSOR_TEST);
    uint8_t fg[4]={0}, bg[4]={0}, flipped[4]={0};
    read(x+8,height-17,1,1,GL_RGBA,GL_UNSIGNED_BYTE,fg);
    read(x==8 ? 48 : 16,height-17,1,1,GL_RGBA,GL_UNSIGNED_BYTE,bg);
    read(x+8,16,1,1,GL_RGBA,GL_UNSIGNED_BYTE,flipped);
    CHECK(!memcmp(fg,(uint8_t[]){255,0,0,255},4));
    CHECK(!memcmp(bg,(uint8_t[]){0,0,255,255},4));
    CHECK(!memcmp(bg,flipped,4));
}

#ifdef REML_TEST_GANESH
#include <draw/ganesh.h>
static void check_ganesh(gp_device *device, gp_surface *target, wh_metrics m)
{
    dr_gpu *gpu = dr_gpu_create(device);
    tl_engine *fonts = tl_engine_create(NULL, 16);
    const char label[] = "得点";
    tl_line *line = tl_line_create(fonts, label, sizeof(label)-1);
    dr_context *draw = dr_create(fonts);
    CHECK(gpu && fonts && line && draw);
    CHECK(dr_gpu_begin(gpu,target,draw,m.pixel_width,m.pixel_height,m.scale)==GP_OK);
    dr_fill(draw,0,0,m.width,m.height,0xff0000ff);
    dr_fill(draw,8,8,16,16,0xffff0000);
    const dr_command text = {.op=DR_TEXT, .args={8,48}, .color=0xffffffff, .resource=line, .fonts=draw};
    CHECK(dr_execute(draw,&text,1));
    /* 交換前の既定フレームバッファから、上下と文字の画素を検証する。 */
    CHECK(dr_gpu_finish(gpu,false)==GP_OK && dr_gpu_drain(gpu,target)==GP_OK);
    PFNGLREADPIXELSPROC read = (PFNGLREADPIXELSPROC)gp_lookup(device,"glReadPixels");
    PFNGLBINDFRAMEBUFFERPROC bind = (PFNGLBINDFRAMEBUFFERPROC)gp_lookup(device,"glBindFramebuffer");
    CHECK(read && bind);
    bind(GL_FRAMEBUFFER,0);
    int at = (int)(16*m.scale);
    uint8_t red[4]={0}, blue[4]={0};
    read(at,m.pixel_height-1-at,1,1,GL_RGBA,GL_UNSIGNED_BYTE,red);
    read(at,at,1,1,GL_RGBA,GL_UNSIGNED_BYTE,blue);
    CHECK(!memcmp(red,(uint8_t[]){255,0,0,255},4));
    CHECK(!memcmp(blue,(uint8_t[]){0,0,255,255},4));
    size_t count = (size_t)m.pixel_width*m.pixel_height;
    uint8_t *pixels = calloc(count,4);
    CHECK(pixels);
    read(0,0,m.pixel_width,m.pixel_height,GL_RGBA,GL_UNSIGNED_BYTE,pixels);
    size_t ink = 0;
    for (size_t p=0; p<count; ++p) ink += pixels[p*4+1]!=0;
    CHECK(ink);
    printf("Wayland Ganesh 得点の画素 %zu\n",ink);
    free(pixels);
    dr_gpu_destroy(gpu,target);
    dr_destroy(draw);
    tl_line_destroy(line);
    tl_engine_destroy(fonts);
}
#endif

static void gpu(wh_window *window, struct wl_surface *surface, const char *path, bool contract)
{
    wh_metrics m;
    CHECK(wh_window_get_metrics(window,&m)==WH_OK);
    int w = contract ? 64 : (int)m.pixel_width, h = contract ? 64 : (int)m.pixel_height;
    struct wl_egl_window *native = wl_egl_window_create(surface,w,h);
    CHECK(native);
    gp_device *device;
    gp_surface *target;
    CHECK(gp_open_wayland(path,NULL,&device)==GP_INVALID && !device);
    CHECK(gp_open_wayland(path,wh_wayland_display(),&device)==GP_OK);
    CHECK(gp_attach(device,native,&target)==GP_OK);
    for (unsigned i=0; i<(contract ? 1u : 3u); ++i) {
        bool ready = false;
        if (!contract) {
            CHECK(wh_window_get_metrics(window,&m)==WH_OK && m.pixel_width>=80 && m.pixel_height>=64);
            if (w!=(int)m.pixel_width || h!=(int)m.pixel_height) {
                w = (int)m.pixel_width;
                h = (int)m.pixel_height;
                wl_egl_window_resize(native,w,h,0,0);
            }
        }
        CHECK(gp_begin(target,0,h)==GP_SUSPENDED);
        gp_result begun = gp_begin(target,w,h);
        if (begun!=GP_OK) fprintf(stderr,"gp_begin %dx%d 結果 %d\n",w,h,begun);
        CHECK(begun==GP_OK);
        if (!contract) {
            CHECK(gp_begin(target,w,h)==GP_BUSY && gp_detach(target)==GP_BUSY);
            int x = i==1 ? 40 : 8;
            draw_rect(device,x,h);
            printf("Wayland Vulkan %dx%d %.1fx x=%d\n",w,h,m.scale,x);
            schedule_frame(surface,&ready);
        }
        CHECK(gp_finish(target,true)==GP_OK);
        if (contract) break;
        for (int n=0;n<40 && !ready;n++) CHECK(wh_wayland_dispatch(100)==WH_OK);
        CHECK(ready);
        if (i==1) {
            CHECK(gp_detach(target)==GP_OK);
            CHECK(gp_attach(device,native,&target)==GP_OK);
        }
    }
    const char *expected = getenv("REML_TEST_SCALE");
    if (!contract && expected) CHECK(m.scale==strtod(expected,NULL));
#ifdef REML_TEST_GANESH
    if (!contract) check_ganesh(device,target,m);
#endif
    CHECK(gp_detach(target)==GP_OK && gp_close(device)==GP_OK);
    wl_egl_window_destroy(native);
}
#endif
static void second_window(wh_context *context, wh_window *first)
{
    wh_window *second;
    unsigned requests = 0;
    const wh_window_options options = {"Reml 2",192,128,NULL,close_notice,&requests};
    CHECK(wh_window_create(context,&options,&second)==WH_OK);
    CHECK(wh_window_set_shown(second,true)==WH_OK);
    for (int n=0;n<40 && !wh_wayland_configured(second);n++)
        CHECK(wh_wayland_dispatch(100)==WH_OK);
    CHECK(wh_wayland_configured(second));
    struct wl_surface *other = wh_wayland_surface(second);
    CHECK(other && other!=wh_wayland_surface(first));
    cpu(second,other);
    wh_metrics saved;
    CHECK(wh_window_get_metrics(second,&saved)==WH_OK && !wh_wayland_fullscreen(second));
    for (int i=0;i<2;++i) {
        bool value = i==0;
        CHECK(wh_wayland_set_fullscreen(second,value)==WH_OK);
        CHECK(wh_wayland_fullscreen(second)!=value);
        for (int n=0;n<40 && wh_wayland_fullscreen(second)!=value;++n)
            CHECK(wh_wayland_dispatch(100)==WH_OK);
        CHECK(wh_wayland_fullscreen(second)==value && !wh_wayland_fullscreen(first));
        CHECK(wh_wayland_surface(second)==other);
        wh_metrics m;
        CHECK(wh_window_get_metrics(second,&m)==WH_OK);
        if (value) CHECK(m.width>saved.width && m.height>saved.height);
        else CHECK(m.width==saved.width && m.height==saved.height);
        cpu(second,other);
    }
    uint64_t cancel, accept;
    CHECK(wh_window_request_close(second,&cancel)==WH_OK);
    CHECK(requests==1 && wh_wayland_surface(second)==other);
    CHECK(wh_window_resolve_close(second,cancel,WH_CLOSE_ACCEPT)==WH_STALE_CLOSE_REQUEST);
    CHECK(wh_window_request_close(second,&accept)==WH_OK);
    CHECK(requests==2 && accept!=cancel && !wh_wayland_surface(second));
    CHECK(wh_window_resolve_close(second,accept,WH_CLOSE_ACCEPT)==WH_STALE_CLOSE_REQUEST);
    CHECK(wh_wayland_set_fullscreen(second,true)==WH_INVALID_STATE);
    CHECK(!wh_wayland_fullscreen(second));
    CHECK(wh_window_destroy(second)==WH_OK);
    CHECK(wl_display_roundtrip(wh_wayland_display())>=0);
    CHECK(wh_wayland_configured(first));
    cpu(first,wh_wayland_surface(first));
}

static void wait_for_external_input(void)
{
    wh_wayland_watch extra[9] = {{-1,false}};
    CHECK(wh_wayland_dispatch_watching(0,NULL,1)==WH_INVALID_ARGUMENT);
    CHECK(wh_wayland_dispatch_watching(0,extra,1)==WH_INVALID_ARGUMENT);
    CHECK(wh_wayland_dispatch_watching(0,extra,SIZE_MAX)==WH_INVALID_ARGUMENT);
    for (int i=0;i<9;i++) {
        extra[i].fd = eventfd(i==8,EFD_NONBLOCK | EFD_CLOEXEC);
        CHECK(extra[i].fd>=0);
        extra[i].readable = true;
    }
    CHECK(wh_wayland_dispatch_watching(100,extra,9)==WH_OK);
    for (int i=0;i<9;i++) CHECK(extra[i].readable==(i==8));
    uint64_t value;
    CHECK(read(extra[8].fd,&value,sizeof(value))==sizeof(value) && value==1);
    CHECK(wh_wayland_dispatch_watching(0,extra,9)==WH_OK);
    for (int i=0;i<9;i++) {
        CHECK(!extra[i].readable);
        CHECK(close(extra[i].fd)==0);
    }
}

int main(int argc, char **argv)
{
    CHECK(wh_wayland_initialize()==WH_OK);
    CHECK(wh_wayland_dispatch(0)==WH_OK);
    CHECK(wh_wayland_dispatch(-2)==WH_INVALID_ARGUMENT);
    CHECK(wl_display_roundtrip(wh_wayland_display())>=0);
    wait_for_external_input();
    pthread_t thread;
    CHECK(pthread_create(&thread,NULL,worker,NULL)==0);
    CHECK(wh_wayland_dispatch(-1)==WH_OK);
    CHECK(pthread_join(thread,NULL)==0);
    wh_context *context;
    wh_window *window;
    unsigned requests=0;
    const wh_window_options options={"Reml",192,128,NULL,close_notice,&requests};
    CHECK(wh_context_create(&context)==WH_OK);
    CHECK(wh_window_create(context,&options,&window)==WH_OK);
    wh_input *input, *duplicate;
    const wh_input_callbacks handlers = {0};
    CHECK(wh_input_create(window,&handlers,NULL,&input)==WH_OK);
    CHECK(wh_input_create(window,&handlers,NULL,&duplicate)==WH_BUSY);
    CHECK(wh_input_set_key_priority(input,true)==WH_OK);
    CHECK(wh_wayland_shutdown()==WH_BUSY);
    CHECK(!wh_wayland_configured(window));
    CHECK(wh_wayland_set_fullscreen(window,true)==WH_INVALID_STATE);
    CHECK(wh_window_set_shown(window,true)==WH_OK);
    for (int n=0;n<40 && !wh_wayland_configured(window);n++) CHECK(wh_wayland_dispatch(100)==WH_OK);
    CHECK(wh_wayland_configured(window));
    struct wl_surface *surface = wh_wayland_surface(window);
    CHECK(surface);
#ifdef REML_TEST_ANGLE
    if (argc == 3) {
        CHECK(!strcmp(argv[1],"--contract") || !strcmp(argv[1],"--vulkan"));
        gpu(window,surface,argv[2],!strcmp(argv[1],"--contract"));
    } else
#endif
    {
        CHECK(argc==1 || (argc==2 && !strcmp(argv[1],"--two")));
        cpu(window,surface);
        if (argc==2) second_window(context,window);
    }
    CHECK(wh_window_request_close(window,NULL)==WH_OK);
    CHECK(wh_wayland_surface(window)==surface);
    wh_input_destroy(input);
    CHECK(wh_window_request_close(window,NULL)==WH_OK);
    CHECK(requests==2 && !wh_wayland_surface(window));
    CHECK(wh_window_destroy(window)==WH_OK && wh_context_destroy(context)==WH_OK);
    CHECK(wh_wayland_shutdown()==WH_OK && wh_wayland_wake()==WH_INVALID_STATE);
    return 0;
}
