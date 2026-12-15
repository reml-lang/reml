#ifndef REML_GPUSURFACE_H
#define REML_GPUSURFACE_H
#include <stdbool.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif

/* ホストの UI スレッド内で使用。1アプリでデバイスを共有し、複数の窓を順に描く。 */
typedef struct gp_device gp_device;
typedef struct gp_surface gp_surface;
typedef void (*gp_proc)(void);
typedef enum {
    GP_OK, GP_INVALID, GP_UNAVAILABLE, GP_FAILED, GP_LOST, GP_SUSPENDED, GP_RESIZED, GP_BUSY
} gp_result;

gp_result gp_open(const char *egl_path, gp_device **out);
#ifdef __linux__
struct wl_display;
/* 同じ接続から作った wl_egl_window を gp_attach に渡し、終了まで接続を保持する。 */
gp_result gp_open_wayland(const char *egl_path, struct wl_display *display, gp_device **out);
#endif
gp_proc gp_lookup(void *device, const char *name);
gp_result gp_attach(gp_device *device, void *native_layer, gp_surface **out);
/* 終了時や資源の解放時にも有効なコンテキストを確保する。 */
gp_result gp_bind(gp_surface *surface);
/* 物理画素で指定する。取得成功ごとに gp_finish を一度呼ぶ。 */
gp_result gp_begin(gp_surface *surface, uint32_t width, uint32_t height);
gp_result gp_finish(gp_surface *surface, bool present);
gp_result gp_detach(gp_surface *surface);
gp_result gp_close(gp_device *device);

#ifdef __cplusplus
}
#endif
#endif
