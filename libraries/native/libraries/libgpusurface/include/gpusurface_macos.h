#ifndef GPUSURFACE_MACOS_H
#define GPUSURFACE_MACOS_H
#include <stdint.h>
typedef struct gp_metal_view gp_metal_view;
/* UI スレッド上で親の NSView を借り、描画用の子だけを所有する。 */
gp_metal_view *gp_metal_attach(void *parent);
void *gp_metal_layer(gp_metal_view *view, double scale, uint32_t width, uint32_t height);
void gp_metal_release(gp_metal_view *view);
#endif
