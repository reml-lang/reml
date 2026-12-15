#include <textlayout/directwrite.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define CHECK(x) do { if (!(x)) { fprintf(stderr, "DirectWrite %d: %s\n", __LINE__, #x); exit(1); } } while (0)

static tl_line *shape(tl_engine *e, const char *s) {
    tl_line *line = tl_line_create(e, s, strlen(s));
    CHECK(line);
    return line;
}
int main(void) {
    CHECK(!tl_engine_create(NULL, NAN));
    CHECK(!tl_engine_create("\xff", 18));
    size_t count = 0;
    char **names = tl_families(true, &count);
    CHECK(names && count);
    tl_families_free(names, count);
    tl_engine *e = tl_engine_create(NULL, 18);
    CHECK(e && tl_engine_metrics(e).ascent > 0);
    CHECK(!tl_line_create(e, "\xff", 1) && !tl_line_create(e, "a\nb", 3));
    tl_line *line = shape(e, "");
    CHECK(!tl_line_width(line) && !tl_line_next(line,0) && !tl_line_offset(line,3));
    tl_line_destroy(line);

    const char *combined = "e\xcc\x81👩‍💻";
    line = shape(e, combined);
    CHECK(tl_line_next(line,0) == 3 && tl_line_next(line,3) == strlen(combined));
    CHECK(tl_line_previous(line,strlen(combined)) == 3 && !tl_line_previous(line,3));
    CHECK(tl_line_break(line,0,0) == 3 && tl_line_break(line,3,0) == strlen(combined));
    CHECK(tl_line_break(line,2,30) == SIZE_MAX && tl_line_break(line,0,-1) == SIZE_MAX);
    CHECK(tl_line_selection(line,1,2,NULL,0) == SIZE_MAX);
    tl_line_destroy(line);

    const char *mixed = "ABC 日本語 אבג DEF";
    line = shape(e, mixed);
    size_t n = tl_line_run_count(line);
    CHECK(n >= 3 && tl_line_width(line) > 0);
    CHECK(tl_line_offset(line,tl_line_x(line,2)) == 2);
    CHECK(tl_line_offset(line,-5) == 0 && tl_line_offset(line,1e6) == strlen(mixed));
    bool rtl = false, japanese = false;
    uint32_t latin = UINT32_MAX;
    for (size_t i=0; i<n; ++i) {
        tl_run run;
        CHECK(tl_line_run(line,i,&run));
        CHECK(tl_directwrite_font(e,run.font));
        for (size_t j=0; j<run.count; ++j) {
            CHECK(run.offsets[j] < strlen(mixed));
            CHECK((mixed[run.offsets[j]] & 0xc0) != 0x80);
            CHECK(isfinite(run.positions[j].x) && isfinite(run.positions[j].y));
            if (!run.offsets[j]) latin = run.font;
            if (run.offsets[j] >= 4 && run.offsets[j] < 13 && getenv("REML_TEST_JAPANESE_FONT")) {
                CHECK(run.glyphs[j] && run.font != latin);
                japanese = true;
            }
            if (j && run.offsets[j] < run.offsets[j-1]) rtl = true;
        }
    }
    CHECK(!getenv("REML_TEST_JAPANESE_FONT") || (japanese && latin != UINT32_MAX));
    CHECK(rtl && !tl_directwrite_font(e,UINT32_MAX));
    tl_interval intervals[1];
    size_t ranges = tl_line_selection(line,1,strlen(mixed)-2,intervals,1);
    CHECK(ranges > 1 && ranges <= n && intervals[0].left < intervals[0].right);
    CHECK(ranges == tl_line_selection(line,1,strlen(mixed)-2,NULL,0));
    CHECK(tl_line_break(line,0,tl_line_width(line)+1) == strlen(mixed));
    tl_line_destroy(line);
    tl_engine_destroy(e);
    puts("DirectWrite OK");
    return 0;
}
