#ifndef DRAW_GANESH_H
#define DRAW_GANESH_H
#include <draw/draw.h>
#include <gpusurface.h>

/* gp_device と同じ UI スレッドで、複数の描画先を順番に使用する。 */
typedef struct dr_gpu dr_gpu;
dr_gpu *dr_gpu_create(gp_device *device);
gp_result dr_gpu_begin(dr_gpu *gpu, gp_surface *surface, dr_context *draw,
                       uint32_t width, uint32_t height, float scale);
gp_result dr_gpu_finish(dr_gpu *gpu, bool present);
/* 参照中の画像や描画先を破棄する場合だけ同期する。 */
gp_result dr_gpu_drain(dr_gpu *gpu, gp_surface *surface);
void dr_gpu_abandon(dr_gpu *gpu);
void dr_gpu_destroy(dr_gpu *gpu, gp_surface *last);
#endif
