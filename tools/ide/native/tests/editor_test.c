#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "editor.h"
#include "highlight.h"
#include "scrollbar.h"
#include "search.h"

#define CHECK(expression) do { \
    if (!(expression)) { \
        fprintf(stderr, "line %d: %s\n", __LINE__, #expression); \
        exit(EXIT_FAILURE); \
    } \
} while (0)

static size_t bright_pixels(const uisurface *surface)
{
    uisurface_image image;
    CHECK(uisurface_get_image(surface, &image));
    size_t count = 0;
    for (size_t i = 0; i + 3 < image.size; i += 4) count += image.rgba[i] > 150 && image.rgba[i + 1] > 150;
    return count;
}

static bool text_is(const editor *ed, const char *expected)
{
    const document *doc = editor_document(ed);
    size_t length;
    char *text = editor_copy_text(ed, &length);
    const bool same = text && length == doc_length(doc) && !strcmp(text, expected);
    free(text);
    return same;
}

/* The visible view must equal the committed text with the preedit spliced in,
 * including its line index. */
static void visible_view(void)
{
    static const char *const marks[] = {"", "x", "か\nな", "\n\n"};
    const char text[] = "one\ntwo\n\nfour";
    const size_t length = sizeof(text) - 1;
    for (size_t m = 0; m < sizeof(marks) / sizeof(marks[0]); ++m) {
        for (size_t from = 0; from <= length; ++from) {
            for (size_t to = from; to <= length; ++to) {
                document doc;
                CHECK(doc_init(&doc, text, length));
                const ime_edit mark = {.type = IME_EDIT_SET_PREEDIT, .data.preedit = {
                    .text = {marks[m], strlen(marks[m])}, .replacement = {from, to}}};
                const ime_transaction compose = {doc.revision, &mark, 1};
                CHECK(doc_apply(&doc, &compose) == IME_OK);

                char expected[64], actual[64];
                snprintf(expected, sizeof(expected), "%.*s%s%s", (int)from, text, marks[m], text + to);
                const size_t size = strlen(expected);
                CHECK(doc_visible_length(&doc) == size);
                for (size_t start = 0; start <= size; ++start) {
                    doc_visible_copy(&doc, start, size, actual);
                    CHECK(!memcmp(actual, expected + start, size - start));
                    size_t line = 0;
                    for (size_t i = 0; i < start; ++i) line += expected[i] == '\n';
                    CHECK(doc_line_of(&doc, start) == line);
                    if (!start || expected[start - 1] == '\n') CHECK(doc_line_start(&doc, line) == start);
                    if (start == size) CHECK(doc_line_count(&doc) == line + 1);
                }
                doc_free(&doc);
            }
        }
    }
}

static void history_and_clipboard(void)
{
    editor *ed = editor_create("", 0);
    CHECK(ed && !editor_modified(ed) && !editor_copy_selection(ed));
    editor_insert(ed, "a", 1);
    editor_insert(ed, "b", 1);
    editor_paste(ed, "1\r\n2\r3");
    CHECK(text_is(ed, "ab1\n2\n3") && editor_modified(ed));
    CHECK(editor_undo(ed) && text_is(ed, "ab"));
    CHECK(editor_undo(ed) && text_is(ed, "") && !editor_modified(ed) && !editor_undo(ed));
    CHECK(editor_redo(ed) && editor_redo(ed) && text_is(ed, "ab1\n2\n3") && !editor_redo(ed));

    /* Two confirmed compositions undo one at a time. */
    CHECK(editor_load(ed, "", 0) && !editor_undo(ed));
    const ime_client client = editor_ime_client(ed);
    for (int i = 0; i < 2; ++i) {
        const uint64_t at = (uint64_t)i * 3;
        const ime_edit mark = {.type = IME_EDIT_SET_PREEDIT, .data.preedit = {
            .text = {"あ", 3}, .replacement = {at, at}}};
        const ime_transaction compose = {editor_document(ed)->revision, &mark, 1};
        uint64_t revision;
        CHECK(client.apply_transaction(client.userdata, &compose, &revision) == IME_OK);
        CHECK(!editor_undo(ed)); /* Not while composing. */
        const ime_edit commit[] = {
            {.type = IME_EDIT_CLEAR_PREEDIT},
            {.type = IME_EDIT_REPLACE, .data.replace = {{at, at}, {"亜", 3}}},
            {.type = IME_EDIT_SET_SELECTION, .data.selection = {at + 3, at + 3}},
        };
        const ime_transaction finish = {editor_document(ed)->revision, commit, 3};
        CHECK(client.apply_transaction(client.userdata, &finish, &revision) == IME_OK);
    }
    CHECK(text_is(ed, "亜亜"));
    CHECK(editor_undo(ed) && text_is(ed, "亜"));
    CHECK(editor_undo(ed) && text_is(ed, ""));

    /* Words, selection and automatic indentation. */
    const char code[] = "    let value = 値のテスト;";
    CHECK(editor_load(ed, code, sizeof(code) - 1));
    CHECK(editor_command(ed, WH_COMMAND_MOVE_WORD_RIGHT, false));
    CHECK(editor_document(ed)->selection.cursor == 7);
    CHECK(editor_command(ed, WH_COMMAND_MOVE_WORD_RIGHT, true));
    char *selected = editor_copy_selection(ed);
    CHECK(selected && !strcmp(selected, " value"));
    free(selected);
    CHECK(editor_command(ed, WH_COMMAND_MOVE_LINE_END, false));
    CHECK(editor_command(ed, WH_COMMAND_DELETE_WORD_BACKWARD, false)); /* ; */
    CHECK(editor_command(ed, WH_COMMAND_DELETE_WORD_BACKWARD, false)); /* テスト */
    CHECK(text_is(ed, "    let value = 値の"));
    CHECK(editor_command(ed, WH_COMMAND_NEWLINE, false));
    CHECK(text_is(ed, "    let value = 値の\n    "));
    editor_destroy(ed);
}

/* A change on one line recolours the lines it affects. */
static void colours(void)
{
    const char code[] = "let a = 1\nlet b = \"x\" // note\n";
    editor *ed = editor_create(code, sizeof(code) - 1);
    highlight *state = highlight_create(ed);
    CHECK(ed);
    if (state) {
        dr_span spans[16];
        CHECK(highlight_line(state, 0, "", 9, spans, 16) == 2); /* let, 1 */
        CHECK(spans[0].start == 0 && spans[0].end == 3 && spans[1].start == 8);
        CHECK(highlight_line(state, 10, "", 19, spans, 16) == 3); /* let, string, comment */
        CHECK(spans[2].start == 12 && spans[2].end == 19);
        editor_insert(ed, "/* ", 3); /* An unclosed comment covers what follows. */
        CHECK(highlight_line(state, 13, "", 19, spans, 16) <= 1);
        CHECK(editor_undo(ed) && highlight_line(state, 10, "", 19, spans, 16) == 3);
    }
    highlight_destroy(state);
    editor_destroy(ed);
}

/* Colours after incremental edits equal those of a fresh lex. */
static void incremental_colours(unsigned seed)
{
    static const char *const pieces[] = {"let ", "x = 1", "\"s\"", "// c\n", "/*", "*/", "\n", " ", "Type", "42", "\"", "\"\"\"", "r#\"", "\"#", "'", "\\"};
    editor *ed = editor_create("", 0);
    highlight *state = highlight_create(ed);
    if (!state) {
        editor_destroy(ed);
        return;
    }
    /* Long enough that lexing happens in windows. */
    for (int i = 0; i < 700; ++i) editor_insert(ed, "let value = 10 // note\n", 23);
    srand(seed);
    for (int round = 0; round < 300; ++round) {
        const document *doc = editor_document(ed);
        const size_t lines = doc_line_count(doc);
        editor_go_to(ed, 1 + (size_t)rand() % lines, 1 + (size_t)rand() % 8);
        if (rand() % 3) {
            const char *piece = pieces[rand() % 16];
            editor_insert(ed, piece, strlen(piece));
        } else {
            CHECK(editor_command(ed, WH_COMMAND_DELETE_BACKWARD, false));
        }
        if (round % 40 == 39) CHECK(editor_undo(ed));

        const size_t line = (size_t)rand() % doc_line_count(doc);
        const size_t start = doc_line_start(doc, line), length = doc_line_end(doc, line) - start;
        dr_span incremental[64], fresh[64];
        const size_t count = highlight_line(state, start, "", length, incremental, 64);
        /* Asking for the last line first lexes everything in one pass. */
        highlight *clean = highlight_create(ed);
        const size_t last = doc_line_start(doc, doc_line_count(doc) - 1);
        highlight_line(clean, last, "", doc_visible_length(doc) - last, fresh, 64);
        const size_t expected = highlight_line(clean, start, "", length, fresh, 64);
        highlight_destroy(clean);
        if (count != expected || memcmp(incremental, fresh, count * sizeof(*fresh))) {
            fprintf(stderr, "round %d line %zu: %zu spans, expected %zu\n", round, line, count, expected);
            exit(EXIT_FAILURE);
        }
    }
    highlight_destroy(state);
    editor_destroy(ed);
}

/* What the output panel and jumping to a diagnostic rely on. */
static void panel_operations(void)
{
    editor *ed = editor_create("", 0);
    CHECK(ed);
    editor_set_read_only(ed, 0xff000000);
    editor_append(ed, "one\n", 4);
    editor_append(ed, "日本 two\n", 11);
    editor_insert(ed, "x", 1);
    CHECK(editor_command(ed, WH_COMMAND_DELETE_BACKWARD, false));
    CHECK(editor_command(ed, WH_COMMAND_NEWLINE, false));
    CHECK(!editor_undo(ed) && !editor_modified(ed));
    size_t length;
    char *text = editor_copy_text(ed, &length);
    CHECK(text && length == 15 && !memcmp(text, "one\n日本 two\n", 15));
    free(text);
    /* Columns count code points. */
    editor_go_to(ed, 2, 4);
    CHECK(editor_document(ed)->selection.cursor == 4 + 7);
    char *line = editor_copy_line(ed);
    CHECK(line && !strcmp(line, "日本 two"));
    free(line);
    /* Appending leaves a caret that is not at the end where it is. */
    editor_append(ed, "three", 5);
    CHECK(editor_document(ed)->selection.cursor == 11);
    editor_go_to(ed, 99, 99);
    CHECK(editor_document(ed)->selection.cursor == 20);
    editor_destroy(ed);
}

/* Completion applies several edits as one step. */
static void applying_edits(void)
{
    editor *ed = editor_create("fn main() {\n  gr\n}\n", 19);
    CHECK(ed);
    editor_go_to(ed, 2, 5);
    /* The word being typed, and an import at the top. */
    const editor_change changes[] = {{14, 16, "Parse.grapheme", 14}, {0, 0, "use a\n", 6}};
    CHECK(editor_apply(ed, changes, 2));
    size_t length;
    char *text = editor_copy_text(ed, &length);
    CHECK(!strcmp(text, "use a\nfn main() {\n  Parse.grapheme\n}\n"));
    free(text);
    CHECK(editor_document(ed)->selection.cursor == 6 + 14 + 14);
    CHECK(editor_undo(ed));
    text = editor_copy_text(ed, &length);
    CHECK(!strcmp(text, "fn main() {\n  gr\n}\n"));
    free(text);
    const editor_change overlapping[] = {{0, 4, "a", 1}, {2, 3, "b", 1}};
    CHECK(!editor_apply(ed, overlapping, 2) && !editor_modified(ed));
    editor_destroy(ed);
}

/* Fonts and colours can change while text is shown. */
static void bar_geometry(void)
{
    const uisurface_rect frame = {10, 20, 300, 200};
    scroll_area area = scrollbar_layout(frame, 300, 200, 0, 0);
    CHECK(area.view.width == 300 && area.view.height == 200);
    CHECK(!area.vertical.track.width && !area.horizontal.track.width && !area.corner.width);
    area = scrollbar_layout(frame, 100, 900, 0, 0);
    CHECK(area.vertical.track.x == 298 && area.vertical.track.height == 200 && !area.horizontal.track.width);
    area = scrollbar_layout(frame, 900, 100, 0, 0);
    CHECK(area.horizontal.track.y == 208 && area.horizontal.track.width == 300 && !area.vertical.track.width);
    /* One bar can make the other one necessary. */
    area = scrollbar_layout(frame, 295, 900, 0, 0);
    CHECK(area.vertical.track.width && area.horizontal.track.width && area.corner.width);
    area = scrollbar_layout(frame, 900, 195, 0, 0);
    CHECK(area.vertical.track.width && area.horizontal.track.width);
    /* A scrolled view keeps its bar, and a tiny frame has none. */
    CHECK(scrollbar_layout(frame, 100, 100, 5, 0).horizontal.track.width > 0);
    CHECK(!scrollbar_layout((uisurface_rect){0, 0, 20, 200}, 900, 900, 0, 0).vertical.track.width);

    area = scrollbar_layout(frame, 100, 800, 0, 0);
    scrollbar bar = area.vertical;
    CHECK(scrollbar_thumb(&bar).y == 20 && scrollbar_thumb(&bar).height == 50);
    double grab;
    CHECK(scrollbar_press(&bar, 300, 30, &grab) == 0 && grab == 10);
    CHECK(scrollbar_drag(&bar, 300, 105, grab) == 300);
    CHECK(scrollbar_drag(&bar, 300, 1000, grab) == 600 && scrollbar_drag(&bar, 300, -50, grab) == 0);
    CHECK(scrollbar_press(&bar, 300, 200, &grab) == 200 && grab < 0);
    CHECK(scrollbar_drag(&bar, 300, 100, grab) == 0);
    bar.offset = 600;
    CHECK(scrollbar_thumb(&bar).y == 170 && scrollbar_press(&bar, 300, 20, &grab) == 400);
}

static void pointer_at(editor *ed, wh_pointer_kind kind, double x, double y)
{
    const wh_pointer pointer = {.kind = kind, .x = x, .y = y};
    editor_pointer(ed, &pointer);
}

static void scrolling(void)
{
    uisurface *surface = uisurface_create();
    CHECK(surface && uisurface_resize(surface, 320, 240, 1) == UISURFACE_OK);
    editor *ed = editor_create("short", 5);
    uisurface_rect vertical, horizontal;
    editor_render(ed, surface);
    editor_scrollbar_areas(ed, &vertical, &horizontal);
    CHECK(!vertical.width && !horizontal.width);

    /* Many lines, with a long one far out of view. */
    char text[2000];
    size_t length = 0;
    for (int i = 0; i < 200; ++i) {
        if (i == 150) {
            memset(text + length, 'w', 100);
            length += 100;
        }
        text[length++] = '\n';
    }
    CHECK(editor_load(ed, text, length));
    editor_render(ed, surface);
    editor_scrollbar_areas(ed, &vertical, &horizontal);
    CHECK(vertical.x == 308 && vertical.height == 228 && horizontal.y == 228 && horizontal.width == 308);
    CHECK(editor_over_scrollbar(ed, 310, 100) && editor_over_scrollbar(ed, 100, 230));
    CHECK(!editor_over_scrollbar(ed, 100, 100));
    CHECK(editor_render(ed, surface) == 0);

    /* Dragging a thumb scrolls and leaves the caret where it was. */
    double x, y, height, moved_x, moved_y;
    CHECK(editor_caret_rect(ed, &x, &y, &height) && y == 0);
    pointer_at(ed, WH_POINTER_DOWN, 314, 5);
    pointer_at(ed, WH_POINTER_DRAG, 314, 60);
    pointer_at(ed, WH_POINTER_UP, 314, 60);
    CHECK(editor_render(ed, surface) > 0);
    CHECK(editor_caret_rect(ed, &moved_x, &moved_y, &height) && moved_y < -500);
    CHECK(editor_document(ed)->selection.cursor == 0);
    pointer_at(ed, WH_POINTER_DOWN, 5, 234);
    pointer_at(ed, WH_POINTER_DRAG, 105, 234);
    pointer_at(ed, WH_POINTER_UP, 105, 234);
    editor_render(ed, surface);
    CHECK(editor_caret_rect(ed, &moved_x, &y, &height) && moved_x < x);
    CHECK(editor_document(ed)->selection.cursor == 0);

    /* The caret is brought inside the text area, clear of the bars. */
    CHECK(editor_command(ed, WH_COMMAND_MOVE_DOCUMENT_END, false));
    editor_render(ed, surface);
    CHECK(editor_caret_rect(ed, &x, &y, &height) && y >= 0 && y + height <= 228 + 0.5);

    /* Removing the long line while it is in view removes its bar. */
    editor_go_to(ed, 151, 1);
    CHECK(editor_command(ed, WH_COMMAND_DELETE_TO_LINE_END, false));
    editor_render(ed, surface);
    editor_render(ed, surface);
    editor_scrollbar_areas(ed, &vertical, &horizontal);
    CHECK(vertical.width && !horizontal.width && vertical.height == 240);

    editor_destroy(ed);

    /* A long line that arrives and goes out of view at once still counts. */
    ed = editor_create("", 0);
    editor_set_read_only(ed, 0xff000000);
    editor_render(ed, surface);
    length = 100;
    memset(text, '=', length);
    for (int i = 0; i < 40; ++i) text[length++] = '\n';
    editor_append(ed, text, length);
    editor_render(ed, surface);
    editor_scrollbar_areas(ed, &vertical, &horizontal);
    CHECK(vertical.width && horizontal.width);
    editor_destroy(ed);
    uisurface_destroy(surface);
}

static void numbers_and_caret(void)
{
    uisurface *surface = uisurface_create();
    CHECK(surface && uisurface_resize(surface, 320, 240, 1) == UISURFACE_OK);
    char text[3000];
    size_t length = 0;
    for (int i = 0; i < 999; ++i) {
        memcpy(text + length, "a\n", 2);
        length += 2;
    }
    length -= 1; /* 999 lines. */
    editor *ed = editor_create(text, length);
    editor_set_focused(ed, true);
    editor_render(ed, surface);
    double x, y, height, numbered_x;
    CHECK(editor_gutter_width(ed) == 0 && editor_caret_rect(ed, &x, &y, &height));

    /* The numbers push the text right, and a click on one goes to its line. */
    editor_set_line_numbers(ed, true);
    CHECK(editor_render(ed, surface) > 0);
    const double gutter = editor_gutter_width(ed);
    CHECK(gutter > 30 && editor_caret_rect(ed, &numbered_x, &y, &height) && numbered_x == x + gutter);
    pointer_at(ed, WH_POINTER_DOWN, 3, 30);
    pointer_at(ed, WH_POINTER_UP, 3, 30);
    CHECK(editor_document(ed)->selection.cursor == 2);
    editor_render(ed, surface);

    /* A fourth digit widens the column. */
    editor_insert(ed, "\n", 1);
    editor_render(ed, surface);
    CHECK(editor_gutter_width(ed) > gutter);

    /* Blinking repaints the caret's row only. */
    editor_set_caret_visible(ed, false);
    CHECK(editor_render(ed, surface) == 1 && editor_render(ed, surface) == 0);
    editor_set_caret_visible(ed, true);
    CHECK(editor_render(ed, surface) == 1);

    /* Moving the caret repaints the two rows whose numbers change colour. */
    CHECK(editor_command(ed, WH_COMMAND_MOVE_DOCUMENT_START, false));
    editor_render(ed, surface);
    CHECK(editor_command(ed, WH_COMMAND_MOVE_DOWN, false));
    CHECK(editor_render(ed, surface) == 2);

    editor_set_line_numbers(ed, false);
    editor_render(ed, surface);
    CHECK(editor_gutter_width(ed) == 0);
    editor_destroy(ed);
    uisurface_destroy(surface);
}

static bool selected(const editor *ed, size_t start, size_t end)
{
    const document *doc = editor_document(ed);
    return doc->selection.anchor == start && doc->selection.cursor == end;
}

static void searching(void)
{
    const char text[] = "let value = Value + value\nvaluevalue\n日本語の値\n";
    editor *ed = editor_create(text, sizeof(text) - 1);
    search *find = search_create();
    uisurface *surface = uisurface_create();
    CHECK(ed && find && surface);
    CHECK(uisurface_resize(surface, 320, 240, 1) == UISURFACE_OK);
    editor_render(ed, surface);

    /* Nothing happens without a query. */
    CHECK(!search_step(find, ed, false) && !search_count(find, editor_document(ed)).counted);

    search_set(find, "value\nignored", false);
    search_status status = search_count(find, editor_document(ed));
    CHECK(status.counted && !status.capped && status.count == 5 && !status.current);
    CHECK(search_from(find, ed, 0) && selected(ed, 4, 9));
    CHECK(search_count(find, editor_document(ed)).current == 1);
    CHECK(search_step(find, ed, false) && selected(ed, 12, 17));
    CHECK(search_step(find, ed, true) && selected(ed, 4, 9));
    /* Both directions go round. */
    CHECK(search_step(find, ed, true) && selected(ed, 31, 36));
    CHECK(search_step(find, ed, false) && selected(ed, 4, 9));

    search_set(find, "Value", true);
    CHECK(search_count(find, editor_document(ed)).count == 1);
    CHECK(search_from(find, ed, 20) && selected(ed, 12, 17));
    search_set(find, "absent", false);
    CHECK(!search_step(find, ed, false) && selected(ed, 12, 17));
    CHECK(search_count(find, editor_document(ed)).count == 0);

    /* Highlighting repaints the lines with matches, and so does removing it. */
    editor_select(ed, 0, 0);
    editor_render(ed, surface);
    editor_set_search(ed, "value", 5, 0);
    CHECK(editor_render(ed, surface) == 2);
    CHECK(editor_render(ed, surface) == 0);
    editor_set_search(ed, NULL, 0, 0);
    CHECK(editor_render(ed, surface) == 2);

    /* The first replace only goes to a match, the next one replaces it. */
    search_set(find, "value", true);
    CHECK(!search_replace(find, ed, "n") && selected(ed, 4, 9));
    CHECK(search_replace(find, ed, "n\nignored"));
    CHECK(text_is(ed, "let n = Value + value\nvaluevalue\n日本語の値\n"));
    CHECK(selected(ed, 16, 21));
    CHECK(editor_undo(ed));
    CHECK(text_is(ed, text));

    /* A replacement containing the query is not found again at once. */
    CHECK(search_from(find, ed, 0));
    CHECK(search_replace(find, ed, "value_value"));
    CHECK(selected(ed, 26, 31));
    CHECK(editor_undo(ed));

    /* Replacing everything is one undo step, and the caret stays near. */
    editor_select(ed, 26, 26);
    CHECK(search_replace_all(find, ed, "数") == 4);
    CHECK(text_is(ed, "let 数 = Value + 数\n数数\n日本語の値\n"));
    CHECK(editor_document(ed)->selection.cursor == 25); /* After the one the caret was at. */
    CHECK(editor_undo(ed));
    CHECK(text_is(ed, text));
    CHECK(editor_redo(ed));
    CHECK(editor_undo(ed));

    search_set(find, "値", false);
    CHECK(search_from(find, ed, 0) && search_replace_all(find, ed, "") == 1);
    CHECK(text_is(ed, "let value = Value + value\nvaluevalue\n日本語の\n"));

    uisurface_destroy(surface);
    search_destroy(find);
    editor_destroy(ed);
}

static void styles(void)
{
    char text[400];
    for (int i = 0; i < 200; ++i) memcpy(text + 2 * i, "a\n", 2);
    editor *ed = editor_create(text, sizeof(text));
    uisurface *surface = uisurface_create();
    CHECK(ed && surface && uisurface_resize(surface, 320, 240, 1) == UISURFACE_OK);
    editor_set_focused(ed, true);
    editor_go_to(ed, 100, 1);
    CHECK(editor_render(ed, surface) > 0);
    double x, y, height, new_x, new_y, new_height;
    CHECK(editor_caret_rect(ed, &x, &y, &height) && height == 24);

    editor_style style = {.font = {.size = 20, .line_height = 2, .proportional = true},
                          .background = 0xffffffff, .foreground = 0xff000000,
                          .selection = 0xffb6d7ff, .caret = 0xff0000ff};
    CHECK(editor_set_style(ed, &style));
    const size_t painted = editor_render(ed, surface);
    CHECK(painted > 0 && painted < 12); /* Everything, in taller rows. */
    CHECK(editor_caret_rect(ed, &new_x, &new_y, &new_height) && new_height == 40);
    /* The same line stays at the top, so the caret keeps its row. */
    CHECK(new_y / new_height - y / height < 1.5 && y / height - new_y / new_height < 1.5);
    uisurface_image image;
    CHECK(uisurface_get_image(surface, &image));
    CHECK(image.rgba[0] == 255 && image.rgba[1] == 255 && image.rgba[2] == 255);

    /* An unknown family falls back to the system's font. */
    style.font = (tl_style){.family = "No Such Family", .size = 12};
    CHECK(editor_set_style(ed, &style) && editor_render(ed, surface) > 0);
    CHECK(!editor_set_style(ed, &(editor_style){0}));
    CHECK(editor_render(ed, surface) == 0);

    for (int fixed = 0; fixed < 2; ++fixed) {
        size_t count;
        char **families = tl_families(fixed, &count);
        CHECK(families && count > 0);
#ifdef _WIN32
        const char *const known = "Consolas"; /* A fixed pitch font every Windows has. */
#else
        const char *const known = "Menlo";
#endif
        bool menlo = false;
        for (size_t i = 0; i < count; ++i) menlo |= !strcmp(families[i], known);
        CHECK(menlo == (fixed == 1));
        tl_families_free(families, count);
    }
    uisurface_destroy(surface);
    editor_destroy(ed);
}

/* Drags from one text offset to another with a button and modifiers. */
static void drag_between(editor *ed, uisurface *surface, size_t from, size_t to, wh_pointer_button button,
                         unsigned modifiers)
{
    double x[2], y[2], height;
    const size_t at[2] = {from, to};
    for (int i = 0; i < 2; ++i) {
        editor_select(ed, at[i], at[i]);
        editor_render(ed, surface);
        CHECK(editor_caret_rect(ed, &x[i], &y[i], &height));
    }
    wh_pointer pointer = {.kind = WH_POINTER_DOWN, .x = x[0], .y = y[0] + height / 2, .button = button,
                          .modifiers = modifiers};
    editor_pointer(ed, &pointer);
    pointer.kind = WH_POINTER_DRAG;
    pointer.x = x[1];
    pointer.y = y[1] + height / 2;
    editor_pointer(ed, &pointer);
    pointer.kind = WH_POINTER_UP;
    editor_pointer(ed, &pointer);
    editor_render(ed, surface);
}

static bool selection_is(const editor *ed, const char *expected)
{
    char *text = editor_copy_selection(ed);
    const bool same = expected ? text && !strcmp(text, expected) : !text;
    free(text);
    return same;
}

static void columns(void)
{
    /* Offsets of the lines: 0, 7, 10 and 11. */
    static const char original[] = "abcdef\nab\n\nabcdefgh\n";
    editor *ed = editor_create(original, strlen(original));
    uisurface *surface = uisurface_create();
    CHECK(ed && surface && uisurface_resize(surface, 400, 200, 1) == UISURFACE_OK);
    editor_set_focused(ed, true);
    editor_render(ed, surface);

    /* The middle button selects a rectangle, leaving out the empty line, which
     * ends before it. */
    drag_between(ed, surface, 1, 14, WH_BUTTON_MIDDLE, 0);
    CHECK(editor_multiple(ed) && selection_is(ed, "bc\nb\nbc"));
    CHECK(editor_document(ed)->selection.anchor == 12 && editor_document(ed)->selection.cursor == 14);
    editor_insert(ed, "X", 1);
    CHECK(text_is(ed, "aXdef\naX\n\naXdefgh\n") && editor_multiple(ed) && !selection_is(ed, "X"));
    CHECK(editor_undo(ed) && text_is(ed, original) && !editor_multiple(ed));

    /* Dragging upwards leaves the primary caret where the pointer is. */
    drag_between(ed, surface, 14, 1, WH_BUTTON_MIDDLE, 0);
    CHECK(editor_document(ed)->selection.cursor == 1 && selection_is(ed, "bc\nb\nbc"));

    /* Alt with the primary button does the same. With no width it makes carets. */
    drag_between(ed, surface, 2, 13, WH_BUTTON_PRIMARY, WH_MOD_ALT);
    CHECK(editor_multiple(ed) && selection_is(ed, NULL));
    /* Blinking repaints the rows with carets. */
    editor_set_caret_visible(ed, false);
    CHECK(editor_render(ed, surface) == 3);
    editor_set_caret_visible(ed, true);
    CHECK(editor_render(ed, surface) == 3);
    CHECK(editor_command(ed, WH_COMMAND_DELETE_BACKWARD, false));
    CHECK(text_is(ed, "acdef\na\n\nacdefgh\n"));
    CHECK(editor_undo(ed) && text_is(ed, original));

    /* Movement, extension and text apply to every caret. */
    drag_between(ed, surface, 2, 13, WH_BUTTON_MIDDLE, 0);
    CHECK(editor_command(ed, WH_COMMAND_MOVE_LINE_END, false) && editor_multiple(ed));
    editor_insert(ed, ";", 1);
    CHECK(text_is(ed, "abcdef;\nab;\n\nabcdefgh;\n"));
    CHECK(editor_command(ed, WH_COMMAND_MOVE_LEFT, true) && selection_is(ed, ";\n;\n;"));
    editor_delete_selection(ed);
    CHECK(text_is(ed, original) && editor_multiple(ed));

    /* A paste with one line for each caret is spread, others are repeated. */
    editor_paste(ed, "1\r\n2\r\n3\r\n");
    CHECK(text_is(ed, "abcdef1\nab2\n\nabcdefgh3\n"));
    editor_paste(ed, "zz");
    CHECK(text_is(ed, "abcdef1zz\nab2zz\n\nabcdefgh3zz\n"));
    CHECK(editor_command(ed, WH_COMMAND_CANCEL, false) && !editor_multiple(ed));
    CHECK(!editor_command(ed, WH_COMMAND_CANCEL, false));
    CHECK(editor_load(ed, original, strlen(original)));

    /* A new line keeps each line's indentation. */
    CHECK(editor_load(ed, "  ab\n    cd\n", 12));
    drag_between(ed, surface, 4, 11, WH_BUTTON_MIDDLE, 0);
    CHECK(editor_command(ed, WH_COMMAND_MOVE_LINE_END, false));
    CHECK(editor_command(ed, WH_COMMAND_NEWLINE, false));
    CHECK(text_is(ed, "  ab\n  \n    cd\n    \n"));

    /* A composition shows at the primary caret and commits to all. */
    CHECK(editor_load(ed, original, strlen(original)));
    drag_between(ed, surface, 1, 14, WH_BUTTON_MIDDLE, 0);
    const ime_client client = editor_ime_client(ed);
    const char reading[] = "にほん";
    const ime_edit mark = {.type = IME_EDIT_SET_PREEDIT, .data.preedit = {
        .text = {reading, sizeof(reading) - 1}, .replacement = {12, 14},
        .selection = {sizeof(reading) - 1, sizeof(reading) - 1}, .selection_visible = 1}};
    const ime_transaction compose = {editor_document(ed)->revision, &mark, 1};
    uint64_t revision;
    CHECK(client.apply_transaction(client.userdata, &compose, &revision) == IME_OK);
    CHECK(editor_multiple(ed) && text_is(ed, original));
    editor_render(ed, surface);
    const ime_edit commit[] = {
        {.type = IME_EDIT_REPLACE, .data.replace = {{12, 14}, {"日本", strlen("日本")}}},
        {.type = IME_EDIT_CLEAR_PREEDIT},
        {.type = IME_EDIT_SET_SELECTION, .data.selection = {12 + strlen("日本"), 12 + strlen("日本")}}};
    const ime_transaction confirm = {editor_document(ed)->revision, commit, 3};
    CHECK(client.apply_transaction(client.userdata, &confirm, &revision) == IME_OK);
    CHECK(text_is(ed, "a日本def\na日本\n\na日本defgh\n") && editor_multiple(ed));
    CHECK(!editor_document(ed)->composing && revision == editor_document(ed)->revision);
    CHECK(editor_undo(ed) && text_is(ed, original));

    /* Carets that meet become one, and anything else keeps only the primary. */
    drag_between(ed, surface, 2, 13, WH_BUTTON_MIDDLE, 0);
    CHECK(editor_command(ed, WH_COMMAND_MOVE_DOCUMENT_START, false) && !editor_multiple(ed));
    drag_between(ed, surface, 2, 13, WH_BUTTON_MIDDLE, 0);
    editor_select(ed, 13, 13);
    CHECK(!editor_multiple(ed));
    drag_between(ed, surface, 2, 13, WH_BUTTON_MIDDLE, 0);
    drag_between(ed, surface, 1, 3, WH_BUTTON_PRIMARY, 0);
    CHECK(!editor_multiple(ed) && selection_is(ed, "bc"));

    editor_destroy(ed);
    uisurface_destroy(surface);
}

/* Clicks a number of times on the character after an offset. */
static void click_on(editor *ed, uisurface *surface, size_t offset, int clicks, size_t drag_to)
{
    double x, y, height, end_x = 0, end_y = 0;
    if (drag_to != SIZE_MAX) {
        editor_select(ed, drag_to, drag_to);
        editor_render(ed, surface);
        CHECK(editor_caret_rect(ed, &end_x, &end_y, &height));
    }
    editor_select(ed, offset, offset);
    editor_render(ed, surface);
    CHECK(editor_caret_rect(ed, &x, &y, &height));
    wh_pointer pointer = {.kind = WH_POINTER_DOWN, .x = x + 2, .y = y + height / 2, .click_count = clicks};
    editor_pointer(ed, &pointer);
    if (drag_to != SIZE_MAX) {
        pointer.kind = WH_POINTER_DRAG;
        pointer.x = end_x + 2;
        pointer.y = end_y + height / 2;
        editor_pointer(ed, &pointer);
    }
    pointer.kind = WH_POINTER_UP;
    editor_pointer(ed, &pointer);
}

static void load(editor *ed, uisurface *surface, const char *text)
{
    CHECK(editor_load(ed, text, strlen(text)));
    editor_render(ed, surface);
}

static bool selected_is(const editor *ed, size_t anchor, size_t cursor)
{
    const ime_selection selection = editor_document(ed)->selection;
    return selection.anchor == anchor && selection.cursor == cursor;
}

/* Everything in quotes counts as a string. */
static bool in_quotes(void *context, size_t offset)
{
    char *text = editor_copy_text(context, &(size_t){0});
    bool inside = false;
    for (size_t i = 0; text && i < offset; ++i) inside ^= text[i] == '"';
    free(text);
    return inside;
}

static void conveniences(void)
{
    editor *ed = editor_create("", 0);
    uisurface *surface = uisurface_create();
    CHECK(ed && surface && uisurface_resize(surface, 600, 400, 1) == UISURFACE_OK);
    editor_set_focused(ed, true);

    /* Two clicks select a word, a run of marks or of spaces; three a line. */
    load(ed, surface, "let value = add(1)\nsecond line\nlast");
    click_on(ed, surface, 6, 2, SIZE_MAX);
    CHECK(selected_is(ed, 4, 9));
    click_on(ed, surface, 8, 2, SIZE_MAX); /* The last character of the word. */
    CHECK(selected_is(ed, 4, 9));
    click_on(ed, surface, 3, 2, SIZE_MAX);
    CHECK(selected_is(ed, 3, 4));
    click_on(ed, surface, 6, 3, SIZE_MAX);
    CHECK(selected_is(ed, 0, 19));
    click_on(ed, surface, 33, 3, SIZE_MAX); /* The last line has no break. */
    CHECK(selected_is(ed, 31, 35));
    click_on(ed, surface, 6, 2, 13); /* Dragging extends by words, */
    CHECK(selected_is(ed, 4, 15));
    click_on(ed, surface, 13, 2, 6); /* either way, */
    CHECK(selected_is(ed, 15, 4));
    click_on(ed, surface, 21, 3, 2); /* or by lines. */
    CHECK(selected_is(ed, 31, 0));

    /* Indentation, from the menu and from Tab and Shift+Tab. */
    load(ed, surface, "a\n\n  b\nc\n");
    editor_select(ed, 0, 7); /* Ends at the start of the line of c. */
    CHECK(editor_command(ed, WH_COMMAND_TAB, false));
    CHECK(text_is(ed, "    a\n\n      b\nc\n") && selected_is(ed, 0, 15));
    CHECK(editor_command(ed, WH_COMMAND_BACKTAB, false));
    CHECK(text_is(ed, "a\n\n  b\nc\n") && selected_is(ed, 0, 7));
    CHECK(editor_command(ed, WH_COMMAND_BACKTAB, false));
    CHECK(text_is(ed, "a\n\nb\nc\n"));
    CHECK(editor_undo(ed) && text_is(ed, "a\n\n  b\nc\n"));
    editor_select(ed, 0, 0);
    CHECK(editor_command(ed, WH_COMMAND_TAB, false) && text_is(ed, "    a\n\n  b\nc\n"));

    /* The number of spaces is a setting. Values out of range are ignored. */
    load(ed, surface, "a\n  b");
    editor_set_indent(ed, 2);
    editor_set_indent(ed, 0);
    editor_set_indent(ed, 9);
    editor_select(ed, 0, 5);
    CHECK(editor_command(ed, WH_COMMAND_TAB, false) && text_is(ed, "  a\n    b"));
    CHECK(editor_command(ed, WH_COMMAND_BACKTAB, false) && text_is(ed, "a\n  b"));
    editor_select(ed, 1, 1);
    CHECK(editor_command(ed, WH_COMMAND_TAB, false) && text_is(ed, "a  \n  b"));
    editor_set_indent(ed, 8);
    editor_select(ed, 0, 0);
    editor_lines(ed, EDITOR_INDENT);
    CHECK(text_is(ed, "        a  \n  b"));
    editor_lines(ed, EDITOR_OUTDENT);
    CHECK(text_is(ed, "a  \n  b"));
    editor_set_indent(ed, 4);

    /* Comments go in one column and come off together, as one step each. */
    load(ed, surface, "  one\n\n    two\n");
    editor_select(ed, 0, 15);
    editor_lines(ed, EDITOR_COMMENT);
    CHECK(text_is(ed, "  // one\n\n  //   two\n"));
    editor_lines(ed, EDITOR_COMMENT);
    CHECK(text_is(ed, "  one\n\n    two\n"));
    CHECK(editor_undo(ed) && text_is(ed, "  // one\n\n  //   two\n"));
    CHECK(editor_undo(ed) && text_is(ed, "  one\n\n    two\n"));
    load(ed, surface, "  word\n"); /* A selected word stays the selection. */
    editor_select(ed, 2, 6);
    editor_lines(ed, EDITOR_COMMENT);
    CHECK(text_is(ed, "  // word\n") && selected_is(ed, 5, 9));
    editor_lines(ed, EDITOR_COMMENT);
    CHECK(selected_is(ed, 2, 6));
    load(ed, surface, "//a\nb\n");
    editor_select(ed, 0, 5);
    editor_lines(ed, EDITOR_COMMENT);
    CHECK(text_is(ed, "// //a\n// b\n"));
    load(ed, surface, "x\n\ny");
    editor_select(ed, 2, 2); /* A caret on a blank line starts a comment. */
    editor_lines(ed, EDITOR_COMMENT);
    CHECK(text_is(ed, "x\n// \ny") && selected_is(ed, 5, 5));

    /* Moving and copying lines carry the selection, also at the last line. */
    load(ed, surface, "one\ntwo\nthree");
    editor_select(ed, 5, 5);
    editor_lines(ed, EDITOR_MOVE_UP);
    CHECK(text_is(ed, "two\none\nthree") && selected_is(ed, 1, 1));
    editor_lines(ed, EDITOR_MOVE_UP);
    CHECK(text_is(ed, "two\none\nthree"));
    editor_lines(ed, EDITOR_MOVE_DOWN);
    editor_lines(ed, EDITOR_MOVE_DOWN);
    CHECK(text_is(ed, "one\nthree\ntwo") && selected_is(ed, 11, 11));
    editor_lines(ed, EDITOR_MOVE_DOWN);
    CHECK(text_is(ed, "one\nthree\ntwo"));
    CHECK(editor_undo(ed) && text_is(ed, "one\ntwo\nthree"));
    editor_select(ed, 1, 6);
    editor_lines(ed, EDITOR_COPY_DOWN);
    CHECK(text_is(ed, "one\ntwo\none\ntwo\nthree") && selected_is(ed, 9, 14));
    editor_lines(ed, EDITOR_COPY_UP);
    CHECK(text_is(ed, "one\ntwo\none\ntwo\none\ntwo\nthree") && selected_is(ed, 9, 14));
    load(ed, surface, "a\nb");
    editor_select(ed, 0, 2); /* The line break selected with a. */
    editor_lines(ed, EDITOR_MOVE_DOWN);
    CHECK(text_is(ed, "b\na"));

    /* A word is selected first, then its other whole occurrences are added. */
    load(ed, surface, "ab abc ab\nab");
    editor_select(ed, 1, 1);
    editor_add_occurrence(ed);
    CHECK(selected_is(ed, 0, 2) && !editor_multiple(ed));
    editor_add_occurrence(ed);
    CHECK(selected_is(ed, 7, 9) && editor_multiple(ed));
    editor_add_occurrence(ed);
    editor_add_occurrence(ed); /* There is no other. */
    CHECK(selected_is(ed, 10, 12) && selection_is(ed, "ab\nab\nab"));
    editor_insert(ed, "x", 1);
    CHECK(text_is(ed, "x abc x\nx"));
    /* A selection made otherwise matches inside words, going round. */
    load(ed, surface, "ab abc ab");
    editor_select(ed, 7, 9);
    editor_add_occurrence(ed);
    editor_add_occurrence(ed);
    CHECK(selection_is(ed, "ab\nab\nab") && selected_is(ed, 3, 5));
    /* Line operations work on every caret's line. */
    load(ed, surface, "k = 1\nk = 2\n");
    editor_select(ed, 0, 1);
    editor_add_occurrence(ed);
    editor_lines(ed, EDITOR_COMMENT);
    CHECK(text_is(ed, "// k = 1\n// k = 2\n") && editor_multiple(ed));

    /* The bracket after the caret, else before it, and its partner. */
    size_t first, second;
    load(ed, surface, "f(a[1], \")\")\n{\n}");
    editor_set_quoted(ed, in_quotes, ed);
    editor_select(ed, 1, 1);
    CHECK(editor_bracket_pair(ed, &first, &second) && first == 1 && second == 11);
    editor_select(ed, 12, 12);
    CHECK(editor_bracket_pair(ed, &first, &second) && first == 11 && second == 1);
    editor_select(ed, 6, 6);
    CHECK(editor_bracket_pair(ed, &first, &second) && first == 5 && second == 3);
    editor_select(ed, 9, 9); /* A bracket in a string does not count. */
    CHECK(!editor_bracket_pair(ed, &first, &second));
    editor_select(ed, 13, 13);
    CHECK(editor_bracket_pair(ed, &first, &second) && first == 13 && second == 15);
    editor_render(ed, surface);
    CHECK(editor_render(ed, surface) == 0);
    editor_select(ed, 0, 0);
    CHECK(!editor_bracket_pair(ed, &first, &second));
    load(ed, surface, "(");
    CHECK(!editor_bracket_pair(ed, &first, &second));

    /* With the compiler's lexer, comments and character literals are skipped. */
    highlight *colors = highlight_create(ed);
    if (colors) {
        load(ed, surface, "g('(', /* ) */ 1) // )\n");
        editor_set_quoted(ed, highlight_quoted, colors);
        editor_select(ed, 1, 1);
        CHECK(editor_bracket_pair(ed, &first, &second) && first == 1 && second == 16);
        editor_select(ed, 21, 21);
        CHECK(!editor_bracket_pair(ed, &first, &second));
        editor_set_quoted(ed, NULL, NULL);
        highlight_destroy(colors);
    }

    editor_destroy(ed);
    uisurface_destroy(surface);
}

static void reformatting(void)
{
    const char loose[] = "fn main()->Int{\n  let   y=1   \n  y\n}   \n\n\n";
    const char tidy[] = "fn main() -> Int {\n  let y = 1\n  y\n}\n";
    editor *ed = editor_create(loose, strlen(loose));
    CHECK(ed);
    editor_select(ed, 24, 25); /* The y of the second line. */
    CHECK(editor_reformat(ed, tidy, strlen(tidy)) && text_is(ed, tidy));
    CHECK(selected_is(ed, 25, 26) && tidy[25] == 'y');
    CHECK(editor_undo(ed) && text_is(ed, loose));
    CHECK(editor_reformat(ed, loose, strlen(loose)) && text_is(ed, loose));
    /* Every caret keeps its word. */
    CHECK(editor_load(ed, "k  =1\nk  =2\n", 12));
    editor_select(ed, 0, 1);
    editor_add_occurrence(ed);
    CHECK(editor_multiple(ed));
    CHECK(editor_reformat(ed, "k = 1\nk = 2\n", 12) && text_is(ed, "k = 1\nk = 2\n"));
    CHECK(editor_multiple(ed) && selection_is(ed, "k\nk"));
    /* Other differences than blanks are taken over too. */
    CHECK(editor_reformat(ed, "a = 10\n(b)\n", 11) && text_is(ed, "a = 10\n(b)\n"));
    CHECK(editor_reformat(ed, "", 0) && text_is(ed, ""));
    CHECK(editor_reformat(ed, "x\n", 2) && text_is(ed, "x\n"));
    CHECK(editor_reformat(ed, "x\ny", 3) && text_is(ed, "x\ny"));
    CHECK(editor_reformat(ed, "x", 1) && text_is(ed, "x"));
    editor_destroy(ed);
}

/* Types a line break with the caret at an offset of the text, and tells where it ended up. */
static bool broken(editor *ed, const char *before, size_t at, const char *after, size_t caret)
{
    if (!editor_load(ed, before, strlen(before))) return false;
    editor_select(ed, at, at);
    return editor_command(ed, WH_COMMAND_NEWLINE, false) && text_is(ed, after) &&
           selected_is(ed, caret, caret);
}

static void line_breaks(void)
{
    editor *ed = editor_create("", 0);
    CHECK(ed);
    editor_set_indent(ed, 4);
    /* After an opening bracket, one level deeper than the line. */
    CHECK(broken(ed, "fn f() {", 8, "fn f() {\n    ", 13));
    CHECK(broken(ed, "  g(", 4, "  g(\n      ", 11));
    CHECK(broken(ed, "a = [  ", 7, "a = [  \n    ", 12));           /* Spaces before the caret do not matter. */
    /* Between a pair: the caret on an indented line, the closing bracket under the first. */
    CHECK(broken(ed, "fn f() {}", 8, "fn f() {\n    \n}", 13));
    CHECK(broken(ed, "  x({})", 5, "  x({\n      \n  })", 12));
    /* Another bracket, or text, between them is not a pair. */
    CHECK(broken(ed, "(]", 1, "(\n    ]", 6));
    /* Before a closing bracket, the indentation of the line that opened it. */
    CHECK(broken(ed, "  f(a,\n      b)", 14, "  f(a,\n      b\n  )", 17));
    CHECK(broken(ed, "x = {\n    y }", 12, "x = {\n    y \n}", 13));
    /* No bracket, as before: the same indentation. */
    CHECK(broken(ed, "    let y = 1", 13, "    let y = 1\n    ", 18));
    /* A line indented with tabs goes deeper by a tab. */
    CHECK(broken(ed, "\tf(", 3, "\tf(\n\t\t", 6));
    /* A selection is replaced by the break. */
    CHECK(editor_load(ed, "f(abc)", 6));
    editor_select(ed, 2, 5);
    CHECK(editor_command(ed, WH_COMMAND_NEWLINE, false) && text_is(ed, "f(\n    \n)"));
    /* With auto indent off, only the indentation of the line is kept. */
    editor_set_auto_indent(ed, false);
    CHECK(broken(ed, "fn f() {", 8, "fn f() {\n", 9));
    CHECK(broken(ed, "  g(", 4, "  g(\n  ", 7));
    CHECK(broken(ed, "fn f() {}", 8, "fn f() {\n}", 9));
    editor_set_auto_indent(ed, true);
    /* Every caret breaks by its own brackets. */
    CHECK(editor_load(ed, "a(\n  b(", 7));
    editor_select(ed, 2, 2);
    CHECK(editor_command(ed, WH_COMMAND_NEWLINE, false) && text_is(ed, "a(\n    \n  b("));
    editor_destroy(ed);
}

int main(void)
{
    line_breaks();
    reformatting();
    conveniences();
    columns();
    bar_geometry();
    scrolling();
    numbers_and_caret();
    searching();
    styles();
    applying_edits();
    panel_operations();
    colours();
    /* Seeds that once found mismatches. */
    for (unsigned seed = 7; seed <= 10; ++seed) incremental_colours(seed);
    visible_view();
    history_and_clipboard();
    editor *ed = editor_create("ab\n日本語の行\n", strlen("ab\n日本語の行\n"));
    CHECK(ed);
    uisurface *surface = uisurface_create();
    CHECK(surface && uisurface_resize(surface, 320, 120, 2) == UISURFACE_OK);
    editor_set_focused(ed, true);

    /* The first frame paints every row, an unchanged frame paints none. */
    const size_t rows = editor_render(ed, surface);
    CHECK(rows >= 5 && bright_pixels(surface) > 100);
    CHECK(editor_render(ed, surface) == 0);

    /* A composition repaints its row only and leaves the document alone. */
    const ime_client client = editor_ime_client(ed);
    CHECK(editor_command(ed, WH_COMMAND_MOVE_LINE_END, false));
    CHECK(editor_render(ed, surface) == 1);
    const char reading[] = "にほん";
    const ime_edit mark = {.type = IME_EDIT_SET_PREEDIT, .data.preedit = {
        .text = {reading, sizeof(reading) - 1}, .replacement = {2, 2},
        .selection = {sizeof(reading) - 1, sizeof(reading) - 1}, .selection_visible = 1}};
    const ime_transaction compose = {editor_document(ed)->revision, &mark, 1};
    uint64_t revision;
    CHECK(client.apply_transaction(client.userdata, &compose, &revision) == IME_OK);
    CHECK(text_is(ed, "ab\n日本語の行\n"));
    CHECK(editor_render(ed, surface) == 1);

    /* Candidate positions follow the visible text. */
    ime_range actual;
    ime_rect first, last;
    CHECK(client.get_text_rect(client.userdata, (ime_range){2, 2}, &actual, &first) == IME_OK);
    CHECK(client.get_text_rect(client.userdata, (ime_range){11, 11}, &actual, &last) == IME_OK);
    CHECK(last.x > first.x && last.y == first.y && first.height > 0);
    uint64_t offset;
    CHECK(client.hit_test(client.userdata, (ime_point){last.x, last.y + 1}, &offset) == IME_OK && offset == 11);

    /* Commit, then delete one composed character at a time. */
    const char committed[] = "日本👨‍👩‍👧";
    const ime_edit commit[] = {
        {.type = IME_EDIT_CLEAR_PREEDIT},
        {.type = IME_EDIT_REPLACE, .data.replace = {{2, 2}, {committed, sizeof(committed) - 1}}},
        {.type = IME_EDIT_SET_SELECTION, .data.selection = {2 + sizeof(committed) - 1, 2 + sizeof(committed) - 1}},
    };
    const ime_transaction finish = {editor_document(ed)->revision, commit, 3};
    CHECK(client.apply_transaction(client.userdata, &finish, &revision) == IME_OK);
    CHECK(text_is(ed, "ab日本👨‍👩‍👧\n日本語の行\n"));
    CHECK(editor_command(ed, WH_COMMAND_DELETE_BACKWARD, false));
    CHECK(text_is(ed, "ab日本\n日本語の行\n"));

    /* A stale transaction is refused. */
    CHECK(client.apply_transaction(client.userdata, &compose, &revision) == IME_STALE);

    /* Vertical movement lands on a character boundary. */
    CHECK(editor_command(ed, WH_COMMAND_MOVE_DOWN, false));
    const size_t cursor = (size_t)editor_document(ed)->selection.cursor;
    CHECK(cursor > 9 && (cursor - 9) % 3 == 0);
    CHECK(editor_command(ed, WH_COMMAND_SELECT_ALL, false));
    editor_insert(ed, "x", 1);
    CHECK(text_is(ed, "x"));
    CHECK(editor_render(ed, surface) > 0);

    uisurface_destroy(surface);
    editor_destroy(ed);
    return EXIT_SUCCESS;
}
