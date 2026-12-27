#ifndef DRAW_SCENE_H
#define DRAW_SCENE_H
#include <stdbool.h>
#include <stdint.h>

/* 配列は呼び出し中だけ借用する。行列は行優先、色は 0〜1 の sRGB。 */
enum {
    DR_VERTEX_FLOATS = 6,    /* 位置3、法線3 */
    DR_INSTANCE_FLOATS = 18, /* 行列の上3行、色3、発光、鏡面反射、鋭さ */
    DR_LIGHT_FLOATS = 7,     /* 位置または向き3、明るさを掛けた色3、点光源なら1 */
    DR_MAX_LIGHTS = 8,
};

/* id が同じなら頂点と添字は同じ。GPU に無い id だけを転送する。 */
typedef struct {
    uint64_t id;
    const float *vertices, *instances;
    const uint32_t *indices;
    uint32_t vertex_count, index_count, instance_count;
} dr_mesh;

typedef struct {
    float view[16];
    float fov_y, near_plane, far_plane, ambient;
    float background[3];
    uint32_t light_count, mesh_count;
    const float *lights;
    const dr_mesh *meshes;
    uint32_t uploads; /* 出力。今回 GPU へ送ったメッシュの数 */
} dr_scene;

/* GL コンテキストが有効な間だけ呼ぶ。GL の状態は復元しない。 */
typedef struct dr_space dr_space;
typedef void (*dr_gl_proc)(void);
dr_space *dr_space_create(dr_gl_proc (*lookup)(void *, const char *), void *device);
bool dr_space_draw(dr_space *space, dr_scene *scene, uint32_t width, uint32_t height);
void dr_space_forget(dr_space *space, const uint64_t *ids, uint32_t count);
/* 現在の描画先を左上原点、RGBA で読む。 */
bool dr_space_read(dr_space *space, uint32_t width, uint32_t height, uint8_t *rgba);
/* 喪失後は context_valid を false にし、CPU 側だけを解放する。 */
void dr_space_destroy(dr_space *space, bool context_valid);
#endif
