#include <textlayout/textlayout.h>

int main(void)
{
    /* e と結合アクセントで3バイト、その後に「あ」が3バイト。 */
    const char text[] = "e\xcc\x81\xe3\x81\x82";
    tl_engine *engine = tl_engine_create(NULL, 18);
    if (!engine) return 1;
    tl_line *line = tl_line_create(engine, text, sizeof text - 1);
    bool ok = line && tl_line_width(line) > 0
        && tl_line_next(line, 0) == 3 && tl_line_next(line, 3) == 6
        && tl_line_previous(line, 6) == 3 && tl_line_previous(line, 3) == 0
        && tl_line_break(line, 0, 0) == 3;
    if (line) tl_line_destroy(line);
    tl_engine_destroy(engine);
    return !ok;
}
