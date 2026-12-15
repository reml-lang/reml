#include "editor.h"
#include "scrollbar.h"

#include <ctype.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { LINE_CACHE = 256, TAB_SPACES = 4, TAB_SPACES_MAX = 8, MAX_SPANS = 512, MEASURE_LIMIT = 20000, COLUMN_LINES = 5000,
       BRACKET_REACH = 32 * 1024 };

/* What a drag extends by, after one, two or three clicks. */
enum { BY_CHARACTER, BY_WORD, BY_LINE };

/* Which scroll bar the pointer is dragging. */
enum { NO_BAR, VERTICAL_BAR, HORIZONTAL_BAR };

static const float FONT_SIZE = 15, PADDING = 14, NUMBER_MARGIN = 10;
static const uint32_t BACKGROUND = 0xff1e1f22, FOREGROUND = 0xffdfe1e5, SELECTION = 0xff2f4f7f,
                      CARET = 0xff9cc3ff, NUMBERS = 0xff6b7078, FOUND = 0xff5c4a16;

typedef struct {
    char *text;
    size_t length;
    tl_line *line;
} cached_line;

/* A selection among several, in committed offsets. */
typedef struct {
    size_t anchor, cursor;
    double goal;           /* Column kept across vertical movement, or -1. */
    bool primary;
} caret;

/* Everything that affects a screen row's pixels besides its text. */
typedef struct {
    float selection_left, selection_right;
    float mark_left, mark_right, target_left, target_right;
    float caret, caret_right; /* The caret, and where the character under it ends. */
    uint32_t shape;
    uint32_t colors;       /* A hash of the highlight spans. */
    uint32_t marks;        /* A hash of the underlines. */
    uint32_t number;       /* The line number shown, or 0. */
    uint32_t current;      /* The caret is on this line. */
    uint32_t found;        /* A hash of the search matches. */
    uint32_t others;       /* A hash of the other selections and carets. */
    float pair[4];         /* Boxes around matching brackets: left and right. */
} row_style;

typedef struct {
    char *text;
    size_t length;
    row_style style;
} screen_row;

static const char indentation[TAB_SPACES_MAX + 1] = "        ";

struct editor {
    document doc;
    tl_engine *fonts;
    dr_context *draw;

    cached_line cache[LINE_CACHE];
    char *scratch;         /* The line being looked up. */
    size_t scratch_size;

    double width, height, scroll, scroll_x;
    double left, top, frame_width, frame_height;
    double row_left, row_width;
    /* The longest line known, which sets the horizontal extent. */
    double widest;
    size_t widest_line;
    bool measure_all;
    scroll_area bars, painted;
    int bar_drag;
    double bar_grab;
    bool line_numbers, caret_hidden;
    int caret_shape;           /* editor_caret_shape */
    size_t indent;         /* Spaces that Tab and indenting put in. */
    bool auto_indent;      /* A line break indents by the brackets around it. */
    double gutter, row_gutter; /* The width of the line number column. */
    int digits;                /* What that width was measured for. */
    double digits_width;
    uint32_t number_color, found_color;
    char *needle;
    size_t needle_length;
    unsigned needle_flags;
    editor_mark *marks;
    size_t mark_count;
    bool read_only;
    uint32_t background, foreground, selection_color, caret_color;
    editor_highlighter highlighter;
    void *highlighter_context;
    dr_span spans[MAX_SPANS];
    double row_top, row_view;
    double goal_x;         /* Column kept across vertical movement. */
    bool has_goal, focused, reveal_caret, dragging;

    /* The selections besides the document's, in order. Any other change to the
     * document leaves them behind by moving its revision on. */
    caret *others;
    size_t other_count;
    uint64_t others_revision;
    int unit;                  /* What the drag extends by, */
    ime_range unit_from;       /* starting at this. */
    uint64_t word_revision;    /* While a selected word is the one searched for. */
    bool (*quoted)(void *context, size_t offset); /* Text brackets are ignored in. */
    void *quoted_context;
    size_t pair[2];            /* Matching brackets by the caret, or SIZE_MAX. */
    uint64_t pair_revision;
    bool column_drag;      /* The pointer is selecting a rectangle, */
    size_t column_line;    /* from this line */
    double column_x;       /* and this distance into the text. */

    screen_row *rows;
    size_t row_count;
    double row_offset;     /* Pixel scroll within the first row. */
    double row_scroll_x;
    uint64_t generation;
    uint8_t *pixels;
    size_t pixels_size;

    void (*ime_edited)(void *context);
    void *ime_edited_context;
};

static ime_range sorted(ime_selection selection)
{
    return selection.anchor <= selection.cursor ? (ime_range){selection.anchor, selection.cursor}
                                                : (ime_range){selection.cursor, selection.anchor};
}

static size_t extra_count(const editor *ed)
{
    return ed->others_revision == ed->doc.revision ? ed->other_count : 0;
}

static size_t line_count(const editor *ed) { return doc_line_count(&ed->doc); }
static size_t line_start(const editor *ed, size_t line) { return doc_line_start(&ed->doc, line); }
static size_t line_end(const editor *ed, size_t line) { return doc_line_end(&ed->doc, line); }
static size_t line_of(const editor *ed, size_t offset) { return doc_line_of(&ed->doc, offset); }

/* A line's bytes, valid until the next call. */
static const char *line_text(editor *ed, size_t index, size_t *length)
{
    const size_t start = line_start(ed, index);
    *length = line_end(ed, index) - start;
    if (*length + 1 > ed->scratch_size) {
        char *scratch = realloc(ed->scratch, (*length + 1) * 2);
        if (!scratch) abort();
        ed->scratch = scratch;
        ed->scratch_size = (*length + 1) * 2;
    }
    doc_visible_copy(&ed->doc, start, start + *length, ed->scratch);
    return ed->scratch;
}

/* Reshapes only when the line's bytes differ from the cached entry. */
static const tl_line *shaped(editor *ed, size_t index)
{
    cached_line *entry = &ed->cache[index % LINE_CACHE];
    size_t length;
    const char *text = line_text(ed, index, &length);
    if (entry->line && entry->length == length && !memcmp(entry->text, text, length)) return entry->line;
    tl_line_destroy(entry->line);
    free(entry->text);
    entry->text = malloc(length + 1);
    if (!entry->text) abort();
    memcpy(entry->text, text, length);
    entry->length = length;
    entry->line = tl_line_create(ed->fonts, text, length);
    if (!entry->line) abort();
    return entry->line;
}

static double line_height(const editor *ed) { return tl_engine_metrics(ed->fonts).line_height; }

/* The cursor as an offset within the visible text. */
static size_t visible_cursor(const editor *ed)
{
    return ed->doc.composing ? (size_t)(ed->doc.replacement.start + ed->doc.preedit_selection.cursor)
                             : (size_t)ed->doc.selection.cursor;
}

/* Where the text of a line starts, from the left of the frame. */
static double origin(const editor *ed) { return ed->gutter + PADDING - ed->scroll_x; }

/* Room for the largest line number, and at least three digits so that it does
 * not move while a short file grows. */
static double gutter_width(editor *ed)
{
    if (!ed->line_numbers) return 0;
    int digits = 1;
    for (size_t lines = line_count(ed); lines >= 10; lines /= 10) ++digits;
    if (digits < 3) digits = 3;
    if (digits != ed->digits) { /* Measured again for another count or font. */
        char text[24];
        memset(text, '0', (size_t)digits);
        tl_line *line = tl_line_create(ed->fonts, text, (size_t)digits);
        ed->digits_width = ceil(line ? tl_line_width(line) : 0);
        tl_line_destroy(line);
        ed->digits = digits;
    }
    return ed->digits_width + 2 * NUMBER_MARGIN;
}

static double x_of(editor *ed, size_t offset, size_t *line)
{
    *line = line_of(ed, offset);
    return origin(ed) + tl_line_x(shaped(ed, *line), offset - line_start(ed, *line));
}

static size_t line_at(const editor *ed, double y)
{
    const double row = floor((y + ed->scroll) / line_height(ed));
    const size_t count = line_count(ed);
    return row <= 0 ? 0 : row >= (double)count ? count - 1 : (size_t)row;
}

static size_t offset_at(editor *ed, double x, double y)
{
    const size_t line = line_at(ed, y);
    /* A click on a line number goes to the start of the line. */
    if (x < ed->gutter) return line_start(ed, line);
    return line_start(ed, line) + tl_line_offset(shaped(ed, line), x - origin(ed));
}

static void clamp_scroll(editor *ed)
{
    const double limit = (double)(line_count(ed) - 1) * line_height(ed);
    if (ed->scroll > limit) ed->scroll = limit;
    if (ed->scroll < 0) ed->scroll = 0;
    if (ed->scroll_x < 0) ed->scroll_x = 0;
}

/* Takes a range of lines into the horizontal extent, after text arrived that may
 * not be shown. Only the longest by bytes is measured. */
static void measure_lines(editor *ed, size_t first, size_t last)
{
    size_t longest = first, bytes = 0;
    for (size_t i = first; i <= last; ++i) {
        const size_t length = line_end(ed, i) - line_start(ed, i);
        if (length > bytes) {
            bytes = length;
            longest = i;
        }
    }
    /* Shaping a huge line that may never be shown is not worth it. */
    const double width = bytes > MEASURE_LIMIT ? (double)bytes * tl_engine_metrics(ed->fonts).size * 0.6
                                               : tl_line_width(shaped(ed, longest));
    if (width > ed->widest) {
        ed->widest = width;
        ed->widest_line = longest;
    }
}

/* Takes in the lines on screen, and forgets a longest line that got shorter. */
static void measure_visible(editor *ed)
{
    const size_t count = line_count(ed), first = (size_t)(ed->scroll / line_height(ed));
    size_t end = first + (size_t)(ed->height / line_height(ed)) + 2;
    if (end > count) end = count;
    double widest = 0;
    size_t longest = first;
    for (size_t i = first; i < end; ++i) {
        const double width = tl_line_width(shaped(ed, i));
        if (width > widest) {
            widest = width;
            longest = i;
        }
    }
    if (widest >= ed->widest || ed->widest_line >= count ||
        (ed->widest_line >= first && ed->widest_line < end)) {
        ed->widest = widest;
        ed->widest_line = longest;
    }
}

/* Divides the frame into the text and the scroll bars it needs. */
static void fit(editor *ed, uisurface_rect frame)
{
    const double height = line_height(ed);
    ed->bars = scrollbar_layout(frame, ed->gutter + ed->widest + 2 * PADDING, (double)line_count(ed) * height,
                                ed->scroll_x, ed->scroll);
    ed->width = ed->bars.view.width;
    ed->height = ed->bars.view.height;
    /* Scrolling goes on until the last line is at the top. */
    ed->bars.vertical.content = fmax((double)(line_count(ed) - 1) * height + ed->height, ed->scroll + ed->height);
}

/* Scrolls so that the caret is inside the text area. */
static void reveal(editor *ed)
{
    const double height = line_height(ed);
    const double top = (double)line_of(ed, visible_cursor(ed)) * height;
    if (top < ed->scroll) ed->scroll = top;
    if (top + height > ed->scroll + ed->height) ed->scroll = top + height - ed->height;
    size_t line;
    const double x = x_of(ed, visible_cursor(ed), &line) - origin(ed);
    const double view = ed->width - ed->gutter - 2 * PADDING;
    if (x < ed->scroll_x) ed->scroll_x = x > view / 3 ? x - view / 3 : 0;
    if (x > ed->scroll_x + view) ed->scroll_x = x - view * 2 / 3;
}

static void changed(editor *ed) { ed->reveal_caret = true; }
/* A new undo step, unless one is held open by the caller. */
static void break_undo(editor *ed) { if (!ed->doc.hold) tb_break_undo(ed->doc.buffer); }

editor *editor_create(const char *text, size_t length)
{
    editor *ed = calloc(1, sizeof(*ed));
    if (!ed) return NULL;
    ed->background = BACKGROUND;
    ed->foreground = FOREGROUND;
    ed->selection_color = SELECTION;
    ed->caret_color = CARET;
    ed->number_color = NUMBERS;
    ed->indent = TAB_SPACES;
    ed->auto_indent = true;
    ed->pair[0] = ed->pair[1] = SIZE_MAX;
    ed->found_color = FOUND;
    ed->measure_all = true;
    ed->fonts = tl_engine_create(NULL, FONT_SIZE);
    if (ed->fonts) ed->draw = dr_create(ed->fonts);
    if (!ed->draw || !doc_init(&ed->doc, text, length)) {
        editor_destroy(ed);
        return NULL;
    }
    return ed;
}

bool editor_load(editor *ed, const char *text, size_t length)
{
    document next;
    if (!doc_init(&next, text, length)) return false;
    next.revision = ed->doc.revision + 1;
    next.text_version = ed->doc.text_version + 1;
    next.committed_version = ed->doc.committed_version + 1;
    next.changed_from = 0;
    doc_free(&ed->doc);
    ed->doc = next;
    ed->scroll = ed->scroll_x = 0;
    ed->has_goal = ed->dragging = ed->reveal_caret = false;
    ed->bar_drag = NO_BAR;
    ed->measure_all = true;
    ed->mark_count = 0;
    ed->other_count = 0;
    return true;
}

static void free_rows(editor *ed)
{
    for (size_t i = 0; i < ed->row_count; ++i) free(ed->rows[i].text);
    free(ed->rows);
    ed->rows = NULL;
    ed->row_count = 0;
}

static void forget_lines(editor *ed)
{
    for (size_t i = 0; i < LINE_CACHE; ++i) {
        tl_line_destroy(ed->cache[i].line);
        free(ed->cache[i].text);
        ed->cache[i] = (cached_line){0};
    }
}

bool editor_set_style(editor *ed, const editor_style *style)
{
    tl_engine *fonts = tl_engine_create_styled(&style->font);
    dr_context *draw = fonts ? dr_create(fonts) : NULL;
    if (!draw) {
        tl_engine_destroy(fonts);
        return false;
    }
    const double first = ed->scroll / line_height(ed);
    forget_lines(ed);
    dr_destroy(ed->draw);
    tl_engine_destroy(ed->fonts);
    ed->fonts = fonts;
    ed->draw = draw;
    ed->scroll = first * line_height(ed);
    ed->background = style->background;
    ed->foreground = style->foreground;
    ed->selection_color = style->selection;
    ed->caret_color = style->caret;
    ed->number_color = style->numbers;
    ed->found_color = style->found;
    ed->has_goal = false;
    ed->measure_all = true;
    ed->digits = 0;
    ed->generation = 0;
    return true;
}

void editor_destroy(editor *ed)
{
    if (!ed) return;
    free_rows(ed);
    forget_lines(ed);
    dr_destroy(ed->draw);
    tl_engine_destroy(ed->fonts);
    doc_free(&ed->doc);
    free(ed->scratch);
    free(ed->pixels);
    free(ed->marks);
    free(ed->needle);
    free(ed->others);
    free(ed);
}

const document *editor_document(const editor *ed) { return &ed->doc; }

size_t editor_take_change(editor *ed)
{
    const size_t from = ed->doc.changed_from;
    ed->doc.changed_from = SIZE_MAX;
    return from;
}

void editor_on_ime_edit(editor *ed, void (*callback)(void *context), void *context)
{
    ed->ime_edited = callback;
    ed->ime_edited_context = context;
}

static ime_result client_document(void *context, ime_document_info *out)
{
    const editor *ed = context;
    *out = (ime_document_info){ed->doc.revision, doc_length(&ed->doc), ed->doc.selection};
    return IME_OK;
}

static ime_result client_text(void *context, uint64_t revision, ime_range range, char *out)
{
    const editor *ed = context;
    if (revision != ed->doc.revision || range.start > range.end || range.end > doc_length(&ed->doc)) {
        return IME_STALE;
    }
    tb_copy(ed->doc.buffer, (size_t)range.start, (size_t)range.end, out);
    return IME_OK;
}

static size_t caret_start(const caret *one) { return one->anchor < one->cursor ? one->anchor : one->cursor; }
static size_t caret_end(const caret *one) { return one->anchor < one->cursor ? one->cursor : one->anchor; }

static int by_start(const void *left, const void *right)
{
    const caret *a = left, *b = right;
    if (caret_start(a) != caret_start(b)) return caret_start(a) < caret_start(b) ? -1 : 1;
    return caret_end(a) < caret_end(b) ? -1 : caret_end(a) > caret_end(b) ? 1 : 0;
}

/* Every selection in order, the document's marked as primary. The caller frees
 * them. */
static caret *gather(const editor *ed, size_t *count)
{
    const size_t extra = extra_count(ed);
    caret *all = malloc((extra + 1) * sizeof(*all));
    if (!all) return NULL;
    if (extra) memcpy(all, ed->others, extra * sizeof(*all));
    all[extra] = (caret){(size_t)ed->doc.selection.anchor, (size_t)ed->doc.selection.cursor,
                         ed->has_goal ? ed->goal_x : -1, true};
    qsort(all, extra + 1, sizeof(*all), by_start);
    *count = extra + 1;
    return all;
}

/* Takes these as the selections, joining those that run into each other. */
static void store(editor *ed, caret *all, size_t count)
{
    qsort(all, count, sizeof(*all), by_start);
    size_t kept = 0;
    for (size_t i = 0; i < count; ++i) {
        caret *last = kept ? &all[kept - 1] : NULL;
        const size_t start = caret_start(&all[i]), end = caret_end(&all[i]);
        if (last && (start < caret_end(last) ||
                     (start == caret_end(last) && (start == end || caret_start(last) == caret_end(last))))) {
            const size_t from = caret_start(last), to = end > caret_end(last) ? end : caret_end(last);
            const bool backward = last->cursor < last->anchor || all[i].cursor < all[i].anchor;
            last->anchor = backward ? to : from;
            last->cursor = backward ? from : to;
            last->primary = last->primary || all[i].primary;
        } else {
            all[kept++] = all[i];
        }
    }
    size_t primary = 0;
    while (primary + 1 < kept && !all[primary].primary) ++primary;
    doc_select(&ed->doc, all[primary].anchor, all[primary].cursor);
    ed->other_count = 0;
    if (kept > 1) {
        caret *others = realloc(ed->others, (kept - 1) * sizeof(*others));
        if (others) {
            ed->others = others;
            for (size_t i = 0; i < kept; ++i) {
                if (i != primary) others[ed->other_count++] = all[i];
            }
        }
    }
    ed->others_revision = ed->doc.revision;
}

/* Replaces one range for each selection as one undo step and leaves a caret
 * after each. all and changes are in the same order. */
static bool edit_each(editor *ed, caret *all, editor_change *changes, size_t count)
{
    bool edits_something = false;
    for (size_t i = 0; i < count; ++i) {
        /* Deletions of neighbouring carets must not overlap. */
        if (i && changes[i].start < changes[i - 1].end) changes[i].start = changes[i - 1].end;
        if (changes[i].end < changes[i].start) changes[i].end = changes[i].start;
        edits_something = edits_something || changes[i].end > changes[i].start || changes[i].length;
    }
    if (!edits_something) return false;
    ime_edit *edits = calloc(count + 2, sizeof(*edits));
    if (!edits) return false;
    size_t used = 0, primary = 0, inserted = 0, removed = 0;
    for (size_t i = 0; i < count; ++i) {
        const size_t at = changes[i].start + inserted - removed + changes[i].length;
        all[i].anchor = all[i].cursor = at;
        all[i].goal = -1;
        if (all[i].primary) primary = i;
        inserted += changes[i].length;
        removed += changes[i].end - changes[i].start;
    }
    /* From the end, so that the earlier offsets stay valid. */
    for (size_t i = count; i-- > 0;) {
        edits[used++] = (ime_edit){.type = IME_EDIT_REPLACE,
            .data.replace = {{changes[i].start, changes[i].end}, {changes[i].text, changes[i].length}}};
    }
    if (ed->doc.composing) edits[used++] = (ime_edit){.type = IME_EDIT_CLEAR_PREEDIT};
    edits[used++] = (ime_edit){.type = IME_EDIT_SET_SELECTION,
                               .data.selection = {all[primary].cursor, all[primary].cursor}};
    const ime_transaction transaction = {ed->doc.revision, edits, used};
    break_undo(ed);
    const bool applied = doc_apply(&ed->doc, &transaction) == IME_OK;
    break_undo(ed);
    free(edits);
    if (!applied) return false;
    store(ed, all, count);
    ed->has_goal = false;
    /* The changed lines may now be the longest. */
    if (!ed->measure_all) {
        measure_lines(ed, line_of(ed, all[0].cursor), line_of(ed, all[count - 1].cursor));
    }
    ed->reveal_caret = true;
    return true;
}

/* Puts the same text in place of every selection. The document's range is given
 * apart, because a composition replaces what it had when it began. */
static bool insert_each(editor *ed, ime_range primary, const char *text, size_t length)
{
    size_t count;
    caret *all = gather(ed, &count);
    editor_change *changes = all ? malloc(count * sizeof(*changes)) : NULL;
    bool applied = false;
    if (changes) {
        for (size_t i = 0; i < count; ++i) {
            const size_t start = all[i].primary ? (size_t)primary.start : caret_start(&all[i]);
            const size_t end = all[i].primary ? (size_t)primary.end : caret_end(&all[i]);
            changes[i] = (editor_change){start, end, text, length};
        }
        applied = edit_each(ed, all, changes, count);
    }
    free(changes);
    free(all);
    return applied;
}

/* While there are several selections, committed text goes to all of them. The
 * composition itself is shown at the primary one. */
static ime_result apply_to_each(editor *ed, const ime_transaction *transaction)
{
    const ime_range target = ed->doc.composing ? ed->doc.replacement : sorted(ed->doc.selection);
    const ime_edit *replace = NULL;
    size_t replaces = 0;
    bool composes = false;
    for (size_t i = 0; i < transaction->edit_count; ++i) {
        const ime_edit *edit = &transaction->edits[i];
        if (edit->type == IME_EDIT_REPLACE) {
            replace = edit;
            ++replaces;
        }
        composes = composes || edit->type == IME_EDIT_SET_PREEDIT;
    }
    if (replaces == 1 && !composes && transaction->base_revision == ed->doc.revision &&
        replace->data.replace.range.start == target.start && replace->data.replace.range.end == target.end) {
        const ime_string text = replace->data.replace.text;
        if (insert_each(ed, target, text.text, text.length)) return IME_OK;
    }
    const ime_result result = doc_apply(&ed->doc, transaction);
    /* Composing moves nothing, so the others stay. Other edits drop them. */
    if (result == IME_OK && !replaces) ed->others_revision = ed->doc.revision;
    return result;
}

static ime_result client_apply(void *context, const ime_transaction *transaction, uint64_t *revision)
{
    editor *ed = context;
    const ime_result result = extra_count(ed) ? apply_to_each(ed, transaction)
                                              : doc_apply(&ed->doc, transaction);
    if (result != IME_OK) return result;
    *revision = ed->doc.revision;
    ed->has_goal = false;
    changed(ed);
    if (ed->ime_edited) ed->ime_edited(ed->ime_edited_context);
    return IME_OK;
}

static ime_result client_rect(void *context, ime_range range, ime_range *actual, ime_rect *out)
{
    editor *ed = context;
    if (range.start > range.end || range.end > doc_visible_length(&ed->doc) || ed->height <= 0) {
        return IME_NO_LAYOUT;
    }
    size_t line, end_line;
    const double x = x_of(ed, (size_t)range.start, &line);
    size_t end = (size_t)range.end;
    double right = x_of(ed, end, &end_line);
    if (end_line != line) { /* Report the first line of a longer range. */
        end = line_end(ed, line);
        right = x_of(ed, end, &end_line);
    }
    *actual = (ime_range){range.start, end};
    *out = (ime_rect){ed->left + x, ed->top + (double)line * line_height(ed) - ed->scroll, right - x,
                      line_height(ed)};
    return IME_OK;
}

static ime_result client_hit(void *context, ime_point point, uint64_t *out)
{
    editor *ed = context;
    *out = offset_at(ed, point.x - ed->left, point.y - ed->top);
    return IME_OK;
}

ime_client editor_ime_client(editor *ed)
{
    return (ime_client){
        .struct_size = sizeof(ime_client), .userdata = ed, .get_document_info = client_document,
        .get_text = client_text, .apply_transaction = client_apply, .get_text_rect = client_rect,
        .hit_test = client_hit, .input_purpose = IME_INPUT_TEXT,
    };
}

void editor_set_frame(editor *ed, double left, double top, double width, double height)
{
    ed->left = left;
    ed->top = top;
    ed->frame_width = width;
    ed->frame_height = height;
}

void editor_set_marks(editor *ed, const editor_mark *marks, size_t count)
{
    editor_mark *copy = count ? malloc(count * sizeof(*copy)) : NULL;
    if (count && !copy) count = 0;
    if (count) memcpy(copy, marks, count * sizeof(*copy));
    free(ed->marks);
    ed->marks = copy;
    ed->mark_count = count;
}

void editor_invalidate(editor *ed) { ed->generation = 0; }

bool editor_caret_rect(editor *ed, double *x, double *y, double *height)
{
    if (ed->height <= 0) return false;
    size_t line;
    *x = ed->left + x_of(ed, visible_cursor(ed), &line);
    *y = ed->top + (double)line * line_height(ed) - ed->scroll;
    *height = line_height(ed);
    return true;
}

static int later_first(const void *left, const void *right)
{
    const editor_change *a = left, *b = right;
    if (a->start != b->start) return a->start < b->start ? 1 : -1;
    return a->end < b->end ? 1 : a->end > b->end ? -1 : 0;
}

bool editor_apply(editor *ed, const editor_change *changes, size_t count)
{
    if (ed->read_only || ed->doc.composing || !count) return false;
    const size_t length = doc_length(&ed->doc);
    for (size_t i = 0; i < count; ++i) {
        if (changes[i].start > changes[i].end || changes[i].end > length) return false;
    }
    editor_change *sorted_changes = malloc(count * sizeof(*sorted_changes));
    if (!sorted_changes) return false;
    memcpy(sorted_changes, changes, count * sizeof(*sorted_changes));
    qsort(sorted_changes, count, sizeof(*sorted_changes), later_first);
    for (size_t i = 1; i < count; ++i) {
        if (sorted_changes[i].end > sorted_changes[i - 1].start) {
            free(sorted_changes);
            return false;
        }
    }
    /* The caret goes after the first change, shifted by those before it. */
    size_t caret = changes[0].start + changes[0].length;
    for (size_t i = 1; i < count; ++i) {
        if (changes[i].start <= changes[0].start) {
            caret = caret + changes[i].length - (changes[i].end - changes[i].start);
        }
    }
    /* One transaction, which is one undo step. Replacing from the end keeps
     * the earlier offsets valid. */
    ime_edit *edits = calloc(count + 1, sizeof(*edits));
    bool applied = false;
    if (edits) {
        for (size_t i = 0; i < count; ++i) {
            const editor_change *change = &sorted_changes[i];
            edits[i] = (ime_edit){.type = IME_EDIT_REPLACE,
                .data.replace = {{change->start, change->end}, {change->text, change->length}}};
        }
        edits[count] = (ime_edit){.type = IME_EDIT_SET_SELECTION, .data.selection = {caret, caret}};
        const ime_transaction transaction = {ed->doc.revision, edits, count + 1};
        break_undo(ed);
        applied = doc_apply(&ed->doc, &transaction) == IME_OK;
        break_undo(ed);
    }
    free(edits);
    free(sorted_changes);
    ed->has_goal = false;
    /* Changes off the screen may move the longest line. */
    if (count > 1) ed->measure_all = true;
    changed(ed);
    return applied;
}

static bool continuation(char byte) { return ((unsigned char)byte & 0xc0) == 0x80; }

bool editor_replace_text(editor *ed, const char *text, size_t length)
{
    if (ed->read_only || ed->doc.composing) return false;
    size_t old_length;
    char *old = editor_copy_text(ed, &old_length);
    if (!old) return false;
    /* Only what differs between the common start and end is replaced. */
    size_t head = 0, tail = 0;
    const size_t shorter = old_length < length ? old_length : length;
    while (head < shorter && old[head] == text[head]) ++head;
    while (head && ((head < old_length && continuation(old[head])) ||
                    (head < length && continuation(text[head])))) --head;
    while (tail < shorter - head && old[old_length - 1 - tail] == text[length - 1 - tail]) ++tail;
    while (tail && continuation(old[old_length - tail])) --tail;
    if (head + tail == old_length && old_length == length) {
        free(old);
        return true;
    }

    size_t caret = (size_t)ed->doc.selection.cursor;
    if (caret > head && caret >= old_length - tail) {
        caret = caret - old_length + length;
    } else if (caret > head) {
        /* Inside the replaced part: the same line and byte column. */
        size_t line = 0, column = 0;
        for (size_t i = 0; i < caret; ++i) {
            if (old[i] == '\n') {
                ++line;
                column = 0;
            } else {
                ++column;
            }
        }
        size_t at = 0;
        while (line && at < length) line -= text[at++] == '\n';
        while (column && at < length && text[at] != '\n') {
            ++at;
            --column;
        }
        while (at < length && continuation(text[at])) --at;
        caret = at;
    }
    free(old);

    const ime_edit edits[] = {
        {.type = IME_EDIT_REPLACE,
         .data.replace = {{head, old_length - tail}, {text + head, length - head - tail}}},
        {.type = IME_EDIT_SET_SELECTION, .data.selection = {caret, caret}}};
    const ime_transaction transaction = {ed->doc.revision, edits, 2};
    break_undo(ed);
    const bool applied = doc_apply(&ed->doc, &transaction) == IME_OK;
    break_undo(ed);
    ed->has_goal = ed->dragging = false;
    ed->measure_all = true;
    return applied;
}

void editor_set_read_only(editor *ed, uint32_t background)
{
    ed->read_only = true;
    ed->background = background;
}

void editor_set_highlighter(editor *ed, editor_highlighter highlighter, void *context)
{
    ed->highlighter = highlighter;
    ed->highlighter_context = context;
}

void editor_append(editor *ed, const char *text, size_t length)
{
    const size_t end = doc_length(&ed->doc);
    const ime_selection selection = ed->doc.selection;
    const bool follow = selection.anchor == end && selection.cursor == end;
    if (ed->doc.composing || tb_replace(ed->doc.buffer, end, end, text, length) != TB_OK) return;
    tb_clear_history(ed->doc.buffer);
    ++ed->doc.revision;
    ++ed->doc.text_version;
    ++ed->doc.committed_version;
    if (end < ed->doc.changed_from) ed->doc.changed_from = end;
    if (follow) {
        ed->doc.selection = (ime_selection){end + length, end + length};
        ed->reveal_caret = true;
    }
    if (!ed->measure_all) measure_lines(ed, line_of(ed, end), line_count(ed) - 1);
}

void editor_go_to(editor *ed, size_t line, size_t column)
{
    if (ed->doc.composing) return;
    const size_t count = line_count(ed);
    const size_t index = !line ? 0 : line > count ? count - 1 : line - 1;
    size_t length, at = 0;
    const char *text = line_text(ed, index, &length);
    for (size_t points = 1; points < column && at < length; ++points) {
        do ++at; while (at < length && ((unsigned char)text[at] & 0xc0) == 0x80);
    }
    const size_t offset = line_start(ed, index) + at;
    ed->other_count = 0;
    doc_select(&ed->doc, offset, offset);
    ed->has_goal = false;
    /* Leave some context above the target. */
    const double wanted = (double)index * line_height(ed) - ed->height / 3;
    if ((double)index * line_height(ed) < ed->scroll ||
        (double)(index + 1) * line_height(ed) > ed->scroll + ed->height) ed->scroll = wanted;
    ed->reveal_caret = true;
}

void editor_select(editor *ed, size_t start, size_t end)
{
    if (ed->doc.composing || start > end || end > doc_length(&ed->doc)) return;
    ed->other_count = 0;
    doc_select(&ed->doc, start, end);
    ed->has_goal = false;
    const double height = line_height(ed), top = (double)line_of(ed, start) * height;
    /* Leave some context above a match that was off the screen. */
    if (top < ed->scroll || top + height > ed->scroll + ed->height) ed->scroll = top - ed->height / 3;
    ed->reveal_caret = true;
}

void editor_set_search(editor *ed, const char *needle, size_t length, unsigned flags)
{
    char *copy = length ? malloc(length) : NULL;
    if (copy) memcpy(copy, needle, length);
    else length = 0;
    free(ed->needle);
    ed->needle = copy;
    ed->needle_length = length;
    ed->needle_flags = flags;
}

void editor_insert(editor *ed, const char *text, size_t length)
{
    if (ed->read_only || ed->doc.composing) return;
    if (extra_count(ed)) {
        insert_each(ed, sorted(ed->doc.selection), text, length);
        return;
    }
    const size_t at = (size_t)sorted(ed->doc.selection).start;
    if (doc_replace(&ed->doc, sorted(ed->doc.selection), text, length) != IME_OK) return;
    /* A paste can leave long lines above the view. */
    if (!ed->measure_all && memchr(text, '\n', length)) measure_lines(ed, line_of(ed, at), line_of(ed, at + length));
    ed->has_goal = false;
    changed(ed);
}

/* Gives each selection its own line when there are as many lines as there are
 * selections, as after copying them. */
static bool spread(editor *ed, const char *text, size_t length)
{
    if (ed->read_only || ed->doc.composing || !extra_count(ed)) return false;
    size_t lines = 1;
    const size_t end = text[length - 1] == '\n' ? length - 1 : length;
    for (size_t i = 0; i < end; ++i) lines += text[i] == '\n';
    size_t count;
    caret *all = gather(ed, &count);
    editor_change *changes = all && lines == count ? malloc(count * sizeof(*changes)) : NULL;
    bool applied = false;
    if (changes) {
        size_t at = 0;
        for (size_t i = 0; i < count; ++i) {
            size_t stop = at;
            while (stop < end && text[stop] != '\n') ++stop;
            changes[i] = (editor_change){caret_start(&all[i]), caret_end(&all[i]), text + at, stop - at};
            at = stop + 1;
        }
        applied = edit_each(ed, all, changes, count);
    }
    free(changes);
    free(all);
    return applied;
}

void editor_paste(editor *ed, const char *text)
{
    char *normalized = malloc(strlen(text) + 1);
    if (!normalized) return;
    size_t length = 0;
    for (const char *in = text; *in; ++in) {
        if (*in != '\r') normalized[length++] = *in;
        else if (in[1] != '\n') normalized[length++] = '\n';
    }
    if (length && !spread(ed, normalized, length)) {
        /* A paste is its own undo step. */
        break_undo(ed);
        editor_insert(ed, normalized, length);
        break_undo(ed);
    }
    free(normalized);
}

static char *copy_range(const editor *ed, size_t start, size_t end)
{
    char *text = malloc(end - start + 1);
    if (!text) return NULL;
    tb_copy(ed->doc.buffer, start, end, text);
    text[end - start] = '\0';
    return text;
}

bool editor_multiple(const editor *ed) { return extra_count(ed) > 0; }

/* The selections in order, one on each line. NULL when all are empty. */
static char *copy_each(const editor *ed)
{
    size_t count;
    caret *all = gather(ed, &count);
    if (!all) return NULL;
    size_t size = 0, selected = 0;
    for (size_t i = 0; i < count; ++i) {
        selected += caret_end(&all[i]) - caret_start(&all[i]);
        size += caret_end(&all[i]) - caret_start(&all[i]) + 1;
    }
    char *text = selected ? malloc(size) : NULL;
    if (text) {
        size_t at = 0;
        for (size_t i = 0; i < count; ++i) {
            const size_t start = caret_start(&all[i]), end = caret_end(&all[i]);
            tb_copy(ed->doc.buffer, start, end, text + at);
            at += end - start;
            text[at++] = i + 1 < count ? '\n' : '\0';
        }
    }
    free(all);
    return text;
}

char *editor_copy_selection(const editor *ed)
{
    if (extra_count(ed)) return copy_each(ed);
    const ime_range selected = sorted(ed->doc.selection);
    return selected.start == selected.end ? NULL : copy_range(ed, (size_t)selected.start, (size_t)selected.end);
}

char *editor_copy_line(const editor *ed)
{
    const size_t line = tb_line_of(ed->doc.buffer, (size_t)ed->doc.selection.cursor);
    const size_t start = tb_line_start(ed->doc.buffer, line);
    const size_t end = line + 1 < tb_line_count(ed->doc.buffer) ? tb_line_start(ed->doc.buffer, line + 1) - 1
                                                                : doc_length(&ed->doc);
    return copy_range(ed, start, end);
}

char *editor_copy_text(const editor *ed, size_t *length)
{
    *length = doc_length(&ed->doc);
    return copy_range(ed, 0, *length);
}

static bool after_history(editor *ed, bool moved)
{
    if (moved) {
        ed->has_goal = false;
        changed(ed);
    }
    return moved;
}

bool editor_undo(editor *ed)
{
    doc_hold(&ed->doc, false);
    return after_history(ed, doc_undo(&ed->doc));
}

bool editor_redo(editor *ed)
{
    doc_hold(&ed->doc, false);
    return after_history(ed, doc_redo(&ed->doc));
}
editor_view editor_get_view(const editor *ed)
{
    return (editor_view){(size_t)ed->doc.selection.anchor, (size_t)ed->doc.selection.cursor,
                         ed->scroll, ed->scroll_x};
}

/* Back to the start of the character an offset points into. */
static size_t character_start(const editor *ed, size_t offset)
{
    const size_t length = doc_length(&ed->doc);
    if (offset > length) return length;
    while (offset && offset < length) {
        char byte;
        tb_copy(ed->doc.buffer, offset, offset + 1, &byte);
        if (((unsigned char)byte & 0xC0) != 0x80) break;
        --offset;
    }
    return offset;
}

void editor_set_view(editor *ed, editor_view view)
{
    if (ed->doc.composing) return;
    ed->other_count = 0;
    doc_select(&ed->doc, character_start(ed, view.anchor), character_start(ed, view.cursor));
    ed->scroll = view.scroll > 0 ? view.scroll : 0;
    ed->scroll_x = view.scroll_x > 0 ? view.scroll_x : 0;
    ed->has_goal = ed->reveal_caret = false;
}

bool editor_modified(const editor *ed) { return tb_modified(ed->doc.buffer); }
void editor_mark_saved(editor *ed) { tb_mark_saved(ed->doc.buffer); }
void editor_mark_unsaved(editor *ed) { tb_mark_unsaved(ed->doc.buffer); }

static size_t previous_offset(editor *ed, size_t offset)
{
    const size_t line = line_of(ed, offset), start = line_start(ed, line);
    if (offset == start) return offset ? offset - 1 : 0;
    return start + tl_line_previous(shaped(ed, line), offset - start);
}

static size_t next_offset(editor *ed, size_t offset)
{
    const size_t line = line_of(ed, offset), end = line_end(ed, line);
    if (offset == end) return offset < doc_visible_length(&ed->doc) ? offset + 1 : offset;
    const size_t start = line_start(ed, line);
    return start + tl_line_next(shaped(ed, line), offset - start);
}

/* A rough word boundary: runs of one kind of character, skipping spaces.
 * Dictionary based Japanese segmentation is left for later. */
static int kind_at(const char *text, size_t offset, size_t length, size_t *width)
{
    const unsigned char *s = (const unsigned char *)text + offset;
    uint32_t c = s[0];
    size_t size = c < 0x80 ? 1 : c < 0xe0 ? 2 : c < 0xf0 ? 3 : 4;
    if (size > length - offset) size = length - offset;
    if (size > 1) c &= 0x7fu >> size;
    for (size_t i = 1; i < size; ++i) c = c << 6 | (s[i] & 0x3f);
    *width = size;
    if (c == ' ' || c == '\t' || c == 0x3000) return 0;
    if (c < 0x80) return isalnum((int)c) || c == '_' ? 1 : 2;
    if (c >= 0x3040 && c <= 0x309f) return 3;
    if (c >= 0x30a0 && c <= 0x30ff) return 4;
    if (c >= 0x3400 && c <= 0x9fff) return 5;
    if (c >= 0x3000 && c <= 0x303f) return 2;
    return 1;
}

static size_t next_word(editor *ed, size_t offset)
{
    const size_t line = line_of(ed, offset);
    if (offset == line_end(ed, line)) return next_offset(ed, offset);
    const size_t start = line_start(ed, line);
    size_t length, width, at = offset - start;
    const char *text = line_text(ed, line, &length);
    while (at < length && !kind_at(text, at, length, &width)) at += width;
    if (at < length) {
        const int kind = kind_at(text, at, length, &width);
        while (at < length && kind_at(text, at, length, &width) == kind) at += width;
    }
    return start + at;
}

static size_t previous_word(editor *ed, size_t offset)
{
    const size_t line = line_of(ed, offset), start = line_start(ed, line);
    if (offset == start) return previous_offset(ed, offset);
    size_t length, width, at = offset - start;
    const char *text = line_text(ed, line, &length);
    int kind = 0;
    while (at > 0) {
        size_t before = at - 1;
        while (before > 0 && ((unsigned char)text[before] & 0xc0) == 0x80) --before;
        const int found = kind_at(text, before, length, &width);
        if (kind && found != kind) break;
        kind = found;
        at = before;
    }
    return start + at;
}

static void move_to(editor *ed, size_t cursor, bool extend)
{
    doc_select(&ed->doc, extend ? ed->doc.selection.anchor : cursor, cursor);
    ed->reveal_caret = true;
}

static void move_lines(editor *ed, ptrdiff_t delta, bool extend)
{
    size_t line;
    const double x = x_of(ed, (size_t)ed->doc.selection.cursor, &line) - origin(ed);
    if (!ed->has_goal) {
        ed->goal_x = x;
        ed->has_goal = true;
    }
    if (delta < 0 && (size_t)-delta > line) move_to(ed, 0, extend);
    else if (delta > 0 && line + (size_t)delta >= line_count(ed)) move_to(ed, doc_visible_length(&ed->doc), extend);
    else {
        const size_t target = delta < 0 ? line - (size_t)-delta : line + (size_t)delta;
        const size_t column = tl_line_offset(shaped(ed, target), ed->goal_x);
        move_to(ed, line_start(ed, target) + column, extend);
    }
}

static void erase(editor *ed, size_t start, size_t end)
{
    if (ed->read_only || start >= end || doc_replace(&ed->doc, (ime_range){start, end}, "", 0) != IME_OK) return;
    changed(ed);
}

void editor_delete_selection(editor *ed)
{
    if (ed->read_only || ed->doc.composing) return;
    const ime_range selected = sorted(ed->doc.selection);
    if (extra_count(ed)) insert_each(ed, selected, "", 0);
    else erase(ed, (size_t)selected.start, (size_t)selected.end);
}

/* Where a movement takes one caret. goal keeps its column going up and down. */
static size_t moved(editor *ed, const caret *one, wh_command command, bool extend, double *goal)
{
    const size_t cursor = one->cursor, line = line_of(ed, cursor);
    const bool collapsing = !extend && one->anchor != one->cursor;
    const ptrdiff_t page = (ptrdiff_t)(ed->height / line_height(ed)) - 1;
    ptrdiff_t delta = 0;
    switch (command) {
    case WH_COMMAND_MOVE_LEFT: return collapsing ? caret_start(one) : previous_offset(ed, cursor);
    case WH_COMMAND_MOVE_RIGHT: return collapsing ? caret_end(one) : next_offset(ed, cursor);
    case WH_COMMAND_MOVE_WORD_LEFT: return previous_word(ed, cursor);
    case WH_COMMAND_MOVE_WORD_RIGHT: return next_word(ed, cursor);
    case WH_COMMAND_MOVE_LINE_START: return line_start(ed, line);
    case WH_COMMAND_MOVE_LINE_END: return line_end(ed, line);
    case WH_COMMAND_MOVE_DOCUMENT_START: return 0;
    case WH_COMMAND_MOVE_DOCUMENT_END: return doc_length(&ed->doc);
    case WH_COMMAND_MOVE_UP: delta = -1; break;
    case WH_COMMAND_MOVE_DOWN: delta = 1; break;
    case WH_COMMAND_PAGE_UP: delta = page > 0 ? -page : -1; break;
    case WH_COMMAND_PAGE_DOWN: delta = page > 0 ? page : 1; break;
    default: return cursor;
    }
    if (*goal < 0) *goal = tl_line_x(shaped(ed, line), cursor - line_start(ed, line));
    if (delta < 0 && (size_t)-delta > line) return 0;
    if (delta > 0 && line + (size_t)delta >= line_count(ed)) return doc_length(&ed->doc);
    const size_t target = delta < 0 ? line - (size_t)-delta : line + (size_t)delta;
    return line_start(ed, target) + tl_line_offset(shaped(ed, target), *goal);
}


static size_t partner(editor *ed, size_t at, char bracket);

/* The leading spaces and tabs of a line, as far as `limit` bytes. */
static size_t blank_prefix(const char *text, size_t length, size_t limit)
{
    size_t size = 0;
    while (size < length && size < limit && (text[size] == ' ' || text[size] == '\t')) ++size;
    return size;
}

/* What a line break puts in place of [start, end): the line break and the
 * indentation of the new line, which the caller frees. The new line starts as
 * the current one does. With auto indent on, it goes one level deeper after an
 * opening bracket, and a closing bracket that follows it goes back to the
 * indentation of the line of its opening one. With `split` and the two brackets
 * of a pair on either side, the pair opens: an indented line for the caret,
 * then the closing bracket on a line of its own, and `back` is how far the
 * caret goes back from the end of the text to be on the first of them. */
static char *break_text(editor *ed, size_t start, size_t end, bool split, size_t *length, size_t *back)
{
    *back = 0;
    size_t line_length;
    const size_t line = line_of(ed, start), first = line_start(ed, line);
    const char *text = line_text(ed, line, &line_length);
    const size_t base = blank_prefix(text, line_length, start - first);
    char *own = malloc(base + 1);
    if (!own) return NULL;
    memcpy(own, text, base);
    /* The last mark before the break, and the first one after it. */
    char before = '\0', after = '\0';
    size_t after_at = 0;
    if (ed->auto_indent) {
        size_t at = start - first;
        while (at && (text[at - 1] == ' ' || text[at - 1] == '\t')) --at;
        if (at && !(ed->quoted && ed->quoted(ed->quoted_context, first + at - 1))) before = text[at - 1];
        const size_t end_line = line_of(ed, end);
        size_t after_length;
        const char *tail = line_text(ed, end_line, &after_length);
        const size_t from = end - line_start(ed, end_line);
        size_t skip = from;
        while (skip < after_length && (tail[skip] == ' ' || tail[skip] == '\t')) ++skip;
        if (skip < after_length) {
            after = tail[skip];
            after_at = line_start(ed, end_line) + skip;
            if (ed->quoted && ed->quoted(ed->quoted_context, after_at)) after = '\0';
        }
    }
    const bool opens = before && strchr("([{", before);
    const bool closes = after && strchr(")]}", after);
    const bool pair = opens && closes && after_at == end &&
                      (before == '(' ? ')' : before == '[' ? ']' : '}') == after;
    /* One level is a tab where the line is indented with them. */
    const bool tabs = base && memchr(own, '\t', base);
    const size_t unit = tabs ? 1 : ed->indent;
    char *outer = NULL;       /* The indentation the closing bracket takes. */
    size_t outer_size = 0;
    if (closes && !opens) {
        const size_t found = partner(ed, after_at, after);
        if (found != SIZE_MAX) {
            size_t opener_length;
            const size_t opener_line = line_of(ed, found);
            const char *opener_text = line_text(ed, opener_line, &opener_length);
            outer_size = blank_prefix(opener_text, opener_length, opener_length);
            outer = malloc(outer_size + 1);
            if (outer) memcpy(outer, opener_text, outer_size);
            else outer_size = 0;
        }
    }
    const size_t one = 1 + (outer ? outer_size : base) + (opens ? unit : 0);
    const size_t total = (pair && split) ? one + 1 + base : one;
    char *made = malloc(total + 1);
    if (!made) {
        free(own);
        free(outer);
        return NULL;
    }
    size_t used = 0;
    made[used++] = '\n';
    if (outer) {
        memcpy(made + used, outer, outer_size);
        used += outer_size;
    } else {
        memcpy(made + used, own, base);
        used += base;
        if (opens) {
            memset(made + used, tabs ? '\t' : ' ', unit);
            used += unit;
        }
    }
    if (pair && split) {
        made[used++] = '\n';
        memcpy(made + used, own, base);
        used += base;
        *back = 1 + base;
    }
    *length = used;
    free(own);
    free(outer);
    return made;
}

/* A command for several selections. False for those that need no special
 * handling. */
static bool command_each(editor *ed, wh_command command, bool extend)
{
    const bool movement = command >= WH_COMMAND_MOVE_LEFT && command <= WH_COMMAND_PAGE_DOWN;
    const bool deletion = command >= WH_COMMAND_DELETE_BACKWARD && command <= WH_COMMAND_DELETE_TO_LINE_END;
    const bool newline = command == WH_COMMAND_NEWLINE;
    if (!movement && !deletion && !newline) return false;
    if (!movement && ed->read_only) return true;
    size_t count;
    caret *all = gather(ed, &count);
    if (!all) return true;
    if (movement) {
        for (size_t i = 0; i < count; ++i) {
            const bool vertical = command == WH_COMMAND_MOVE_UP || command == WH_COMMAND_MOVE_DOWN ||
                                  command == WH_COMMAND_PAGE_UP || command == WH_COMMAND_PAGE_DOWN;
            if (!vertical) all[i].goal = -1;
            all[i].cursor = moved(ed, &all[i], command, extend, &all[i].goal);
            if (!extend) all[i].anchor = all[i].cursor;
            if (all[i].primary) {
                ed->has_goal = vertical;
                ed->goal_x = all[i].goal;
            }
        }
        store(ed, all, count);
        ed->reveal_caret = true;
        free(all);
        return true;
    }
    editor_change *changes = calloc(count, sizeof(*changes));
    char **texts = calloc(count, sizeof(*texts));
    for (size_t i = 0; changes && texts && i < count; ++i) {
        const size_t cursor = all[i].cursor, line = line_of(ed, cursor);
        size_t start = caret_start(&all[i]), end = caret_end(&all[i]);
        changes[i] = (editor_change){start, end, "", 0};
        if (newline) {
            size_t length, back;
            texts[i] = break_text(ed, start, end, false, &length, &back);
            if (!texts[i]) continue;
            changes[i].text = texts[i];
            changes[i].length = length;
            continue;
        }
        if (command == WH_COMMAND_DELETE_TO_LINE_START) {
            start = line_start(ed, line);
            end = cursor;
        } else if (command == WH_COMMAND_DELETE_TO_LINE_END) {
            start = cursor;
            end = line_end(ed, line);
        } else if (start == end) {
            if (command == WH_COMMAND_DELETE_BACKWARD) start = previous_offset(ed, cursor);
            else if (command == WH_COMMAND_DELETE_FORWARD) end = next_offset(ed, cursor);
            else if (command == WH_COMMAND_DELETE_WORD_BACKWARD) start = previous_word(ed, cursor);
            else end = next_word(ed, cursor);
        }
        changes[i].start = start;
        changes[i].end = end;
    }
    if (changes && texts) edit_each(ed, all, changes, count);
    for (size_t i = 0; texts && i < count; ++i) free(texts[i]);
    free(texts);
    free(changes);
    free(all);
    return true;
}

size_t editor_page_lines(const editor *ed)
{
    const double lines = ed->height / line_height(ed);
    return lines >= 1 ? (size_t)lines : 1;
}

bool editor_command(editor *ed, wh_command command, bool extend)
{
    if (ed->doc.composing) return false;
    if (extra_count(ed)) {
        if (command == WH_COMMAND_CANCEL || command == WH_COMMAND_SELECT_ALL) {
            ed->other_count = 0;
            if (command == WH_COMMAND_CANCEL) return true;
        } else if (command_each(ed, command, extend)) {
            return true;
        }
    }
    const ime_range selected = sorted(ed->doc.selection);
    const bool has_selection = selected.start != selected.end;
    const size_t cursor = (size_t)ed->doc.selection.cursor;
    const size_t line = line_of(ed, cursor);
    const size_t first = line_start(ed, line), last = line_end(ed, line);
    const ptrdiff_t page = (ptrdiff_t)(ed->height / line_height(ed)) - 1;
    const bool vertical = command == WH_COMMAND_MOVE_UP || command == WH_COMMAND_MOVE_DOWN ||
                          command == WH_COMMAND_PAGE_UP || command == WH_COMMAND_PAGE_DOWN;
    if (!vertical) ed->has_goal = false;

    switch (command) {
    case WH_COMMAND_MOVE_LEFT:
        move_to(ed, has_selection && !extend ? (size_t)selected.start : previous_offset(ed, cursor), extend);
        break;
    case WH_COMMAND_MOVE_RIGHT:
        move_to(ed, has_selection && !extend ? (size_t)selected.end : next_offset(ed, cursor), extend);
        break;
    case WH_COMMAND_MOVE_WORD_LEFT: move_to(ed, previous_word(ed, cursor), extend); break;
    case WH_COMMAND_MOVE_WORD_RIGHT: move_to(ed, next_word(ed, cursor), extend); break;
    case WH_COMMAND_MOVE_UP: move_lines(ed, -1, extend); break;
    case WH_COMMAND_MOVE_DOWN: move_lines(ed, 1, extend); break;
    case WH_COMMAND_PAGE_UP: move_lines(ed, page > 0 ? -page : -1, extend); break;
    case WH_COMMAND_PAGE_DOWN: move_lines(ed, page > 0 ? page : 1, extend); break;
    case WH_COMMAND_MOVE_LINE_START: move_to(ed, first, extend); break;
    case WH_COMMAND_MOVE_LINE_END: move_to(ed, last, extend); break;
    case WH_COMMAND_MOVE_DOCUMENT_START: move_to(ed, 0, extend); break;
    case WH_COMMAND_MOVE_DOCUMENT_END: move_to(ed, doc_visible_length(&ed->doc), extend); break;
    case WH_COMMAND_SELECT_ALL: doc_select(&ed->doc, 0, doc_length(&ed->doc)); break;
    case WH_COMMAND_NEWLINE: {
        if (ed->read_only) break;
        size_t length, back;
        char *insert = break_text(ed, (size_t)selected.start, (size_t)selected.end, true, &length, &back);
        if (!insert) break;
        editor_insert(ed, insert, length);
        if (back) move_to(ed, (size_t)ed->doc.selection.cursor - back, false);
        free(insert);
        break;
    }
    case WH_COMMAND_TAB:
        if (!extra_count(ed) && line_of(ed, (size_t)selected.start) != line_of(ed, (size_t)selected.end)) {
            editor_lines(ed, EDITOR_INDENT);
        } else {
            editor_insert(ed, indentation, ed->indent);
        }
        break;
    case WH_COMMAND_BACKTAB: editor_lines(ed, EDITOR_OUTDENT); break;
    case WH_COMMAND_DELETE_BACKWARD:
        if (has_selection) erase(ed, (size_t)selected.start, (size_t)selected.end);
        else erase(ed, previous_offset(ed, cursor), cursor);
        break;
    case WH_COMMAND_DELETE_FORWARD:
        if (has_selection) erase(ed, (size_t)selected.start, (size_t)selected.end);
        else erase(ed, cursor, next_offset(ed, cursor));
        break;
    case WH_COMMAND_DELETE_WORD_BACKWARD:
        if (has_selection) erase(ed, (size_t)selected.start, (size_t)selected.end);
        else erase(ed, previous_word(ed, cursor), cursor);
        break;
    case WH_COMMAND_DELETE_WORD_FORWARD:
        if (has_selection) erase(ed, (size_t)selected.start, (size_t)selected.end);
        else erase(ed, cursor, next_word(ed, cursor));
        break;
    case WH_COMMAND_DELETE_TO_LINE_START: erase(ed, first, cursor); break;
    case WH_COMMAND_DELETE_TO_LINE_END: erase(ed, cursor, last); break;
    default: return false;
    }
    return true;
}

/* Where an offset goes when changes in order are applied. At a pure insertion
 * it moves past the inserted text unless it stays. */
static size_t mapped(const editor_change *changes, size_t count, size_t offset, bool stays)
{
    size_t added = 0, removed = 0;
    for (size_t i = 0; i < count && changes[i].start <= offset; ++i) {
        const editor_change *one = &changes[i];
        if (offset < one->end) {
            const size_t into = offset - one->start;
            return one->start + (into < one->length ? into : one->length) + added - removed;
        }
        if (stays && one->start == one->end && one->start == offset) break;
        added += one->length;
        removed += one->end - one->start;
    }
    return offset + added - removed;
}

/* Applies changes, in order and apart, as one undo step, taking these as the
 * selections afterwards. */
static bool change_to(editor *ed, const editor_change *changes, size_t count, caret *all, size_t carets)
{
    ime_edit *edits = calloc(count + 1, sizeof(*edits));
    if (!edits) return false;
    size_t primary = 0;
    for (size_t i = 0; i < carets; ++i) {
        if (all[i].primary) primary = i;
    }
    /* From the end, so that the earlier offsets stay valid. */
    for (size_t i = 0; i < count; ++i) {
        const editor_change *one = &changes[count - 1 - i];
        edits[i] = (ime_edit){.type = IME_EDIT_REPLACE,
            .data.replace = {{one->start, one->end}, {one->text, one->length}}};
    }
    edits[count] = (ime_edit){.type = IME_EDIT_SET_SELECTION,
                              .data.selection = {all[primary].anchor, all[primary].cursor}};
    const ime_transaction transaction = {ed->doc.revision, edits, count + 1};
    break_undo(ed);
    const bool applied = doc_apply(&ed->doc, &transaction) == IME_OK;
    break_undo(ed);
    free(edits);
    if (!applied) return false;
    store(ed, all, carets);
    ed->has_goal = false;
    if (!ed->measure_all) { /* The changed lines may now be the longest. */
        const size_t first = line_of(ed, changes[0].start);
        const size_t last = line_of(ed, mapped(changes, count, changes[count - 1].end, false));
        measure_lines(ed, first, last);
    }
    ed->reveal_caret = true;
    return true;
}

/* The lines a selection touches. One ending at the start of a line leaves that
 * line out. */
static void lines_of(editor *ed, const caret *one, size_t *first, size_t *last)
{
    *first = line_of(ed, caret_start(one));
    *last = line_of(ed, caret_end(one));
    if (*last > *first && caret_end(one) == line_start(ed, *last)) --*last;
}

/* Moves or duplicates the block of lines holding the selections. */
static void shift_block(editor *ed, editor_line_action action, caret *all, size_t carets)
{
    size_t first = SIZE_MAX, last = 0;
    for (size_t i = 0; i < carets; ++i) {
        size_t from, to;
        lines_of(ed, &all[i], &from, &to);
        if (from < first) first = from;
        if (to > last) last = to;
    }
    const bool up = action == EDITOR_MOVE_UP, down = action == EDITOR_MOVE_DOWN;
    if ((up && !first) || (down && last + 1 >= line_count(ed))) return;
    const size_t start = line_start(ed, first), end = line_end(ed, last);
    const size_t from = up ? line_start(ed, first - 1) : start;
    const size_t to = down ? line_end(ed, last + 1) : end;
    const size_t block = end - start, other = to - from - (up || down ? block + 1 : block);
    char *text = malloc(up || down ? to - from + 1 : block + 1);
    if (!text) return;
    editor_change change = {from, to, text, to - from};
    size_t length;
    ptrdiff_t shift = 0;
    if (up) {
        tb_copy(ed->doc.buffer, start, end, text);
        text[block] = '\n';
        tb_copy(ed->doc.buffer, from, from + other, text + block + 1);
        shift = -(ptrdiff_t)(other + 1);
    } else if (down) {
        tb_copy(ed->doc.buffer, to - other, to, text);
        text[other] = '\n';
        tb_copy(ed->doc.buffer, start, end, text + other + 1);
        shift = (ptrdiff_t)(other + 1);
    } else {
        const bool below = action == EDITOR_COPY_DOWN;
        tb_copy(ed->doc.buffer, start, end, text + (below ? 1 : 0));
        text[below ? 0 : block] = '\n';
        change = (editor_change){below ? end : start, below ? end : start, text, block + 1};
        shift = below ? (ptrdiff_t)(block + 1) : 0;
    }
    length = doc_length(&ed->doc) + change.length - (change.end - change.start);
    for (size_t i = 0; i < carets; ++i) {
        size_t *ends[] = {&all[i].anchor, &all[i].cursor};
        for (int j = 0; j < 2; ++j) {
            const ptrdiff_t moved_to = (ptrdiff_t)*ends[j] + shift;
            *ends[j] = moved_to < 0 ? 0 : (size_t)moved_to > length ? length : (size_t)moved_to;
        }
        all[i].goal = -1;
    }
    change_to(ed, &change, 1, all, carets);
    free(text);
}

static bool blank_byte(char byte) { return byte == ' ' || byte == '\t' || byte == '\n' || byte == '\r'; }

bool editor_reformat(editor *ed, const char *text, size_t length)
{
    if (ed->read_only || ed->doc.composing) return false;
    size_t old_length;
    char *old = editor_copy_text(ed, &old_length);
    if (!old) return false;
    editor_change *changes = NULL;
    size_t count = 0, capacity = 0, i = 0, j = 0;
    bool alike = true, enough = true;
    while (alike && (i < old_length || j < length)) {
        size_t a = i, b = j;
        while (a < old_length && blank_byte(old[a])) ++a;
        while (b < length && blank_byte(text[b])) ++b;
        /* What the two runs of blanks share at their ends stays. */
        size_t head = 0, tail = 0;
        while (head < a - i && head < b - j && old[i + head] == text[j + head]) ++head;
        while (tail < a - i - head && tail < b - j - head && old[a - 1 - tail] == text[b - 1 - tail]) ++tail;
        if (head + tail < a - i || head + tail < b - j) {
            if (count == capacity) {
                capacity = capacity ? capacity * 2 : 64;
                editor_change *more = realloc(changes, capacity * sizeof(*more));
                if (!more) {
                    enough = false;
                    break;
                }
                changes = more;
            }
            changes[count++] = (editor_change){i + head, a - tail, text + j + head, b - j - head - tail};
        }
        i = a;
        j = b;
        while (i < old_length && j < length && !blank_byte(old[i]) && old[i] == text[j]) {
            ++i;
            ++j;
        }
        /* Another word differs, or one side ran out. */
        const bool blanks_next = (i < old_length && blank_byte(old[i])) || (j < length && blank_byte(text[j]));
        if (!blanks_next && (i < old_length || j < length)) alike = false;
    }
    free(old);
    bool done = false;
    if (enough && !alike) {
        done = editor_replace_text(ed, text, length);
    } else if (enough && !count) {
        done = true;
    } else if (enough) {
        size_t carets;
        caret *all = gather(ed, &carets);
        if (all) {
            for (size_t k = 0; k < carets; ++k) {
                /* A space put in right after a caret or a selection stays
                 * outside it. */
                const size_t start = caret_start(&all[k]);
                const bool selected = all[k].anchor != all[k].cursor;
                all[k].anchor = mapped(changes, count, all[k].anchor, !selected || all[k].anchor != start);
                all[k].cursor = mapped(changes, count, all[k].cursor, !selected || all[k].cursor != start);
                all[k].goal = -1;
            }
            ed->measure_all = true;
            done = change_to(ed, changes, count, all, carets);
            free(all);
        }
    }
    free(changes);
    return done;
}

static size_t indent_of(const char *text, size_t length)
{
    size_t indent = 0;
    while (indent < length && (text[indent] == ' ' || text[indent] == '\t')) ++indent;
    return indent;
}

void editor_lines(editor *ed, editor_line_action action)
{
    if (ed->read_only || ed->doc.composing) return;
    size_t carets;
    caret *all = gather(ed, &carets);
    if (!all) return;
    if (action >= EDITOR_MOVE_UP) {
        shift_block(ed, action, all, carets);
        free(all);
        return;
    }
    /* Every line touched, once each, as the selections are in order. */
    size_t *lines = NULL, count = 0, capacity = 0;
    for (size_t i = 0; i < carets; ++i) {
        size_t first, last;
        lines_of(ed, &all[i], &first, &last);
        if (count && first <= lines[count - 1]) first = lines[count - 1] + 1;
        for (size_t line = first; line <= last; ++line) {
            if (count == capacity) {
                capacity = capacity ? capacity * 2 : 64;
                size_t *more = realloc(lines, capacity * sizeof(*more));
                if (!more) goto done;
                lines = more;
            }
            lines[count++] = line;
        }
    }
    /* Commenting uses one column for all, and removes only when all have it. */
    size_t column = SIZE_MAX;
    bool commented = true;
    for (size_t i = 0; action == EDITOR_COMMENT && i < count; ++i) {
        size_t length;
        const char *text = line_text(ed, lines[i], &length);
        const size_t indent = indent_of(text, length);
        if (indent == length) continue;
        if (indent < column) column = indent;
        commented = commented && length - indent >= 2 && !memcmp(text + indent, "//", 2);
    }
    const bool blank = column == SIZE_MAX; /* Only blank lines are touched. */
    editor_change *changes = count ? malloc(count * sizeof(*changes)) : NULL;
    size_t used = 0;
    for (size_t i = 0; changes && i < count; ++i) {
        size_t length;
        const char *text = line_text(ed, lines[i], &length);
        const size_t start = line_start(ed, lines[i]), indent = indent_of(text, length);
        if (action == EDITOR_INDENT) {
            if (length) changes[used++] = (editor_change){start, start, indentation, ed->indent};
        } else if (action == EDITOR_OUTDENT) {
            size_t spaces = 0;
            while (spaces < length && spaces < ed->indent && text[spaces] == ' ') ++spaces;
            if (!spaces && length && text[0] == '\t') spaces = 1;
            if (spaces) changes[used++] = (editor_change){start, start + spaces, "", 0};
        } else if (blank) {
            changes[used++] = (editor_change){start + length, start + length, "// ", 3};
        } else if (indent == length) {
            continue;
        } else if (commented) {
            const size_t marks = indent + 2 < length && text[indent + 2] == ' ' ? 3 : 2;
            changes[used++] = (editor_change){start + indent, start + indent + marks, "", 0};
        } else {
            changes[used++] = (editor_change){start + column, start + column, "// ", 3};
        }
    }
    if (used) {
        for (size_t i = 0; i < carets; ++i) {
            /* Indenting keeps the start of a selection, taking the new space in.
             * Otherwise it moves with its text. */
            const bool selected = action == EDITOR_INDENT && all[i].anchor != all[i].cursor;
            const bool backward = all[i].cursor < all[i].anchor;
            all[i].anchor = mapped(changes, used, all[i].anchor, selected && !backward);
            all[i].cursor = mapped(changes, used, all[i].cursor, selected && backward);
            all[i].goal = -1;
        }
        change_to(ed, changes, used, all, carets);
    }
    free(changes);
done:
    free(lines);
    free(all);
}

/* The run of one kind of character at an offset, empty at the end of a line. */
static ime_range word_at(editor *ed, size_t offset)
{
    const size_t line = line_of(ed, offset), start = line_start(ed, line);
    size_t length, width, at = offset - start;
    const char *text = line_text(ed, line, &length);
    if (at >= length) return (ime_range){offset, offset};
    const int kind = kind_at(text, at, length, &width);
    size_t from = at, to = at;
    while (from > 0) {
        size_t before = from - 1;
        while (before > 0 && ((unsigned char)text[before] & 0xc0) == 0x80) --before;
        if (kind_at(text, before, length, &width) != kind) break;
        from = before;
    }
    while (to < length && kind_at(text, to, length, &width) == kind) to += width;
    return (ime_range){start + from, start + to};
}

/* Whether [start, end) begins and ends where a run of characters does. */
static bool whole_word(editor *ed, size_t start, size_t end)
{
    return word_at(ed, start).start == start && word_at(ed, previous_offset(ed, end)).end == end;
}

void editor_add_occurrence(editor *ed)
{
    if (ed->doc.composing) return;
    const ime_range selected = sorted(ed->doc.selection);
    const size_t start = (size_t)selected.start, end = (size_t)selected.end;
    if (start == end) {
        /* The word at the caret, or the one just before it. */
        size_t at = start;
        const size_t line = line_of(ed, at), from = line_start(ed, line);
        size_t length, width;
        const char *text = line_text(ed, line, &length);
        if (at > from && (at - from >= length || kind_at(text, at - from, length, &width) != 1)) {
            at = previous_offset(ed, at);
        }
        const ime_range word = word_at(ed, at);
        if (word.start == word.end) return;
        ed->other_count = 0;
        doc_select(&ed->doc, word.start, word.end);
        ed->word_revision = ed->doc.revision;
        ed->reveal_caret = true;
        return;
    }
    const bool words = ed->word_revision == ed->doc.revision;
    const size_t size = end - start;
    char *needle = malloc(size);
    size_t carets;
    caret *all = needle ? gather(ed, &carets) : NULL;
    caret *more = all ? realloc(all, (carets + 1) * sizeof(*more)) : NULL;
    if (!more) {
        free(all);
        free(needle);
        return;
    }
    tb_copy(ed->doc.buffer, start, end, needle);
    size_t from = end, found;
    bool wrapped = false;
    for (;;) {
        if (!tb_find(ed->doc.buffer, from, needle, size, 0, &found) || (wrapped && found >= end)) {
            if (wrapped) break;
            wrapped = true;
            from = 0;
            continue;
        }
        from = found + size;
        bool taken = false;
        for (size_t i = 0; i < carets; ++i) {
            taken = taken || (found < caret_end(&more[i]) && found + size > caret_start(&more[i]));
        }
        if (taken || (words && !whole_word(ed, found, found + size))) continue;
        for (size_t i = 0; i < carets; ++i) more[i].primary = false;
        more[carets] = (caret){found, found + size, -1, true};
        store(ed, more, carets + 1);
        if (words) ed->word_revision = ed->doc.revision;
        ed->has_goal = false;
        ed->reveal_caret = true;
        break;
    }
    free(more);
    free(needle);
}

void editor_set_quoted(editor *ed, bool (*quoted)(void *context, size_t offset), void *context)
{
    ed->quoted = quoted;
    ed->quoted_context = context;
    ed->pair_revision = 0;
}

/* The partner of the bracket at an offset, within reach, or SIZE_MAX. */
static size_t partner(editor *ed, size_t at, char bracket)
{
    static const char brackets[] = "()[]{}";
    const size_t index = (size_t)(strchr(brackets, bracket) - brackets);
    const bool forward = !(index & 1);
    const char other = brackets[index ^ 1];
    const size_t length = doc_length(&ed->doc);
    size_t from = forward ? at + 1 : at > BRACKET_REACH ? at - BRACKET_REACH : 0;
    size_t to = forward ? (length - at - 1 > BRACKET_REACH ? at + 1 + BRACKET_REACH : length) : at;
    char piece[4096];
    size_t depth = 0;
    while (from < to) {
        const size_t size = to - from < sizeof(piece) ? to - from : sizeof(piece);
        const size_t base = forward ? from : to - size;
        tb_copy(ed->doc.buffer, base, base + size, piece);
        for (size_t i = 0; i < size; ++i) {
            const size_t j = forward ? i : size - 1 - i;
            if (piece[j] != bracket && piece[j] != other) continue;
            if (ed->quoted && ed->quoted(ed->quoted_context, base + j)) continue;
            if (piece[j] == bracket) ++depth;
            else if (depth) --depth;
            else return base + j;
        }
        if (forward) from += size;
        else to -= size;
    }
    return SIZE_MAX;
}

/* Finds the brackets to mark: the one after the caret, else the one before. */
static void find_pair(editor *ed)
{
    if (ed->pair_revision == ed->doc.revision + 1) return;
    ed->pair_revision = ed->doc.revision + 1;
    ed->pair[0] = ed->pair[1] = SIZE_MAX;
    const size_t cursor = (size_t)ed->doc.selection.cursor;
    if (ed->read_only || ed->doc.composing || extra_count(ed) || ed->doc.selection.anchor != cursor) return;
    for (int side = 0; side < 2; ++side) {
        if (side ? !cursor : cursor >= doc_length(&ed->doc)) continue;
        const size_t at = side ? cursor - 1 : cursor;
        char byte;
        tb_copy(ed->doc.buffer, at, at + 1, &byte);
        if (!byte || !strchr("()[]{}", byte) || (ed->quoted && ed->quoted(ed->quoted_context, at))) continue;
        const size_t found = partner(ed, at, byte);
        if (found == SIZE_MAX) continue;
        ed->pair[0] = at;
        ed->pair[1] = found;
        return;
    }
}

bool editor_bracket_pair(editor *ed, size_t *first, size_t *second)
{
    find_pair(ed);
    *first = ed->pair[0];
    *second = ed->pair[1];
    return ed->pair[0] != SIZE_MAX;
}

/* Selects the word or line at an offset, or from the first one to it. */
static void select_units(editor *ed, size_t offset, bool starting)
{
    ime_range unit;
    if (ed->unit == BY_WORD) {
        unit = word_at(ed, offset);
    } else {
        const size_t line = line_of(ed, offset);
        unit = (ime_range){line_start(ed, line),
                           line + 1 < line_count(ed) ? line_start(ed, line + 1) : doc_length(&ed->doc)};
    }
    if (starting) ed->unit_from = unit;
    const bool backward = unit.start < ed->unit_from.start;
    doc_select(&ed->doc, backward ? ed->unit_from.end : ed->unit_from.start,
               backward ? unit.start : unit.end > ed->unit_from.end ? unit.end : ed->unit_from.end);
    ed->reveal_caret = true;
}

/* Selects the part of every line between the pressed point and the pointer, as
 * a rectangle. Lines that end before it are left out. */
static void select_column(editor *ed, size_t line, double x)
{
    const size_t anchor = ed->column_line;
    if (line > anchor + COLUMN_LINES) line = anchor + COLUMN_LINES;
    if (anchor > line + COLUMN_LINES) line = anchor - COLUMN_LINES;
    const size_t span = line > anchor ? line - anchor : anchor - line;
    caret *all = malloc((span + 1) * sizeof(*all));
    if (!all) return;
    const double left = x < ed->column_x ? x : ed->column_x;
    const double slack = tl_engine_metrics(ed->fonts).size * 0.3;
    size_t count = 0;
    bool reached = false;
    /* From the pressed line, so that the last taken is nearest the pointer. */
    for (size_t i = 0; i <= span; ++i) {
        const size_t at = line > anchor ? anchor + i : anchor - i;
        const tl_line *shape = shaped(ed, at);
        if (left > tl_line_width(shape) + slack) continue;
        const size_t start = line_start(ed, at);
        all[count++] = (caret){start + tl_line_offset(shape, ed->column_x), start + tl_line_offset(shape, x),
                               -1, false};
        reached = at == line;
    }
    if (!count) {
        const size_t end = line_end(ed, line);
        all[count++] = (caret){end, end, -1, false};
        reached = true;
    }
    all[count - 1].primary = true;
    store(ed, all, count);
    free(all);
    ed->has_goal = false;
    if (reached) {
        ed->reveal_caret = true;
    } else { /* Follow the pointer past lines that are left out. */
        const double height = line_height(ed), top = (double)line * height;
        if (top < ed->scroll) ed->scroll = top;
        if (top + height > ed->scroll + ed->height) ed->scroll = top + height - ed->height;
    }
}

void editor_pointer(editor *ed, const wh_pointer *pointer)
{
    /* Scrolling by a bar leaves the caret and any composition alone. */
    if (pointer->kind == WH_POINTER_DOWN) {
        ed->bar_drag = scrollbar_contains(&ed->bars.vertical, pointer->x, pointer->y) ? VERTICAL_BAR
                     : scrollbar_contains(&ed->bars.horizontal, pointer->x, pointer->y) ? HORIZONTAL_BAR : NO_BAR;
    }
    if (ed->bar_drag != NO_BAR) {
        const bool vertical = ed->bar_drag == VERTICAL_BAR;
        const scrollbar *bar = vertical ? &ed->bars.vertical : &ed->bars.horizontal;
        double *offset = vertical ? &ed->scroll : &ed->scroll_x;
        if (pointer->kind == WH_POINTER_DOWN) {
            ed->dragging = false;
            *offset = scrollbar_press(bar, pointer->x, pointer->y, &ed->bar_grab);
        } else if (pointer->kind == WH_POINTER_DRAG) {
            if (ed->bar_grab >= 0) *offset = scrollbar_drag(bar, pointer->x, pointer->y, ed->bar_grab);
        } else {
            ed->bar_drag = NO_BAR;
        }
        clamp_scroll(ed);
        return;
    }
    if (pointer->kind == WH_POINTER_UP) {
        ed->dragging = false;
        return;
    }
    if (ed->doc.composing) return;
    if (pointer->kind == WH_POINTER_DOWN) {
        ed->column_drag = pointer->button == WH_BUTTON_MIDDLE || (pointer->modifiers & WH_MOD_ALT);
        ed->column_line = line_at(ed, pointer->y - ed->top);
    }
    if (ed->column_drag) {
        double x = pointer->x - ed->left - origin(ed);
        if (pointer->x - ed->left < ed->gutter || x < 0) x = 0;
        if (pointer->kind == WH_POINTER_DOWN) {
            ed->dragging = true;
            ed->column_x = x;
        }
        if (ed->dragging) select_column(ed, line_at(ed, pointer->y - ed->top), x);
        return;
    }
    size_t offset = offset_at(ed, pointer->x - ed->left, pointer->y - ed->top);
    if (pointer->kind == WH_POINTER_DOWN) {
        ed->dragging = true;
        ed->has_goal = false;
        ed->other_count = 0;
        const bool extend = (pointer->modifiers & WH_MOD_SHIFT) != 0;
        ed->unit = extend || pointer->click_count < 2 ? BY_CHARACTER : pointer->click_count == 2 ? BY_WORD : BY_LINE;
    } else if (!ed->dragging) {
        return;
    }
    if (ed->unit == BY_CHARACTER) {
        move_to(ed, offset, pointer->kind != WH_POINTER_DOWN || (pointer->modifiers & WH_MOD_SHIFT) != 0);
        return;
    }
    /* The character under the pointer, not the nearest boundary. */
    const size_t line = line_of(ed, offset);
    if (ed->unit == BY_WORD && offset > line_start(ed, line) &&
        (offset == line_end(ed, line) ||
         pointer->x - ed->left - origin(ed) < tl_line_x(shaped(ed, line), offset - line_start(ed, line)))) {
        offset = previous_offset(ed, offset);
    }
    select_units(ed, offset, pointer->kind == WH_POINTER_DOWN);
}

void editor_scroll(editor *ed, const wh_scroll *scroll)
{
    ed->scroll -= scroll->precise ? scroll->delta_y : scroll->delta_y * line_height(ed);
    ed->scroll_x -= scroll->precise ? scroll->delta_x : scroll->delta_x * line_height(ed);
    /* Stop a little past the longest line known. */
    const double limit = ed->gutter + ed->widest + 2 * PADDING - ed->width;
    if (ed->scroll_x > limit) ed->scroll_x = limit;
    clamp_scroll(ed);
}

void editor_set_focused(editor *ed, bool focused) { ed->focused = focused; }
void editor_set_caret_visible(editor *ed, bool visible) { ed->caret_hidden = !visible; }
void editor_set_caret_shape(editor *ed, editor_caret_shape shape) { ed->caret_shape = shape; }

void editor_hold_undo(editor *ed, bool on) { doc_hold(&ed->doc, on); }

void editor_set_selection(editor *ed, size_t anchor, size_t cursor)
{
    if (ed->doc.composing) return;
    ed->other_count = 0;
    doc_select(&ed->doc, character_start(ed, anchor), character_start(ed, cursor));
    ed->has_goal = false;
    ed->reveal_caret = true;
}
void editor_set_line_numbers(editor *ed, bool shown) { ed->line_numbers = shown; }

void editor_set_auto_indent(editor *ed, bool on) { ed->auto_indent = on; }

void editor_set_indent(editor *ed, int spaces)
{
    if (spaces >= 1 && spaces <= TAB_SPACES_MAX) ed->indent = (size_t)spaces;
}
double editor_gutter_width(const editor *ed) { return ed->gutter; }

bool editor_over_scrollbar(const editor *ed, double x, double y)
{
    return scrollbar_contains(&ed->bars.vertical, x, y) || scrollbar_contains(&ed->bars.horizontal, x, y);
}

void editor_scrollbar_areas(const editor *ed, uisurface_rect *vertical, uisurface_rect *horizontal)
{
    *vertical = ed->bars.vertical.track;
    *horizontal = ed->bars.horizontal.track;
}

/* The part of [start, end) on a line, as x positions. */
static void span(editor *ed, size_t line, size_t start, size_t end, float *left, float *right)
{
    const size_t first = line_start(ed, line), last = line_end(ed, line);
    if (start >= end || end <= first || start > last) return;
    const tl_line *shape = shaped(ed, line);
    const double from = origin(ed);
    *left = (float)(from + tl_line_x(shape, start > first ? start - first : 0));
    *right = (float)(from + tl_line_x(shape, (end < last ? end : last) - first));
    if (end > last) *right += (float)(tl_engine_metrics(ed->fonts).size / 2); /* The selected line break. */
}

/* A committed offset in the text as shown, which holds the composition. */
static size_t shown_offset(const editor *ed, size_t offset)
{
    if (!ed->doc.composing || offset <= (size_t)ed->doc.replacement.start) return offset;
    if (offset < (size_t)ed->doc.replacement.end) return (size_t)ed->doc.replacement.start;
    return offset - (size_t)(ed->doc.replacement.end - ed->doc.replacement.start) + ed->doc.preedit.length;
}

/* Visits the other selections on a line, giving their painted parts. Start with
 * *at at SIZE_MAX. */
static bool next_other(editor *ed, size_t line, size_t *at, float *left, float *right, float *caret_x)
{
    const size_t count = extra_count(ed);
    if (!count || line >= line_count(ed)) return false;
    const size_t first = line_start(ed, line), last = line_end(ed, line);
    if (*at == SIZE_MAX) { /* They are in order, so search for the first. */
        size_t low = 0, high = count;
        while (low < high) {
            const size_t middle = low + (high - low) / 2;
            if (shown_offset(ed, caret_end(&ed->others[middle])) < first) low = middle + 1;
            else high = middle;
        }
        *at = low;
    }
    if (*at >= count) return false;
    const caret *one = &ed->others[*at];
    const size_t start = shown_offset(ed, caret_start(one)), end = shown_offset(ed, caret_end(one));
    if (start > last) return false;
    ++*at;
    *left = *right = 0;
    span(ed, line, start, end, left, right);
    const size_t cursor = shown_offset(ed, one->cursor);
    *caret_x = ed->focused && !ed->caret_hidden && cursor >= first && cursor <= last
                   ? (float)(origin(ed) + tl_line_x(shaped(ed, line), cursor - first)) : -1;
    return true;
}

static uint32_t others_hash(editor *ed, size_t line)
{
    uint32_t hash = 0;
    size_t at = SIZE_MAX;
    float part[3];
    while (next_other(ed, line, &at, &part[0], &part[1], &part[2])) {
        uint32_t bits[3];
        memcpy(bits, part, sizeof(bits));
        hash = ((hash * 31 + bits[0]) * 31 + bits[1]) * 31 + bits[2] + 1;
    }
    return hash;
}

static row_style style_for(editor *ed, size_t line)
{
    row_style style;
    memset(&style, 0, sizeof(style)); /* Rows compare bytewise. */
    style.caret = -1;
    if (line >= line_count(ed)) return style;
    if (ed->line_numbers) {
        style.number = (uint32_t)(line + 1);
        style.current = line_of(ed, visible_cursor(ed)) == line;
    }
    if (ed->doc.composing) {
        const size_t start = (size_t)ed->doc.replacement.start;
        const ime_range target = sorted(ed->doc.preedit_selection);
        span(ed, line, start, start + ed->doc.preedit.length, &style.mark_left, &style.mark_right);
        span(ed, line, start + (size_t)target.start, start + (size_t)target.end,
             &style.target_left, &style.target_right);
    } else {
        const ime_range selected = sorted(ed->doc.selection);
        span(ed, line, (size_t)selected.start, (size_t)selected.end,
             &style.selection_left, &style.selection_right);
    }
    const size_t cursor = visible_cursor(ed);
    if (ed->focused && !ed->caret_hidden && (!ed->doc.composing || ed->doc.preedit_selection_visible) &&
        line_of(ed, cursor) == line) {
        size_t unused;
        style.caret = (float)x_of(ed, cursor, &unused);
        style.shape = (uint32_t)ed->caret_shape;
        if (ed->caret_shape != EDITOR_CARET_BAR) {
            char head[4];
            const size_t room = doc_visible_length(&ed->doc) - cursor, have = room < 4 ? room : 4;
            doc_visible_copy(&ed->doc, cursor, cursor + have, head);
            size_t step = 0;
            if (have && head[0] != '\n') {
                const unsigned char first = (unsigned char)head[0];
                step = first < 0x80 ? 1 : (first & 0xe0) == 0xc0 ? 2 : (first & 0xf0) == 0xe0 ? 3 : 4;
                if (step > have) step = have;
            }
            if (step) style.caret_right = (float)x_of(ed, cursor + step, &unused);
        }
    }
    return style;
}

/* The x range of a mark on its line. */
static void mark_range(editor *ed, const editor_mark *mark, float *left, float *right)
{
    const size_t length = line_end(ed, mark->line) - line_start(ed, mark->line);
    const size_t start = mark->start < length ? mark->start : length;
    const size_t end = mark->end < length ? mark->end : length;
    const tl_line *shape = shaped(ed, mark->line);
    const double from = origin(ed);
    *left = (float)(from + tl_line_x(shape, start));
    *right = (float)(from + tl_line_x(shape, end > start ? end : start));
    const float least = (float)(tl_engine_metrics(ed->fonts).size / 2);
    if (*right < *left + least) *right = *left + least;
}

static uint32_t mark_hash(editor *ed, size_t line)
{
    uint32_t hash = 0;
    for (size_t i = 0; i < ed->mark_count; ++i) {
        const editor_mark *mark = &ed->marks[i];
        if (mark->line != line || line >= line_count(ed)) continue;
        float range[2];
        mark_range(ed, mark, &range[0], &range[1]);
        uint32_t bits[2];
        memcpy(bits, range, sizeof(bits));
        hash = (hash * 31 + bits[0]) * 31 + bits[1];
        hash = hash * 31 + mark->color;
    }
    return hash;
}

/* Visits the matches on a line. Returns false after the last one. */
static bool next_match(editor *ed, size_t line, size_t *at, float *left, float *right)
{
    if (!ed->needle_length || line >= line_count(ed)) return false;
    const tl_line *shape = shaped(ed, line);
    size_t length;
    const char *text = line_text(ed, line, &length);
    const size_t found = tb_find_text(text + *at, length - *at, ed->needle, ed->needle_length, ed->needle_flags);
    if (found == SIZE_MAX) return false;
    const size_t start = *at + found;
    *at = start + ed->needle_length;
    *left = (float)(origin(ed) + tl_line_x(shape, start));
    *right = (float)(origin(ed) + tl_line_x(shape, *at));
    return true;
}

static uint32_t found_hash(editor *ed, size_t line)
{
    uint32_t hash = 0;
    size_t at = 0;
    float range[2];
    while (next_match(ed, line, &at, &range[0], &range[1])) {
        uint32_t bits[2];
        memcpy(bits, range, sizeof(bits));
        hash = (hash * 31 + bits[0]) * 31 + bits[1] + ed->found_color;
    }
    return hash;
}

static size_t spans_for(editor *ed, size_t line)
{
    if (!ed->highlighter || line >= line_count(ed)) return 0;
    size_t length;
    const size_t start = line_start(ed, line);
    const char *text = line_text(ed, line, &length);
    return ed->highlighter(ed->highlighter_context, start, text, length, ed->spans, MAX_SPANS);
}

static uint32_t span_hash(const dr_span *spans, size_t count)
{
    uint32_t hash = 2166136261u;
    const unsigned char *bytes = (const unsigned char *)spans;
    for (size_t i = 0; i < count * sizeof(*spans); ++i) hash = (hash ^ bytes[i]) * 16777619u;
    return hash;
}

static void paint_row(editor *ed, uisurface *surface, double top, size_t line, const row_style *style,
                      size_t span_count)
{
    const uisurface_metrics metrics = uisurface_get_metrics(surface);
    const double height = line_height(ed);
    /* Clip rows at the edges of the frame. */
    const double from = top > ed->top ? top : ed->top;
    const double limit = ed->top + ed->height;
    const double to = top + height < limit ? top + height : limit;
    if (to <= from) return;
    const uisurface_rect logical = {ed->left, from, ed->width, to - from};
    uisurface_pixels area;
    if (uisurface_project(surface, logical, &area) != UISURFACE_OK || !area.width || !area.height) return;
    const size_t stride = (size_t)area.width * 4, size = stride * area.height;
    if (size > ed->pixels_size) {
        uint8_t *pixels = realloc(ed->pixels, size);
        if (!pixels) return;
        ed->pixels = pixels;
        ed->pixels_size = size;
    }
    /* Drawing uses coordinates relative to the left edge of the frame. */
    if (!dr_begin(ed->draw, ed->pixels, (int)area.width, (int)area.height, stride,
                  (float)area.x - (float)(ed->left * metrics.scale), (float)area.y,
                  (float)metrics.scale)) return;
    const float y = (float)top, h = (float)height;
    /* Cover the pixels that rounding added around the row. */
    dr_fill(ed->draw, -1, y - 1, (float)ed->width + 2, h + 2, ed->background);
    size_t at = 0;
    float left, right;
    while (next_match(ed, line, &at, &left, &right)) dr_fill(ed->draw, left, y, right - left, h, ed->found_color);
    if (style->selection_right > style->selection_left) {
        dr_fill(ed->draw, style->selection_left, y, style->selection_right - style->selection_left, h, ed->selection_color);
    }
    for (int i = 0; i < 4; i += 2) {
        const float from_x = style->pair[i], width = style->pair[i + 1] - from_x;
        if (width <= 0) continue;
        dr_fill(ed->draw, from_x, y + 1, width, 1, ed->number_color);
        dr_fill(ed->draw, from_x, y + h - 2, width, 1, ed->number_color);
        dr_fill(ed->draw, from_x, y + 1, 1, h - 2, ed->number_color);
        dr_fill(ed->draw, from_x + width - 1, y + 1, 1, h - 2, ed->number_color);
    }
    float caret_x;
    for (size_t other = SIZE_MAX; next_other(ed, line, &other, &left, &right, &caret_x);) {
        if (right > left) dr_fill(ed->draw, left, y, right - left, h, ed->selection_color);
    }
    if (line < line_count(ed)) {
        const tl_metrics font = tl_engine_metrics(ed->fonts);
        const float baseline = y + (float)((height - font.ascent - font.descent) / 2 + font.ascent);
        dr_line(ed->draw, shaped(ed, line), (float)origin(ed), baseline, ed->foreground,
                ed->spans, span_count);
    }
    for (size_t i = 0; i < ed->mark_count; ++i) {
        const editor_mark *mark = &ed->marks[i];
        if (mark->line != line || line >= line_count(ed)) continue;
        float left, right;
        mark_range(ed, mark, &left, &right);
        dr_fill(ed->draw, left, y + h - 2, right - left, 1.5f, mark->color);
    }
    if (style->mark_right > style->mark_left) {
        dr_fill(ed->draw, style->mark_left, y + h - 3, style->mark_right - style->mark_left, 1, ed->foreground);
    }
    if (style->target_right > style->target_left) {
        dr_fill(ed->draw, style->target_left, y + h - 4, style->target_right - style->target_left, 3, ed->foreground);
    }
    if (style->caret >= 0) {
        const float width = style->caret_right > style->caret ? style->caret_right - style->caret : h / 2;
        if (style->shape == EDITOR_CARET_BLOCK) {
            dr_fill(ed->draw, style->caret, y + 2, width, h - 4, (ed->caret_color & 0x00ffffffu) | 0x99000000u);
        } else if (style->shape == EDITOR_CARET_UNDERLINE) {
            dr_fill(ed->draw, style->caret, y + h - 4, width, 2, ed->caret_color);
        } else {
            dr_fill(ed->draw, style->caret, y + 2, 2, h - 4, ed->caret_color);
        }
    }
    for (size_t other = SIZE_MAX; next_other(ed, line, &other, &left, &right, &caret_x);) {
        if (caret_x >= 0) dr_fill(ed->draw, caret_x, y + 2, 2, h - 4, ed->caret_color);
    }
    if (ed->gutter > 0) {
        /* Over whatever scrolled under the numbers. */
        dr_fill(ed->draw, -1, y - 1, (float)ed->gutter + 1, h + 2, ed->background);
        char digits[16];
        const int length = style->number ? snprintf(digits, sizeof(digits), "%u", style->number) : 0;
        tl_line *number = length ? tl_line_create(ed->fonts, digits, (size_t)length) : NULL;
        if (number) {
            const tl_metrics font = tl_engine_metrics(ed->fonts);
            const float baseline = y + (float)((height - font.ascent - font.descent) / 2 + font.ascent);
            dr_line(ed->draw, number, (float)(ed->gutter - NUMBER_MARGIN - tl_line_width(number)), baseline,
                    style->current ? ed->foreground : ed->number_color, NULL, 0);
            tl_line_destroy(number);
        }
    }
    dr_end(ed->draw);
    uisurface_update(surface, metrics.generation, &logical, ed->pixels, stride, size);
}

size_t editor_render(editor *ed, uisurface *surface)
{
    const uisurface_metrics metrics = uisurface_get_metrics(surface);
    if (metrics.width <= 0 || metrics.height <= 0) return 0;
    const double height = line_height(ed);
    const uisurface_rect frame = {ed->left, ed->top,
        ed->frame_width > 0 ? ed->frame_width : metrics.width - ed->left,
        ed->frame_height > 0 ? ed->frame_height : metrics.height - ed->top};
    if (frame.height <= 0 || frame.width <= 0) return 0;
    if (ed->measure_all) { /* The whole text or the font changed. */
        ed->widest = 0;
        measure_lines(ed, 0, line_count(ed) - 1);
        ed->measure_all = false;
    }
    ed->gutter = gutter_width(ed);
    fit(ed, frame);
    if (ed->reveal_caret) reveal(ed);
    clamp_scroll(ed);
    measure_visible(ed);
    fit(ed, frame);
    if (ed->reveal_caret) { /* A bar that just appeared may cover the caret. */
        reveal(ed);
        clamp_scroll(ed);
        fit(ed, frame);
        ed->reveal_caret = false;
    }

    find_pair(ed);
    /* Rows are anchored to whole lines so that projection stays aligned. */
    const size_t first = (size_t)(ed->scroll / height);
    const double offset = floor(ed->scroll - (double)first * height);
    const size_t count = (size_t)ceil((ed->height + offset) / height);
    const bool all = metrics.generation != ed->generation || count != ed->row_count ||
                     offset != ed->row_offset || ed->scroll_x != ed->row_scroll_x ||
                     ed->top != ed->row_top || ed->height != ed->row_view ||
                     ed->left != ed->row_left || ed->width != ed->row_width ||
                     ed->gutter != ed->row_gutter;
    if (all) {
        free_rows(ed);
        ed->rows = calloc(count, sizeof(*ed->rows));
        if (!ed->rows) return 0;
        ed->row_count = count;
        ed->generation = metrics.generation;
        ed->row_offset = offset;
        ed->row_scroll_x = ed->scroll_x;
        ed->row_top = ed->top;
        ed->row_view = ed->height;
        ed->row_left = ed->left;
        ed->row_width = ed->width;
        ed->row_gutter = ed->gutter;
    }

    size_t painted = 0;
    for (size_t i = 0; i < count; ++i) {
        const size_t line = first + i;
        row_style style = style_for(ed, line);
        const size_t span_count = spans_for(ed, line);
        style.colors = span_hash(ed->spans, span_count);
        style.marks = mark_hash(ed, line);
        style.found = found_hash(ed, line);
        style.others = others_hash(ed, line);
        if (ed->focused && ed->pair[0] != SIZE_MAX && !ed->doc.composing && !extra_count(ed) &&
            line < line_count(ed)) {
            for (int i = 0; i < 2; ++i) {
                const size_t at = ed->pair[i];
                if (at < line_start(ed, line) || at >= line_end(ed, line)) continue;
                const tl_line *shape = shaped(ed, line);
                style.pair[2 * i] = (float)(origin(ed) + tl_line_x(shape, at - line_start(ed, line)));
                style.pair[2 * i + 1] = (float)(origin(ed) + tl_line_x(shape, at + 1 - line_start(ed, line)));
            }
        }
        size_t length = 0;
        const char *text = line < line_count(ed) ? line_text(ed, line, &length) : "";
        const double top = ed->top + (double)i * height - offset;
        screen_row *row = &ed->rows[i];
        if (row->text && row->length == length && !memcmp(row->text, text, length) &&
            !memcmp(&row->style, &style, sizeof(style))) {
            continue;
        }
        char *copy = malloc(length + 1);
        if (!copy) continue;
        memcpy(copy, text, length);
        free(row->text);
        row->text = copy;
        row->length = length;
        row->style = style;
        paint_row(ed, surface, top, line, &style, span_count);
        ++painted;
    }
    if (all || !scrollbar_same(&ed->bars.vertical, &ed->painted.vertical)) {
        scrollbar_paint(surface, &ed->bars.vertical, ed->background, ed->foreground);
    }
    if (all || !scrollbar_same(&ed->bars.horizontal, &ed->painted.horizontal)) {
        scrollbar_paint(surface, &ed->bars.horizontal, ed->background, ed->foreground);
    }
    if (all) scrollbar_fill(surface, ed->bars.corner, ed->background);
    ed->painted = ed->bars;
    return painted;
}
