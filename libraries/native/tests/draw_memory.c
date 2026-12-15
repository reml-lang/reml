/* OS のフォントから Reskia の画素まで。窓、ANGLE とデバイスは不要。 */
#include <draw/draw.h>
#ifdef REML_CHECK_GANESH_LINK
#include <draw/ganesh.h>
#endif
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(test) do { if (!(test)) { fprintf(stderr, "%d: %s\n", __LINE__, #test); exit(1); } } while (0)

int main(void)
{
#ifdef REML_CHECK_GANESH_LINK
    /* GPU 版でも起動時には EGL を必要としない。 */
    CHECK(!dr_gpu_create(NULL));
#endif
    tl_engine *engine = tl_engine_create(NULL, 22);
    CHECK(engine);
    dr_context *draw = dr_create(engine);
    CHECK(draw);
    const char *labels[] = { "得点", "42" };
    for (size_t i = 0; i < 2; ++i) {
        tl_line *line = tl_line_create(engine, labels[i], strlen(labels[i]));
        CHECK(line && tl_line_width(line) > 0 && tl_line_run_count(line) > 0);
        for (size_t j = 0; j < tl_line_run_count(line); ++j) {
            tl_run run;
            CHECK(tl_line_run(line, j, &run) && run.count);
            for (size_t k = 0; k < run.count; ++k) CHECK(run.glyphs[k] != 0);
        }
        unsigned char pixels[48][128][4] = {0};
        CHECK(dr_begin(draw, pixels, 128, 48, sizeof pixels[0], 0, 0, 1));
        dr_fill(draw, 0, 0, 128, 48, 0xff112244);
        dr_line(draw, line, 8, 32, 0xffffffff, NULL, 0);
        dr_end(draw);
        CHECK(memcmp(pixels[0][0], "\x11\x22\x44\xff", 4) == 0);
        size_t ink = 0;
        for (int y = 0; y < 48; ++y) {
            for (int x = 0; x < 128; ++x) {
                if (pixels[y][x][0] > 0x11) ++ink;
            }
        }
        CHECK(ink > 0);
        printf("%s %zu\n", labels[i], ink);
        tl_line_destroy(line);
    }
    dr_destroy(draw);
    tl_engine_destroy(engine);
    return 0;
}
