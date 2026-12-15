#include <textlayout/pango.h>
#include <pango/pangoft2.h>
#include <math.h>
#include <limits.h>
#include <stdlib.h>
#include <string.h>

enum { MAX_FONTS = 64 };
struct tl_engine {
    PangoContext *context;
    PangoFont *fonts[MAX_FONTS];
    uint32_t count;
    tl_metrics metrics;
    bool ligatures;
};
struct tl_line {
    PangoLayout *layout;
    PangoLayoutLine *row;
    size_t length, count;
    tl_run *runs;
    size_t *stops;
    size_t stop_count;
};

static double units(int n) { return (double)n / PANGO_SCALE; }
static int scaled(double n)
{
    return (int)fmax(INT_MIN, fmin(INT_MAX, round(n * PANGO_SCALE)));
}

static PangoContext *new_context(void)
{
    PangoFontMap *map = pango_ft2_font_map_new();
    if (!map) return NULL;
    PangoContext *ctx = pango_font_map_create_context(map);
    g_object_unref(map);
    return ctx;
}

tl_engine *tl_engine_create_styled(const tl_style *style)
{
    if (!style || !(style->size > 0) || style->size >= units(INT_MAX)) return NULL;
    tl_engine *e = g_new0(tl_engine, 1);
    e->context = new_context();
    if (!e->context) { g_free(e); return NULL; }
    pango_context_set_round_glyph_positions(e->context, FALSE);
    PangoFontDescription *desc = pango_font_description_new();
    const char *family = style->family;
    if (!family || !*family) family = style->proportional ? "sans-serif" : "monospace";
    pango_font_description_set_family(desc, family);
    pango_font_description_set_absolute_size(desc, style->size * PANGO_SCALE);
    pango_context_set_font_description(e->context, desc);
    e->fonts[0] = pango_context_load_font(e->context, desc);
    pango_font_description_free(desc);
    if (!e->fonts[0]) { tl_engine_destroy(e); return NULL; }
    e->count = 1;
    e->ligatures = style->ligatures;
    PangoFontMetrics *m = pango_font_get_metrics(e->fonts[0], NULL);
    e->metrics = (tl_metrics){style->size, units(pango_font_metrics_get_ascent(m)),
        units(pango_font_metrics_get_descent(m)),
        ceil(style->size * (style->line_height > 0 ? style->line_height : 1.6))};
    pango_font_metrics_unref(m);
    return e;
}

tl_engine *tl_engine_create(const char *family, double size)
{
    return tl_engine_create_styled(&(tl_style){.family = family, .size = size});
}

void tl_engine_destroy(tl_engine *e)
{
    if (!e) return;
    for (uint32_t i = 0; i < e->count; ++i) g_object_unref(e->fonts[i]);
    g_object_unref(e->context);
    g_free(e);
}

tl_metrics tl_engine_metrics(const tl_engine *e) { return e->metrics; }

const char *tl_pango_font(const tl_engine *e, uint32_t id, int *index)
{
    if (!e || id >= e->count || !index || !PANGO_IS_FC_FONT(e->fonts[id])) return NULL;
    FcPattern *pattern = pango_fc_font_get_pattern(PANGO_FC_FONT(e->fonts[id]));
    FcChar8 *path = NULL;
    if (FcPatternGetString(pattern, FC_FILE, 0, &path) != FcResultMatch ||
        FcPatternGetInteger(pattern, FC_INDEX, 0, index) != FcResultMatch) return NULL;
    return (const char *)path;
}

static bool copy_runs(tl_engine *e, tl_line *line)
{
    line->runs = g_new0(tl_run, g_slist_length(line->row->runs));
    double x = 0;
    for (GSList *it = line->row->runs; it; it = it->next) {
        PangoGlyphItem *run = it->data;
        PangoFont *font = run->item->analysis.font;
        uint32_t id = 0;
        while (id < e->count && e->fonts[id] != font) ++id;
        if (id == MAX_FONTS || !font) return false;
        if (id == e->count) e->fonts[e->count++] = g_object_ref(font);
        int n = run->glyphs->num_glyphs;
        uint16_t *glyphs = g_new(uint16_t, n);
        tl_point *points = g_new(tl_point, n);
        uint32_t *offsets = g_new(uint32_t, n);
        x += units(run->start_x_offset);
        size_t visible = 0;
        for (int i = 0; i < n; ++i) {
            PangoGlyphInfo g = run->glyphs->glyphs[i];
            /* タブなどは幅だけを進める。未収録文字はフォントの .notdef を使う。 */
            if (g.glyph != PANGO_GLYPH_EMPTY) {
                glyphs[visible] = g.glyph <= UINT16_MAX ? (uint16_t)g.glyph : 0;
                points[visible] = (tl_point){x + units(g.geometry.x_offset),
                    units(g.geometry.y_offset) - units(run->y_offset)};
                offsets[visible++] = run->item->offset + run->glyphs->log_clusters[i];
            }
            x += units(g.geometry.width);
        }
        x += units(run->end_x_offset);
        line->runs[line->count++] = (tl_run){id, visible, glyphs, points, offsets};
    }
    return true;
}

void tl_line_destroy(tl_line *line)
{
    if (!line) return;
    for (size_t i = 0; i < line->count; ++i) {
        g_free((void *)line->runs[i].glyphs);
        g_free((void *)line->runs[i].positions);
        g_free((void *)line->runs[i].offsets);
    }
    g_free(line->runs);
    g_free(line->stops);
    g_object_unref(line->layout);
    g_free(line);
}

tl_line *tl_line_create(tl_engine *e, const char *text, size_t length)
{
    if (!e || length >= INT_MAX || (!text && length)) return NULL;
    if (!text) text = "";
    if (!g_utf8_validate(text, length, NULL) || memchr(text, '\n', length) ||
        memchr(text, '\r', length)) return NULL;
    tl_line *line = g_new0(tl_line, 1);
    line->layout = pango_layout_new(e->context);
    line->length = length;
    pango_layout_set_single_paragraph_mode(line->layout, TRUE);
    if (!e->ligatures) {
        PangoAttrList *attrs = pango_attr_list_new();
        pango_attr_list_insert(attrs, pango_attr_font_features_new("liga=0,clig=0,calt=0"));
        pango_layout_set_attributes(line->layout, attrs);
        pango_attr_list_unref(attrs);
    }
    pango_layout_set_text(line->layout, "    ", 4);
    int interval;
    pango_layout_get_size(line->layout, &interval, NULL);
    if (interval > 0) {
        PangoTabArray *tabs = pango_tab_array_new(1, FALSE);
        pango_tab_array_set_tab(tabs, 0, PANGO_TAB_LEFT, interval);
        pango_layout_set_tabs(line->layout, tabs);
        pango_tab_array_free(tabs);
    }
    pango_layout_set_text(line->layout, text, (int)length);
    line->row = pango_layout_get_line_readonly(line->layout, 0);
    if (!line->row || !copy_runs(e, line)) {
        tl_line_destroy(line);
        return NULL;
    }
    /* Pango の文字単位の属性を UTF-8 バイト位置へ一度だけ変換する。 */
    int n;
    const PangoLogAttr *attrs = pango_layout_get_log_attrs_readonly(line->layout, &n);
    const char *p = text;
    line->stops = g_new(size_t, n);
    for (int i = 0; i < n; ++i) {
        if (attrs[i].is_cursor_position || !i || i == n-1)
            line->stops[line->stop_count++] = (size_t)(p - text);
        if (i + 1 < n) p = g_utf8_next_char(p);
    }
    return line;
}

double tl_line_width(const tl_line *line)
{
    int width;
    pango_layout_get_size(line->layout, &width, NULL);
    return units(width);
}

size_t tl_line_run_count(const tl_line *line) { return line->count; }
bool tl_line_run(const tl_line *line, size_t i, tl_run *out)
{
    if (!line || i >= line->count || !out) return false;
    *out = line->runs[i];
    return true;
}

static bool boundary(const tl_line *line, size_t i)
{
    return i == line->length ||
        (i < line->length && (pango_layout_get_text(line->layout)[i] & 0xc0) != 0x80);
}

static size_t lower_bound(const tl_line *line, size_t offset)
{
    size_t lo = 0, hi = line->stop_count;
    while (lo < hi) {
        size_t mid = lo + (hi-lo)/2;
        if (line->stops[mid] < offset) lo = mid + 1;
        else hi = mid;
    }
    return lo;
}
size_t tl_line_previous(const tl_line *line, size_t i)
{
    size_t j = lower_bound(line, i);
    return j ? line->stops[j-1] : 0;
}
size_t tl_line_next(const tl_line *line, size_t i)
{
    if (i >= line->length) return line->length;
    return line->stops[lower_bound(line, i+1)];
}
double tl_line_x(const tl_line *line, size_t offset)
{
    if (!boundary(line, offset)) return 0;
    PangoRectangle strong;
    pango_layout_get_cursor_pos(line->layout, (int)offset, &strong, NULL);
    return units(strong.x);
}
size_t tl_line_offset(const tl_line *line, double x)
{
    if (!line->length || !isfinite(x)) return 0;
    int index, trailing;
    pango_layout_line_x_to_index(line->row, scaled(x), &index, &trailing);
    const char *text = pango_layout_get_text(line->layout);
    size_t pos = g_utf8_offset_to_pointer(text + index, trailing) - text;
    size_t j = lower_bound(line, pos);
    if (j == line->stop_count) return line->length;
    if (line->stops[j] == pos || !j || trailing) return line->stops[j];
    return line->stops[j-1];
}

size_t tl_line_break(const tl_line *line, size_t offset, double width)
{
    if (!line || !boundary(line, offset) || !isfinite(width) || width < 0) return SIZE_MAX;
    if (offset == line->length) return offset;
    if (!width) return tl_line_next(line, offset);
    PangoLayout *copy = pango_layout_copy(line->layout);
    pango_layout_set_text(copy, pango_layout_get_text(line->layout) + offset, -1);
    pango_layout_set_width(copy, scaled(width));
    pango_layout_set_wrap(copy, PANGO_WRAP_WORD_CHAR);
    PangoLayoutLine *first = pango_layout_get_line_readonly(copy, 0);
    size_t end = offset + (first ? first->length : 0);
    g_object_unref(copy);
    return end > offset ? line->stops[lower_bound(line, end)] : tl_line_next(line, offset);
}

size_t tl_line_selection(const tl_line *line, size_t start, size_t end,
                         tl_interval *out, size_t capacity)
{
    if (!line || (capacity && !out) || start > end ||
        !boundary(line, start) || !boundary(line, end)) return SIZE_MAX;
    if (start == end) return 0;
    int *ranges, n;
    pango_layout_line_get_x_ranges(line->row, (int)start, (int)end, &ranges, &n);
    for (int i = 0; i < n && (size_t)i < capacity; ++i)
        out[i] = (tl_interval){units(ranges[2*i]), units(ranges[2*i+1])};
    g_free(ranges);
    return (size_t)n;
}

static int by_name(const void *a, const void *b)
{
    return g_ascii_strcasecmp(*(char *const *)a, *(char *const *)b);
}

char **tl_families(bool fixed, size_t *count)
{
    if (!count) return NULL;
    *count = 0;
    PangoContext *ctx = new_context();
    if (!ctx) return NULL;
    PangoFontFamily **families;
    int n;
    pango_context_list_families(ctx, &families, &n);
    char **names = g_new(char *, n + 1);
    for (int i = 0; i < n; ++i) {
        if (!!pango_font_family_is_monospace(families[i]) == fixed)
            names[(*count)++] = g_strdup(pango_font_family_get_name(families[i]));
    }
    g_free(families);
    g_object_unref(ctx);
    qsort(names, *count, sizeof(*names), by_name);
    return names;
}
void tl_families_free(char **names, size_t count)
{
    for (size_t i = 0; names && i < count; ++i) g_free(names[i]);
    g_free(names);
}
