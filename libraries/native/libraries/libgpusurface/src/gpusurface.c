#include "gpusurface.h"
#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <EGL/eglext_angle.h>
#include <GLES3/gl3.h>
#include <stdlib.h>
#ifdef _WIN32
#include <windows.h>
#include <string.h>
static HMODULE load_egl(const char *path)
{
    int n = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, path, -1, NULL, 0);
    if (n <= 0) return NULL;
    WCHAR *wide = calloc((size_t)n, sizeof(*wide));
    if (!wide) return NULL;
    HMODULE module = NULL;
    if (MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, path, -1, wide, n) == n)
        module = LoadLibraryExW(wide, NULL, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS);
    free(wide);
    return module;
}
#define LOAD_LIBRARY(path) load_egl(path)
#define LOAD(name, upper) do { \
    FARPROC symbol = GetProcAddress((HMODULE)d->library, "egl" #name); \
    _Static_assert(sizeof(symbol) == sizeof(PFNEGL##upper##PROC), "EGL ABI"); \
    if (!symbol) goto unavailable; \
    memcpy(&d->name, &symbol, sizeof(symbol)); \
} while (0);
#define UNLOAD(handle) FreeLibrary((HMODULE)handle)
#else
#include <dlfcn.h>
#define LOAD_LIBRARY(path) dlopen(path, RTLD_NOW | RTLD_LOCAL)
#define LOAD(name, upper) \
    d->name = (PFNEGL##upper##PROC)dlsym(d->library, "egl" #name); \
    if (!d->name) goto unavailable;
#define UNLOAD(handle) dlclose(handle)
#endif

#define EGL_API(X) \
    X(GetProcAddress, GETPROCADDRESS) X(GetError, GETERROR) \
    X(Initialize, INITIALIZE) X(BindAPI, BINDAPI) X(ChooseConfig, CHOOSECONFIG) \
    X(CreateContext, CREATECONTEXT) X(CreateWindowSurface, CREATEWINDOWSURFACE) \
    X(MakeCurrent, MAKECURRENT) X(QuerySurface, QUERYSURFACE) X(SwapBuffers, SWAPBUFFERS) \
    X(DestroySurface, DESTROYSURFACE) X(DestroyContext, DESTROYCONTEXT) X(Terminate, TERMINATE)

struct gp_device {
    void *library;
    EGLDisplay display;
    EGLConfig config;
    EGLContext context;
    unsigned attached;
    gp_surface *current, *drawing;
    bool lost;
#define DECLARE(name, upper) PFNEGL##upper##PROC name;
    EGL_API(DECLARE)
#undef DECLARE
};

struct gp_surface {
    gp_device *device;
    EGLSurface drawable;
    EGLint width, height;
};

static gp_result failure(gp_device *d)
{
    if (d->GetError() == EGL_CONTEXT_LOST) d->lost = true;
    return d->lost ? GP_LOST : GP_FAILED;
}

gp_proc gp_lookup(void *device, const char *name)
{
    gp_device *d = device;
    return d && name && !d->lost ? d->GetProcAddress(name) : NULL;
}

static gp_result open_display(const char *egl_path, void *native, gp_device **out)
{
    if (!out) return GP_INVALID;
    *out = NULL;
    if (!egl_path || !*egl_path) return GP_INVALID;
    gp_device *d = calloc(1, sizeof(*d));
    if (!d) return GP_FAILED;
    d->library = LOAD_LIBRARY(egl_path);
    if (!d->library) goto unavailable;
    EGL_API(LOAD)
#undef LOAD
    PFNEGLGETPLATFORMDISPLAYEXTPROC get_platform =
        (PFNEGLGETPLATFORMDISPLAYEXTPROC)gp_lookup(d, "eglGetPlatformDisplayEXT");
    if (!get_platform) goto unavailable;
    const EGLint platform[] = {EGL_PLATFORM_ANGLE_TYPE_ANGLE,
#if defined(__APPLE__)
        EGL_PLATFORM_ANGLE_TYPE_METAL_ANGLE,
#elif defined(_WIN32)
        EGL_PLATFORM_ANGLE_TYPE_D3D11_ANGLE,
#else
        EGL_PLATFORM_ANGLE_TYPE_VULKAN_ANGLE,
        native ? EGL_PLATFORM_ANGLE_NATIVE_PLATFORM_TYPE_ANGLE : EGL_NONE,
        EGL_PLATFORM_WAYLAND_EXT,
#endif
        EGL_NONE};
    EGLDisplay display = get_platform(EGL_PLATFORM_ANGLE_ANGLE, native, platform);
    if (!display || !d->Initialize(display, NULL, NULL)) goto unavailable;
    d->display = display;
    const EGLint config[] = {EGL_SURFACE_TYPE, EGL_WINDOW_BIT,
        EGL_RENDERABLE_TYPE, EGL_OPENGL_ES3_BIT, EGL_RED_SIZE, 8, EGL_GREEN_SIZE, 8,
        EGL_BLUE_SIZE, 8, EGL_ALPHA_SIZE, 8, EGL_SAMPLE_BUFFERS, 0, EGL_NONE};
    const EGLint attributes[] = {EGL_CONTEXT_CLIENT_VERSION, 3, EGL_NONE};
    EGLint count = 0;
    if (!d->BindAPI(EGL_OPENGL_ES_API) ||
        !d->ChooseConfig(display, config, &d->config, 1, &count) || count != 1) goto unavailable;
    d->context = d->CreateContext(display, d->config, EGL_NO_CONTEXT, attributes);
    if (!d->context) goto unavailable;
    *out = d;
    return GP_OK;
unavailable:
    gp_close(d);
    return GP_UNAVAILABLE;
}

gp_result gp_open(const char *path, gp_device **out)
{
    return open_display(path, (void *)EGL_DEFAULT_DISPLAY, out);
}
#ifdef __linux__
gp_result gp_open_wayland(const char *path, struct wl_display *display, gp_device **out)
{
    if (!display) {
        if (out) *out = NULL;
        return GP_INVALID;
    }
    return open_display(path, display, out);
}
#endif

gp_result gp_attach(gp_device *d, void *layer, gp_surface **out)
{
    if (!out) return GP_INVALID;
    *out = NULL;
    if (!d || !layer) return GP_INVALID;
    if (d->lost) return GP_LOST;
    gp_surface *s = calloc(1, sizeof(*s));
    if (!s) return GP_FAILED;
    s->device = d;
    s->drawable = d->CreateWindowSurface(d->display, d->config, (EGLNativeWindowType)layer, NULL);
    if (!s->drawable) {
        free(s);
        return failure(d);
    }
    d->attached++;
    *out = s;
    return GP_OK;
}

static gp_result check_size(gp_surface *s)
{
    gp_device *d = s->device;
    EGLint w, h;
    if (!d->QuerySurface(d->display, s->drawable, EGL_WIDTH, &w) ||
        !d->QuerySurface(d->display, s->drawable, EGL_HEIGHT, &h)) return failure(d);
    return w == s->width && h == s->height ? GP_OK : GP_RESIZED;
}

gp_result gp_bind(gp_surface *s)
{
    if (!s) return GP_INVALID;
    gp_device *d = s->device;
    if (d->lost) return GP_LOST;
    if (d->drawing) return GP_BUSY;
    if (!d->MakeCurrent(d->display, s->drawable, s->drawable, d->context)) return failure(d);
    d->current = s;
    return GP_OK;
}

gp_result gp_begin(gp_surface *s, uint32_t width, uint32_t height)
{
    if (!s || width > INT32_MAX || height > INT32_MAX) return GP_INVALID;
    if (!width || !height) return GP_SUSPENDED;
    gp_result bound = gp_bind(s);
    if (bound != GP_OK) return bound;
    gp_device *d = s->device;
    s->width = (EGLint)width;
    s->height = (EGLint)height;
    gp_result status = check_size(s);
    if (status == GP_RESIZED) {
        /* ANGLE Metal は次の drawable を取得した時点で寸法を更新する。 */
        PFNGLBINDFRAMEBUFFERPROC bind = (PFNGLBINDFRAMEBUFFERPROC)gp_lookup(d, "glBindFramebuffer");
        PFNGLCLEARPROC clear = (PFNGLCLEARPROC)gp_lookup(d, "glClear");
        if (!bind || !clear) return GP_FAILED;
        bind(GL_FRAMEBUFFER, 0);
        clear(GL_COLOR_BUFFER_BIT);
        status = check_size(s);
    }
    if (status == GP_OK) d->drawing = s;
    return status;
}

gp_result gp_finish(gp_surface *s, bool present)
{
    if (!s || s->device->drawing != s) return GP_INVALID;
    gp_device *d = s->device;
    d->drawing = NULL;
    if (!present) return GP_OK;
    gp_result status = check_size(s);
    if (status != GP_OK) return status;
    return d->SwapBuffers(d->display, s->drawable) ? GP_OK : failure(d);
}

gp_result gp_detach(gp_surface *s)
{
    if (!s) return GP_INVALID;
    gp_device *d = s->device;
    if (d->drawing == s) return GP_BUSY;
    gp_result result = GP_OK;
    if (d->current == s) {
        if (!d->MakeCurrent(d->display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT)) result = failure(d);
        d->current = NULL;
    }
    if (!d->DestroySurface(d->display, s->drawable)) result = failure(d);
    d->attached--;
    free(s);
    return result;
}

gp_result gp_close(gp_device *d)
{
    if (!d) return GP_INVALID;
    if (d->attached) return GP_BUSY;
    gp_result result = GP_OK;
    if (d->context && !d->DestroyContext(d->display, d->context)) result = failure(d);
    if (d->display && !d->Terminate(d->display)) result = failure(d);
    if (d->library) UNLOAD(d->library);
    free(d);
    return result;
}
