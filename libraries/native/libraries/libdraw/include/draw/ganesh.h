#ifndef DRAW_GANESH_H
#define DRAW_GANESH_H
#include <draw/draw.h>
#include <gpusurface.h>

/* gp_device と同じ UI スレッドで、複数の描画先を順番に使用する。 */
typedef struct dr_gpu dr_gpu;
dr_gpu *dr_gpu_create(gp_device *device);
gp_result dr_gpu_begin(dr_gpu *gpu, gp_surface *surface, dr_context *draw,
                       uint32_t width, uint32_t height, float scale);
/* 描画中の窓を左上原点、RGBA で読む。rgba は width * height * 4 バイト。 */
bool dr_gpu_read(dr_gpu *gpu, uint32_t width, uint32_t height, uint8_t *rgba);
gp_result dr_gpu_finish(dr_gpu *gpu, bool present);
/* dr_gpu_drain の直後に、使い終えたメッシュを解放する。 */
void dr_gpu_forget(dr_gpu *gpu, const uint64_t *ids, uint32_t count);
/* 参照中の画像や描画先を破棄する場合だけ同期する。 */
gp_result dr_gpu_drain(dr_gpu *gpu, gp_surface *surface);
void dr_gpu_abandon(dr_gpu *gpu);
void dr_gpu_destroy(dr_gpu *gpu, gp_surface *last);
#endif
