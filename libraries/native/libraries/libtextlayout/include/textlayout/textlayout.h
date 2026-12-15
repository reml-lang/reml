#ifndef TEXTLAYOUT_TEXTLAYOUT_H
#define TEXTLAYOUT_TEXTLAYOUT_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Single line shaping with font fallback. Offsets are UTF-8 bytes. Distances
 * are logical units, with y growing downward from the baseline. Keep all
 * calls for one engine on one thread. */

typedef struct tl_engine tl_engine;
typedef struct tl_line tl_line;

typedef struct { float x, y; } tl_point;

typedef struct {
    uint32_t font;             /* Identifier within the engine. */
    size_t count;
    const uint16_t *glyphs;
    const tl_point *positions; /* Relative to the line's baseline origin. */
    const uint32_t *offsets;   /* Byte offset of the text behind each glyph. */
} tl_run;

typedef struct {
    double size, ascent, descent, line_height;
} tl_metrics;

typedef struct {
    const char *family;     /* NULL or empty selects the system's font. */
    double size;
    bool proportional;      /* Which system font a missing family selects. */
    bool ligatures;
    double line_height;     /* A multiple of the size, or 0 for 1.6. */
} tl_style;

tl_engine *tl_engine_create_styled(const tl_style *style);
/* A NULL family selects the system's fixed pitch font. */
tl_engine *tl_engine_create(const char *family, double size);
/* Destroy the engine's lines first. */
void tl_engine_destroy(tl_engine *engine);
tl_metrics tl_engine_metrics(const tl_engine *engine);

/* Installed font families the user can choose, sorted by name: either the
 * fixed pitch ones or all the others. Free with tl_families_free. */
char **tl_families(bool fixed_pitch, size_t *count);
void tl_families_free(char **families, size_t count);

/* The text must be valid UTF-8 without line breaks. */
tl_line *tl_line_create(tl_engine *engine, const char *text, size_t length);
void tl_line_destroy(tl_line *line);
double tl_line_width(const tl_line *line);
size_t tl_line_run_count(const tl_line *line);
bool tl_line_run(const tl_line *line, size_t index, tl_run *out);

/* Caret geometry. Results of hit testing and stepping are boundaries between
 * composed character sequences. */
double tl_line_x(const tl_line *line, size_t offset);
size_t tl_line_offset(const tl_line *line, double x);
size_t tl_line_previous(const tl_line *line, size_t offset);
size_t tl_line_next(const tl_line *line, size_t offset);

/* 1段落の offset から始め、禁則と幅を考慮した次の改行境界を返す。
 * 1書記素も収まらないときも1つ進む。範囲外や失敗は SIZE_MAX。 */
size_t tl_line_break(const tl_line *line, size_t offset, double width);

/* 選択範囲 [start,end) を表示順のランごとの区間に分ける。
 * capacity が不足しても必要数を返す。範囲外や不正な境界は SIZE_MAX。 */
typedef struct { double left, right; } tl_interval;
size_t tl_line_selection(const tl_line *line, size_t start, size_t end,
                         tl_interval *out, size_t capacity);

#ifdef __cplusplus
}
#endif
#endif
