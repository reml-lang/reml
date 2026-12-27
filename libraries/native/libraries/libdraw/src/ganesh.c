#include <draw/ganesh.h>
#include <draw/scene.h>
#include <capi/reskia_ffi.h>
#include <GLES3/gl3.h>
#include <stdlib.h>

struct dr_gpu {
    gp_device *device;
    reskia_direct_context_t *context;
    sk_color_space_t color_space;
    gp_surface *active;
    sk_surface_t framebuffer;
    dr_context *draw;
    dr_space *space;
    uint32_t width, height;
    bool lost;
};

dr_gpu *dr_gpu_create(gp_device *device)
{
    if (!device) return NULL;
    dr_gpu *gpu = calloc(1, sizeof(*gpu));
    if (!gpu) return NULL;
    gpu->device = device;
    gpu->color_space = SkColorSpace_MakeSRGB();
    if (!gpu->color_space) {
        free(gpu);
        return NULL;
    }
    return gpu;
}

void dr_gpu_abandon(dr_gpu *gpu)
{
    if (!gpu || gpu->lost) return;
    gpu->lost = true;
    if (gpu->context) Reskia_DirectContext_Abandon(gpu->context);
}

static gp_result checked(dr_gpu *gpu, gp_result result)
{
    if (result == GP_LOST) dr_gpu_abandon(gpu);
    return result;
}

/* 2D の命令を先に提出し、GL を直接使った後は Ganesh に状態を読み直させる。 */
static bool enter_space(dr_gpu *gpu)
{
    if (!GrDirectContext_flushAndSubmitWithResult(gpu->context, false).success) return false;
    if (!gpu->space) gpu->space = dr_space_create(gp_lookup, gpu->device);
    return gpu->space;
}

static bool run_space(void *data, const dr_command *command)
{
    dr_gpu *gpu = data;
    if (!command->resource || !enter_space(gpu)) return false;
    bool result = true;
    if (command->op == DR_FORGET) dr_space_forget(gpu->space, command->resource, command->color);
    else result = dr_space_draw(gpu->space, (dr_scene *)command->resource, gpu->width, gpu->height);
    GrDirectContext_resetContext(gpu->context, UINT32_MAX);
    return result;
}

bool dr_gpu_read(dr_gpu *gpu, uint32_t width, uint32_t height, uint8_t *rgba)
{
    if (!gpu || !gpu->active || !gpu->draw || gpu->lost || !rgba || width != gpu->width ||
        height != gpu->height || !enter_space(gpu)) return false;
    bool result = dr_space_read(gpu->space, width, height, rgba);
    GrDirectContext_resetContext(gpu->context, UINT32_MAX);
    return result;
}

void dr_gpu_forget(dr_gpu *gpu, const uint64_t *ids, uint32_t count)
{
    if (!gpu || gpu->lost || !gpu->space) return;
    dr_space_forget(gpu->space, ids, count);
    GrDirectContext_resetContext(gpu->context, UINT32_MAX);
}

gp_result dr_gpu_begin(dr_gpu *gpu, gp_surface *surface, dr_context *draw,
                       uint32_t width, uint32_t height, float scale)
{
    if (!gpu || !surface || !draw) return GP_INVALID;
    if (gpu->lost) return GP_LOST;
    if (gpu->active) return GP_BUSY;
    gp_result status = gp_begin(surface, width, height);
    if (status != GP_OK) return checked(gpu, status);

    gpu->active = surface;
    if (!gpu->context) gpu->context = Reskia_GaneshContext_MakeGLES(gp_lookup, gpu->device);
    if (!gpu->context) goto fail;
    if (GrDirectContext_abandoned(gpu->context)) {
        dr_gpu_abandon(gpu);
        goto fail;
    }
    PFNGLBINDFRAMEBUFFERPROC bind = (PFNGLBINDFRAMEBUFFERPROC)gp_lookup(gpu->device, "glBindFramebuffer");
    PFNGLGETINTEGERVPROC get = (PFNGLGETINTEGERVPROC)gp_lookup(gpu->device, "glGetIntegerv");
    if (!bind || !get) goto fail;
    bind(GL_FRAMEBUFFER, 0);
    reskia_gpu_gl_framebuffer_t fb = {0, (int)width, (int)height, GL_RGBA8, 0, 0};
    get(GL_SAMPLES, &fb.sample_count);
    get(GL_STENCIL_BITS, &fb.stencil_bits);
    GrDirectContext_resetContext(gpu->context, UINT32_MAX);
    const reskia_image_info_color_type_t rgba8888 = 4;
    if (Reskia_GaneshSurface_WrapGLFramebuffer(gpu->context, &fb, RESKIA_GPU_SURFACE_ORIGIN_BOTTOM_LEFT,
        rgba8888, gpu->color_space, NULL, &gpu->framebuffer) != RESKIA_GPU_SURFACE_STATUS_OK ||
        !gpu->framebuffer) goto fail;
    reskia_canvas_t *canvas = SkSurface_getCanvas(reskia_surface_borrow_from_handle(gpu->framebuffer));
    if (!dr_begin_canvas(draw, canvas, scale)) goto fail;
    gpu->draw = draw;
    gpu->width = width;
    gpu->height = height;
    dr_set_space(draw, run_space, gpu);
    SkCanvas_clearColor(canvas, 0);
    return GP_OK;

fail:
    dr_gpu_finish(gpu, false);
    return gpu->lost ? GP_LOST : GP_FAILED;
}

gp_result dr_gpu_finish(dr_gpu *gpu, bool present)
{
    if (!gpu || !gpu->active) return GP_INVALID;
    if (gpu->draw) {
        dr_set_space(gpu->draw, NULL, NULL);
        dr_end(gpu->draw);
    }
    gpu->draw = NULL;
    gp_result status = gpu->lost ? GP_LOST : GP_OK;
    /* 中止した描画も現在の窓で提出を終え、次の窓に持ち越さない。 */
    if (gpu->framebuffer && !gpu->lost && !GrDirectContext_flushAndSubmitWithResult(gpu->context, false).success) {
        status = GrDirectContext_abandoned(gpu->context) ? GP_LOST : GP_FAILED;
        checked(gpu, status);
    }
    if (gpu->framebuffer) static_sk_surface_delete(gpu->framebuffer);
    gpu->framebuffer = 0;
    gp_result result = gp_finish(gpu->active, present && status == GP_OK);
    gpu->active = NULL;
    return checked(gpu, status == GP_OK ? result : status);
}

gp_result dr_gpu_drain(dr_gpu *gpu, gp_surface *surface)
{
    if (!gpu) return GP_INVALID;
    if (gpu->lost) return GP_LOST;
    if (gpu->active) return GP_BUSY;
    if (!gpu->context) return GP_OK;
    gp_result result = gp_bind(surface);
    if (result != GP_OK) return checked(gpu, result);
    if (!GrDirectContext_flushAndSubmitWithResult(gpu->context, true).success) {
        dr_gpu_abandon(gpu);
        return GP_LOST;
    }
    return GP_OK;
}

void dr_gpu_destroy(dr_gpu *gpu, gp_surface *last)
{
    if (!gpu) return;
    if (gpu->active) dr_gpu_finish(gpu, false);
    if (gpu->context) {
        if (dr_gpu_drain(gpu, last) != GP_OK) dr_gpu_abandon(gpu);
        dr_space_destroy(gpu->space, !gpu->lost);
        if (!gpu->lost) GrDirectContext_resetContext(gpu->context, UINT32_MAX);
        Reskia_DirectContext_Release(gpu->context);
    }
    static_sk_color_space_delete(gpu->color_space);
    free(gpu);
}
