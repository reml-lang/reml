#include "egl_test.h"
#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <EGL/eglext_angle.h>
#include <stdlib.h>
#include <string.h>

/* 各資源を一つずつ追跡し、二重解放と解放順の違反も検出する。 */
static enum stage failure;
static unsigned displays, contexts, surfaces, current, presented;

void fail_at(enum stage stage) { failure = stage; }
unsigned outstanding(void) { return displays + contexts + surfaces + current; }
unsigned swaps(void) { return presented; }

static EGLDisplay platform(EGLenum api, void *native, const EGLint *options)
{
    if (api != EGL_PLATFORM_ANGLE_ANGLE || !options) return EGL_NO_DISPLAY;
#ifdef __linux__
    if (native && (options[0] != EGL_PLATFORM_ANGLE_TYPE_ANGLE ||
        options[1] != EGL_PLATFORM_ANGLE_TYPE_VULKAN_ANGLE ||
        options[2] != EGL_PLATFORM_ANGLE_NATIVE_PLATFORM_TYPE_ANGLE ||
        options[3] != EGL_PLATFORM_WAYLAND_EXT || options[4] != EGL_NONE)) return EGL_NO_DISPLAY;
#endif
    return failure == DISPLAY ? EGL_NO_DISPLAY : (EGLDisplay)&displays;
}

__eglMustCastToProperFunctionPointerType eglGetProcAddress(const char *name)
{
    if (failure == GET_PLATFORM || strcmp(name, "eglGetPlatformDisplayEXT")) return NULL;
    return (__eglMustCastToProperFunctionPointerType)platform;
}

EGLint eglGetError(void) { return failure == LOSS ? EGL_CONTEXT_LOST : EGL_BAD_ALLOC; }
EGLBoolean eglInitialize(EGLDisplay display, EGLint *major, EGLint *minor)
{
    if (failure == INITIALIZE) return EGL_FALSE;
    ++displays;
    return EGL_TRUE;
}
EGLBoolean eglBindAPI(EGLenum api) { return failure != BIND; }
EGLBoolean eglChooseConfig(EGLDisplay display, const EGLint *items, EGLConfig *config, EGLint n, EGLint *count)
{
    *count = failure == CONFIG ? 0 : 1;
    *config = (EGLConfig)&contexts;
    return EGL_TRUE;
}
EGLContext eglCreateContext(EGLDisplay display, EGLConfig config, EGLContext share, const EGLint *items)
{
    if (failure == CONTEXT) return EGL_NO_CONTEXT;
    ++contexts;
    return (EGLContext)&contexts;
}
EGLSurface eglCreateWindowSurface(EGLDisplay display, EGLConfig config, EGLNativeWindowType layer,
                                  const EGLint *items)
{
    if (failure == SURFACE) return EGL_NO_SURFACE;
    ++surfaces;
    return (EGLSurface)&surfaces;
}
EGLBoolean eglMakeCurrent(EGLDisplay display, EGLSurface draw, EGLSurface read, EGLContext context)
{
    if (context && failure == CURRENT) return EGL_FALSE;
    current = context != EGL_NO_CONTEXT;
    return EGL_TRUE;
}
EGLBoolean eglQuerySurface(EGLDisplay display, EGLSurface surface, EGLint prop, EGLint *result)
{
    *result = failure == RESIZE ? 96 : 64;
    return failure != QUERY;
}
EGLBoolean eglSwapBuffers(EGLDisplay display, EGLSurface surface)
{
    if (failure == SWAP || failure == LOSS) return EGL_FALSE;
    ++presented;
    return EGL_TRUE;
}
EGLBoolean eglDestroySurface(EGLDisplay display, EGLSurface surface)
{
    if (current || surfaces != 1) abort();
    --surfaces;
    return EGL_TRUE;
}
EGLBoolean eglDestroyContext(EGLDisplay display, EGLContext context)
{
    if (surfaces || contexts != 1) abort();
    --contexts;
    return EGL_TRUE;
}
EGLBoolean eglTerminate(EGLDisplay display)
{
    if (contexts || displays != 1) abort();
    --displays;
    return EGL_TRUE;
}
