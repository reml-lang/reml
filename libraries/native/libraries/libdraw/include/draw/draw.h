#ifndef DRAW_DRAW_H
#define DRAW_DRAW_H

#include <textlayout/textlayout.h>

/* 左上原点の論理座標。色は乗算前の 0xAARRGGBB。 */

typedef struct dr_context dr_context;

/* The engine is borrowed and must outlive the context. */
dr_context *dr_create(const tl_engine *fonts);
void dr_destroy(dr_context *context);

/* Targets a top-down premultiplied RGBA8 buffer. The buffer covers the pixel
 * rectangle starting at (left, top) of a surface with the given scale, so
 * drawing coordinates stay in the surface's logical space. */
bool dr_begin(dr_context *context, void *rgba, int width, int height, size_t stride,
              float left, float top, float scale);
/* 呼び出し側が所有する Reskia の Canvas を dr_end まで借りる。 */
struct reskia_canvas_t;
bool dr_begin_canvas(dr_context *context, struct reskia_canvas_t *canvas, float scale);
void dr_save(dr_context *context);
bool dr_restore(dr_context *context);
void dr_translate(dr_context *context, float x, float y);
void dr_scale(dr_context *context, float x, float y);
void dr_rotate(dr_context *context, float degrees);
void dr_clip(dr_context *context, float x, float y, float width, float height);
void dr_stroke(dr_context *context, float x, float y, float x2, float y2, float width, uint32_t color);
typedef struct dr_image dr_image;
/* 乗算済み RGBA8 をコピーする。行のパディングは含めない。 */
dr_image *dr_image_create(const uint8_t *pixels, size_t length, int width, int height);
void dr_image_destroy(dr_image *image);
void dr_draw_image(dr_context *context, const dr_image *image, float x, float y);
void dr_fill(dr_context *context, float x, float y, float width, float height, uint32_t color);
/* A byte range of a line drawn in its own colour. */
typedef struct { uint32_t start, end, color; } dr_span;

/* Spans are sorted and do not overlap. Text outside them uses color. */
void dr_line(dr_context *context, const tl_line *line, float x, float baseline, uint32_t color,
             const dr_span *spans, size_t span_count);
void dr_end(dr_context *context);

/* 呼び出し中だけ資源を借りて、配列順に描画する。 */
enum dr_opcode {
    DR_FILL, DR_STROKE, DR_SAVE, DR_RESTORE, DR_TRANSLATE, DR_SCALE, DR_ROTATE,
    DR_CLIP, DR_IMAGE, DR_TEXT, DR_SCENE, DR_FORGET
};
typedef struct {
    uint32_t op, color;
    float args[5];
    /* DR_IMAGE は dr_image、DR_TEXT は tl_line、DR_SCENE は dr_scene、DR_FORGET は
     * color 個のメッシュ ID。 */
    const void *resource;
    dr_context *fonts;   /* DR_TEXT で行の整形に使ったエンジンのキャッシュ */
} dr_command;
bool dr_execute(dr_context *context, const dr_command *commands, size_t count);
/* 立体の命令を実行する処理。GPU の描画中だけ登録する。 */
typedef bool (*dr_space_run)(void *data, const dr_command *command);
void dr_set_space(dr_context *context, dr_space_run run, void *data);

#endif
