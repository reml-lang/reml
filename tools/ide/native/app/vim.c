#include "vim.h"

#include <ctype.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* The key handling of Vim. Much of it follows the algorithms of Vim itself
 * (the word motions, the text objects, how an operator turns a motion into a
 * range), because the same keys have to give the same text. */

enum { MK_EXCL, MK_INCL, MK_LINE };
enum { OP_NONE = 0, OP_DELETE = 'd', OP_CHANGE = 'c', OP_YANK = 'y', OP_LEFT = '<', OP_RIGHT = '>',
       OP_TILDE = 256, OP_LOWER, OP_UPPER };
enum { PEND_NONE, PEND_REG, PEND_G, PEND_FIND, PEND_REPLACE, PEND_OBJECT, PEND_Z };

typedef struct { char *text; size_t length; bool lines; } reg_t;
typedef struct { uint32_t *keys; size_t count, capacity; } keylist;

struct vim {
    vim_host h;
    vim_options o;
    vim_mode mode, before_command;
    size_t cursor, anchor;
    size_t want;           /* The column that up and down try to keep. */
    bool want_end;         /* After $. */
    size_t host_anchor, host_cursor; /* What was last given to the host. */
    bool host_known;
    /* The command being typed. */
    size_t count1, count2;
    bool has1, has2;
    int reg, op, pend;
    uint32_t pend_arg;
    char show[24];
    /* f, t, F and T. */
    uint32_t find_char;
    int find_kind;
    reg_t regs[128];
    int unnamed;
    char *last_clip;
    /* The change that . repeats. */
    keylist rec, dot, pending_dot;
    /* Where the cursor was when each undo block began, as Vim puts it back on u. */
    size_t *ucur, *rcur;
    size_t un, ucap, rn, rcap;
    size_t dot_count, pending_count;
    int dot_reg, pending_reg;
    char *dot_insert;
    bool replaying, dot_valid, pending_valid;
    /* An insert in progress. */
    size_t ins_start, ins_length0, ins_count;
    int ins_kind; /* 0 inserted text, 1 lines opened with o or O. */
    bool group_open;
    /* The last search. */
    char *pattern;
    bool pattern_back, pattern_word, pattern_smart;
    /* The command line. */
    char cmd[512];
    size_t cmd_length;
    int cmd_type;
    size_t vis_first, vis_last; /* The lines of the last Visual area. */
    bool vis_valid;
    char message[160];
    bool failed; /* The last key failed, which flushes what Vim has typed ahead. */
};

#define HOST (v->h)
#define CTX (v->h.context)

/* ---- Text access ---- */

static size_t total(vim *v) { return HOST.length(CTX); }

static size_t nlines(vim *v)
{
    size_t n = HOST.line_count(CTX);
    if (n > 1 && HOST.line_start(CTX, n - 1) == HOST.length(CTX)) --n;
    return n;
}

static size_t ls(vim *v, size_t line) { return HOST.line_start(CTX, line); }
static size_t le(vim *v, size_t line) { return HOST.line_end(CTX, line); }

static size_t lof(vim *v, size_t offset)
{
    size_t line = HOST.line_of(CTX, offset), n = nlines(v);
    return line < n ? line : n - 1;
}

static bool is_combining(uint32_t c)
{
    return (c >= 0x300 && c <= 0x36f) || (c >= 0x1ab0 && c <= 0x1aff) || (c >= 0x1dc0 && c <= 0x1dff) ||
           (c >= 0x20d0 && c <= 0x20ff) || (c >= 0xfe00 && c <= 0xfe0f) || (c >= 0xfe20 && c <= 0xfe2f) ||
           c == 0x3099 || c == 0x309a;
}

static uint32_t cp_at(vim *v, size_t offset, size_t *width)
{
    size_t t = total(v);
    if (offset >= t) { *width = 0; return 0; }
    char b[4];
    size_t n = t - offset < 4 ? t - offset : 4;
    HOST.copy(CTX, offset, offset + n, b);
    unsigned char c = (unsigned char)b[0];
    size_t w = c < 0x80 ? 1 : c < 0xe0 ? 2 : c < 0xf0 ? 3 : 4;
    if (w > n) w = n;
    uint32_t cp = w == 1 ? c : c & (0x7fu >> w);
    for (size_t i = 1; i < w; ++i) cp = cp << 6 | ((unsigned char)b[i] & 0x3f);
    *width = w;
    return cp;
}

static size_t next_ch(vim *v, size_t offset)
{
    size_t w;
    cp_at(v, offset, &w);
    offset += w;
    for (;;) {
        uint32_t c = cp_at(v, offset, &w);
        if (!w || !is_combining(c)) break;
        offset += w;
    }
    return offset;
}

static size_t prev_ch(vim *v, size_t offset)
{
    while (offset > 0) {
        --offset;
        char b;
        HOST.copy(CTX, offset, offset + 1, &b);
        while (offset > 0 && ((unsigned char)b & 0xc0) == 0x80) {
            --offset;
            HOST.copy(CTX, offset, offset + 1, &b);
        }
        size_t w;
        if (!is_combining(cp_at(v, offset, &w))) return offset;
    }
    return 0;
}

static bool wide(uint32_t c)
{
    return (c >= 0x1100 && c <= 0x115f) || (c >= 0x2e80 && c <= 0xa4cf && c != 0x303f) || (c >= 0xac00 && c <= 0xd7a3) ||
           (c >= 0xf900 && c <= 0xfaff) || (c >= 0xfe30 && c <= 0xfe6f) || (c >= 0xff00 && c <= 0xff60) ||
           (c >= 0xffe0 && c <= 0xffe6) || (c >= 0x1f300 && c <= 0x1f64f) || (c >= 0x1f900 && c <= 0x1f9ff) ||
           (c >= 0x20000 && c <= 0x3fffd);
}

static size_t cell_of(vim *v, uint32_t c, size_t column)
{
    if (c == '\t') return (size_t)v->o.tabstop - column % (size_t)v->o.tabstop;
    return is_combining(c) ? 0 : wide(c) ? 2 : 1;
}

static size_t vcol_of(vim *v, size_t offset)
{
    size_t line = lof(v, offset), end = le(v, line), column = 0;
    for (size_t p = ls(v, line); p < offset && p < end;) {
        size_t w;
        uint32_t c = cp_at(v, p, &w);
        column += cell_of(v, c, column);
        p += w;
    }
    return column;
}

/* The character of the line that covers the column, or the line's end. */
static size_t offset_at_vcol(vim *v, size_t line, size_t want)
{
    size_t end = le(v, line), column = 0;
    for (size_t p = ls(v, line); p < end;) {
        size_t w;
        uint32_t c = cp_at(v, p, &w);
        size_t cells = cell_of(v, c, column), next = next_ch(v, p);
        if (want < column + cells) return p;
        column += cells;
        p = next;
    }
    return end;
}

static size_t first_nonblank(vim *v, size_t line)
{
    size_t p = ls(v, line), end = le(v, line);
    while (p < end) {
        size_t w;
        uint32_t c = cp_at(v, p, &w);
        if (c != ' ' && c != '\t') break;
        p += w;
    }
    return p;
}

/* Normal mode keeps the cursor on a character. */
static size_t clamp(vim *v, size_t offset)
{
    size_t t = total(v);
    if (offset > t) offset = t;
    size_t line = lof(v, offset), end = le(v, line);
    if (offset > end) offset = end;
    if (offset == end && offset > ls(v, line)) offset = prev_ch(v, offset);
    return offset;
}

/* ---- Character classes ---- */

static int utf_class(uint32_t c)
{
    if (c < 0x100) {
        if (c == ' ' || c == '\t' || c == 0) return 0;
        if ((c >= '0' && c <= '9') || (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || c == '_' || c >= 192) return 2;
        return 1;
    }
    static const struct { uint32_t first, last; int value; } table[] = {
        {0x037e, 0x037e, 1}, {0x0387, 0x0387, 1}, {0x055a, 0x055f, 1}, {0x0589, 0x0589, 1}, {0x05be, 0x05be, 1},
        {0x05c0, 0x05c0, 1}, {0x05c3, 0x05c3, 1}, {0x05f3, 0x05f4, 1}, {0x060c, 0x060c, 1}, {0x061b, 0x061b, 1},
        {0x061f, 0x061f, 1}, {0x066a, 0x066d, 1}, {0x06d4, 0x06d4, 1}, {0x0700, 0x070d, 1}, {0x0964, 0x0965, 1},
        {0x0970, 0x0970, 1}, {0x0df4, 0x0df4, 1}, {0x0e4f, 0x0e4f, 1}, {0x0e5a, 0x0e5b, 1}, {0x0f04, 0x0f12, 1},
        {0x0f3a, 0x0f3d, 1}, {0x0f85, 0x0f85, 1}, {0x104a, 0x104f, 1}, {0x10fb, 0x10fb, 1}, {0x1361, 0x1368, 1},
        {0x166d, 0x166e, 1}, {0x1680, 0x1680, 0}, {0x169b, 0x169c, 1}, {0x16eb, 0x16ed, 1}, {0x1735, 0x1736, 1},
        {0x17d4, 0x17dc, 1}, {0x1800, 0x180a, 1}, {0x2000, 0x200b, 0}, {0x200c, 0x2027, 1}, {0x2028, 0x2029, 0},
        {0x202a, 0x202e, 1}, {0x202f, 0x202f, 0}, {0x2030, 0x205e, 1}, {0x205f, 0x205f, 0}, {0x2060, 0x206f, 1},
        {0x2070, 0x207f, 0x2070}, {0x2080, 0x2094, 0x2080}, {0x20a0, 0x27ff, 1}, {0x2800, 0x28ff, 0x2800},
        {0x2900, 0x2998, 1}, {0x29d8, 0x29db, 1}, {0x29fc, 0x29fd, 1}, {0x2e00, 0x2e7f, 1}, {0x3000, 0x3000, 0},
        {0x3001, 0x3020, 1}, {0x3030, 0x3030, 1}, {0x303d, 0x303d, 1}, {0x3040, 0x309f, 0x3040},
        {0x30a0, 0x30ff, 0x30a0}, {0x3300, 0x9fff, 0x4e00}, {0xac00, 0xd7a3, 0xac00}, {0xf900, 0xfaff, 0x4e00},
        {0xfd3e, 0xfd3f, 1}, {0xfe30, 0xfe6b, 1}, {0xff00, 0xff0f, 1}, {0xff1a, 0xff20, 1}, {0xff3b, 0xff40, 1},
        {0xff5b, 0xff65, 1}, {0x1d000, 0x1d24f, 1}, {0x1d400, 0x1d7ff, 1}, {0x1f000, 0x1f2ff, 1},
        {0x1f300, 0x1f9ff, 1}, {0x20000, 0x2a6df, 0x4e00}, {0x2a700, 0x2b73f, 0x4e00}, {0x2b740, 0x2b81f, 0x4e00},
        {0x2f800, 0x2fa1f, 0x4e00},
    };
    for (size_t i = 0; i < sizeof(table) / sizeof(table[0]); ++i) {
        if (c < table[i].first) break;
        if (c <= table[i].last) return table[i].value;
    }
    return 2;
}

static bool word_char(uint32_t c) { return utf_class(c) >= 2; }

static int cls(vim *v, size_t offset, bool big)
{
    size_t line = lof(v, offset);
    if (offset >= le(v, line)) return 0;
    size_t w;
    uint32_t c = cp_at(v, offset, &w);
    if (c == ' ' || c == '\t') return 0;
    int k = utf_class(c);
    return k != 0 && big ? 1 : k;
}

static bool empty_line_at(vim *v, size_t offset)
{
    size_t line = lof(v, offset);
    return offset == ls(v, line) && ls(v, line) == le(v, line);
}

/* ---- Moving one position, as Vim does inside its word motions. The place
 * past the last character counts as a position of its own. ---- */

static int p_inc(vim *v, size_t *offset)
{
    size_t line = lof(v, *offset), end = le(v, line);
    if (*offset < end) {
        *offset = next_ch(v, *offset);
        if (*offset > end) *offset = end;
        return *offset < end ? 0 : 2;
    }
    if (line + 1 < nlines(v)) {
        *offset = ls(v, line + 1);
        return 1;
    }
    return -1;
}

static int p_dec(vim *v, size_t *offset)
{
    size_t line = lof(v, *offset), start = ls(v, line);
    if (*offset > start) {
        *offset = prev_ch(v, *offset);
        return 0;
    }
    if (line > 0) {
        *offset = le(v, line - 1);
        return 1;
    }
    return -1;
}

/* Like inc and dec, but never stop at the place past the last character. */
static int p_incl(vim *v, size_t *offset)
{
    int r = p_inc(v, offset);
    if (r >= 1 && *offset != ls(v, lof(v, *offset))) r = p_inc(v, offset);
    return r;
}

static int p_decl(vim *v, size_t *offset)
{
    int r = p_dec(v, offset);
    if (r == 1 && *offset != ls(v, lof(v, *offset))) r = p_dec(v, offset);
    return r;
}

static bool skip_chars(vim *v, size_t *offset, int klass, bool big, bool forward)
{
    while (cls(v, *offset, big) == klass) {
        if ((forward ? p_inc(v, offset) : p_dec(v, offset)) == -1) return true;
    }
    return false;
}

static bool fwd_word(vim *v, size_t *offset, long count, bool big, bool eol)
{
    while (--count >= 0) {
        int sclass = cls(v, *offset, big);
        bool last_line = lof(v, *offset) == nlines(v) - 1;
        int i = p_inc(v, offset);
        if (i == -1 || (i >= 1 && last_line)) return false;
        if (i >= 1 && eol && count == 0) return true;
        if (sclass != 0) {
            while (cls(v, *offset, big) == sclass) {
                i = p_inc(v, offset);
                if (i == -1 || (i >= 1 && eol && count == 0)) return true;
            }
        }
        while (cls(v, *offset, big) == 0) {
            if (empty_line_at(v, *offset)) break;
            i = p_inc(v, offset);
            if (i == -1 || (i >= 1 && (last_line || (eol && count == 0)))) return true;
        }
    }
    return true;
}

static bool bck_word(vim *v, size_t *offset, long count, bool big, bool stop)
{
    while (--count >= 0) {
        int sclass = cls(v, *offset, big);
        if (p_dec(v, offset) == -1) return false;
        bool finished = false;
        if (!stop || sclass == cls(v, *offset, big) || sclass == 0) {
            while (cls(v, *offset, big) == 0) {
                if (empty_line_at(v, *offset)) { finished = true; break; }
                if (p_dec(v, offset) == -1) return true;
            }
            if (!finished && skip_chars(v, offset, cls(v, *offset, big), big, false)) return true;
        }
        if (!finished) p_inc(v, offset);
        stop = false;
    }
    return true;
}

static bool end_word(vim *v, size_t *offset, long count, bool big, bool stop, bool empty)
{
    while (--count >= 0) {
        int sclass = cls(v, *offset, big);
        if (p_inc(v, offset) == -1) return false;
        bool finished = false;
        if (cls(v, *offset, big) == sclass && sclass != 0) {
            if (skip_chars(v, offset, sclass, big, true)) return false;
        } else if (!stop || sclass == 0) {
            while (cls(v, *offset, big) == 0) {
                if (empty && empty_line_at(v, *offset)) { finished = true; break; }
                if (p_inc(v, offset) == -1) return false;
            }
            if (!finished && skip_chars(v, offset, cls(v, *offset, big), big, true)) return false;
        }
        if (!finished) p_dec(v, offset);
        stop = false;
    }
    return true;
}

static bool bckend_word(vim *v, size_t *offset, long count, bool big)
{
    while (--count >= 0) {
        int sclass = cls(v, *offset, big);
        if (p_dec(v, offset) == -1) return false;
        if (sclass != 0) {
            while (cls(v, *offset, big) == sclass) {
                if (p_dec(v, offset) == -1) return true;
            }
        }
        while (cls(v, *offset, big) == 0) {
            if (empty_line_at(v, *offset)) break;
            if (p_dec(v, offset) == -1) return true;
        }
    }
    return true;
}

/* ---- Registers ---- */

static void reg_free(reg_t *r)
{
    free(r->text);
    r->text = NULL;
    r->length = 0;
    r->lines = false;
}

static void reg_store(reg_t *r, const char *text, size_t length, bool lines)
{
    char *copy = malloc(length + 1);
    if (!copy) return;
    memcpy(copy, text, length);
    copy[length] = 0;
    reg_free(r);
    r->text = copy;
    r->length = length;
    r->lines = lines;
}

static char *copy_range(vim *v, size_t start, size_t end)
{
    char *text = malloc(end - start + 1);
    if (!text) return NULL;
    if (end > start) HOST.copy(CTX, start, end, text);
    text[end - start] = 0;
    return text;
}

static void clipboard_out(vim *v, const char *text, size_t length, bool lines)
{
    if (!v->o.clipboard || !HOST.clipboard_set) return;
    char *full = malloc(length + 2);
    if (!full) return;
    memcpy(full, text, length);
    size_t n = length;
    if (lines && (n == 0 || full[n - 1] != '\n')) full[n++] = '\n';
    full[n] = 0;
    HOST.clipboard_set(CTX, full, n);
    free(v->last_clip);
    v->last_clip = full;
}

/* Stores text for a yank or a delete in the register that the command names,
 * or in the numbered ones. */
static void reg_set(vim *v, int name, const char *text, size_t length, bool lines, bool deleting)
{
    if (name == '_') return;
    if (name >= 'A' && name <= 'Z') {
        reg_t *r = &v->regs[name - 'A' + 'a'];
        if (r->text) {
            bool both_lines = r->lines || lines;
            size_t extra = (r->lines != lines) ? 1 : 0;
            char *joined = malloc(r->length + length + extra + 1);
            if (joined) {
                memcpy(joined, r->text, r->length);
                size_t n = r->length;
                if (!r->lines && lines) joined[n++] = '\n';
                memcpy(joined + n, text, length);
                n += length;
                if (r->lines && !lines) { /* Appending characters to lines adds a line. */ }
                joined[n] = 0;
                reg_store(r, joined, n, both_lines);
                free(joined);
            }
        } else {
            reg_store(r, text, length, lines);
        }
        v->unnamed = name - 'A' + 'a';
        clipboard_out(v, v->regs[v->unnamed].text, v->regs[v->unnamed].length, v->regs[v->unnamed].lines);
        return;
    }
    if (name >= 'a' && name <= 'z') {
        reg_store(&v->regs[name], text, length, lines);
        v->unnamed = name;
        clipboard_out(v, text, length, lines);
        return;
    }
    if (deleting) {
        bool small = !lines && !memchr(text, '\n', length);
        if (small) {
            reg_store(&v->regs['-'], text, length, false);
            v->unnamed = '-';
        } else {
            reg_free(&v->regs['9']);
            for (int i = '9'; i > '1'; --i) v->regs[i] = v->regs[i - 1];
            memset(&v->regs['1'], 0, sizeof(reg_t));
            reg_store(&v->regs['1'], text, length, lines);
            v->unnamed = '1';
        }
    } else {
        reg_store(&v->regs['0'], text, length, lines);
        v->unnamed = '0';
    }
    clipboard_out(v, text, length, lines);
}

/* The text a register holds. The clipboard wins when something else changed
 * it. The result is freed by the caller. */
static char *reg_get(vim *v, int name, size_t *length, bool *lines)
{
    bool from_clip = (name == '+' || name == '*' || ((!name || name == '"') && v->o.clipboard)) && HOST.clipboard_get;
    if (from_clip) {
        char *clip = HOST.clipboard_get(CTX);
        if (clip && *clip && !(v->last_clip && strcmp(clip, v->last_clip) == 0 && v->regs[v->unnamed].text)) {
            size_t n = strlen(clip);
            *lines = n > 0 && clip[n - 1] == '\n';
            *length = n;
            return clip;
        }
        free(clip);
    }
    int use = (!name || name == '"') ? v->unnamed : name >= 'A' && name <= 'Z' ? name - 'A' + 'a' : name;
    if (use < 0 || use >= 128 || !v->regs[use].text) return NULL;
    reg_t *r = &v->regs[use];
    char *copy = malloc(r->length + 1);
    if (!copy) return NULL;
    memcpy(copy, r->text, r->length + 1);
    *length = r->length;
    *lines = r->lines;
    return copy;
}

/* ---- Editing ---- */

static void stack_push(size_t **items, size_t *n, size_t *cap, size_t value)
{
    if (*n == *cap) {
        size_t grown = *cap ? *cap * 2 : 32;
        size_t *w = realloc(*items, grown * sizeof(size_t));
        if (!w) return;
        *items = w;
        *cap = grown;
    }
    (*items)[(*n)++] = value;
}

static void open_group(vim *v)
{
    if (v->group_open) return;
    if (HOST.undo_begin) HOST.undo_begin(CTX);
    v->group_open = true;
    stack_push(&v->ucur, &v->un, &v->ucap, v->cursor);
    v->rn = 0;
}

static void edit(vim *v, size_t start, size_t end, const char *text, size_t length)
{
    open_group(v);
    HOST.replace(CTX, start, end, text, length);
}

static void close_group(vim *v)
{
    if (!v->group_open) return;
    if (HOST.undo_end) HOST.undo_end(CTX);
    v->group_open = false;
}

static void say(vim *v, const char *text)
{
    snprintf(v->message, sizeof(v->message), "%s", text);
    if (!strncmp(text, "E486", 4) || !strncmp(text, "E353", 4)) v->failed = true; /* Pattern not found, empty register. */
}

static size_t indent_end(vim *v, size_t line) { return first_nonblank(v, line); }

static bool white_before(vim *v, size_t offset)
{
    return offset <= first_nonblank(v, lof(v, offset));
}

/* The range of lines as bytes, with the line break that ends them. At the end of
 * a text without a last line break the break before them goes instead. */
static void lines_span(vim *v, size_t first, size_t last, size_t *a, size_t *b)
{
    size_t n = nlines(v);
    *a = ls(v, first);
    *b = last + 1 < n ? ls(v, last + 1) : total(v);
    if (last + 1 >= n && *b == le(v, last) && first > 0) *a = ls(v, first) - 1;
}

/* ---- The cursor and the host ---- */

static bool in_visual(const vim *v) { return v->mode == VIM_VISUAL || v->mode == VIM_VISUAL_LINE; }

static void set_cursor(vim *v, size_t offset)
{
    v->cursor = in_visual(v) ? (offset > total(v) ? total(v) : offset) : clamp(v, offset);
    v->want = vcol_of(v, v->cursor);
    v->want_end = false;
}

static void push_host(vim *v)
{
    size_t a, c;
    if (v->mode == VIM_INSERT) {
        a = c = v->cursor;
    } else if (in_visual(v)) {
        size_t lo = v->anchor < v->cursor ? v->anchor : v->cursor, hi = v->anchor < v->cursor ? v->cursor : v->anchor;
        if (v->mode == VIM_VISUAL_LINE) {
            size_t first = lof(v, lo), last = lof(v, hi);
            lo = ls(v, first);
            hi = last + 1 < nlines(v) ? ls(v, last + 1) : total(v);
        } else {
            size_t end = le(v, lof(v, hi));
            hi = hi < end ? next_ch(v, hi) : hi;
        }
        a = lo;
        c = hi;
    } else {
        a = c = v->cursor;
    }
    v->host_anchor = a;
    v->host_cursor = c;
    v->host_known = true;
    HOST.select(CTX, a, c);
}

static void pull_host(vim *v)
{
    size_t a, c;
    HOST.get_selection(CTX, &a, &c);
    if (v->host_known && a == v->host_anchor && c == v->host_cursor) return;
    v->host_known = false;
    if (v->mode == VIM_INSERT) {
        v->cursor = c;
        return;
    }
    if (in_visual(v)) {
        v->mode = VIM_NORMAL;
        v->cursor = clamp(v, c);
        v->want = vcol_of(v, v->cursor);
        v->want_end = false;
        return;
    }
    if (a != c) {
        v->mode = VIM_VISUAL;
        v->anchor = a < c ? a : prev_ch(v, a);
        v->cursor = a < c ? prev_ch(v, c) : c;
    } else {
        v->cursor = clamp(v, c);
    }
    v->want = vcol_of(v, v->cursor);
    v->want_end = false;
}

/* ---- Recording the change that . repeats ---- */

static void keys_add(keylist *list, uint32_t key)
{
    if (list->count == list->capacity) {
        size_t capacity = list->capacity ? list->capacity * 2 : 16;
        uint32_t *grown = realloc(list->keys, capacity * sizeof(uint32_t));
        if (!grown) return;
        list->keys = grown;
        list->capacity = capacity;
    }
    list->keys[list->count++] = key;
}

static void keys_copy(keylist *to, const keylist *from)
{
    to->count = 0;
    for (size_t i = 0; i < from->count; ++i) keys_add(to, from->keys[i]);
}

static size_t total_count(vim *v, bool *has)
{
    *has = v->has1 || v->has2;
    return (v->has1 ? v->count1 : 1) * (v->has2 ? v->count2 : 1);
}

static void reset_command(vim *v)
{
    v->count1 = v->count2 = 0;
    v->has1 = v->has2 = false;
    v->reg = 0;
    v->op = OP_NONE;
    v->pend = PEND_NONE;
    v->show[0] = 0;
    v->rec.count = 0;
}

static void show_add(vim *v, uint32_t key)
{
    size_t n = strlen(v->show);
    if (n + 2 < sizeof(v->show)) {
        v->show[n] = key >= 0x20 && key < 0x7f ? (char)key : '^';
        v->show[n + 1] = 0;
    }
}

/* The command is complete. A change is kept for . when it was one. */
static void finish_change(vim *v)
{
    if (!v->replaying) {
        bool has;
        size_t count = total_count(v, &has);
        keys_copy(&v->dot, &v->rec);
        v->dot_count = has ? count : 0;
        v->dot_reg = v->reg;
        free(v->dot_insert);
        v->dot_insert = NULL;
        v->dot_valid = true;
    }
    reset_command(v);
}

/* ---- Modes ---- */

static void leave_visual(vim *v)
{
    if (!in_visual(v)) return;
    size_t lo = v->anchor < v->cursor ? v->anchor : v->cursor, hi = v->anchor < v->cursor ? v->cursor : v->anchor;
    v->vis_first = lof(v, lo);
    v->vis_last = lof(v, hi);
    v->vis_valid = true;
    v->mode = VIM_NORMAL;
    v->cursor = clamp(v, v->cursor);
}

static void enter_insert(vim *v, size_t at, int kind, size_t count)
{
    open_group(v);
    v->mode = VIM_INSERT;
    v->cursor = at;
    v->ins_start = at;
    v->ins_length0 = total(v);
    v->ins_count = count ? count : 1;
    v->ins_kind = kind;
    /* Keep what . needs to repeat the command, which goes on until Escape. */
    if (!v->replaying) {
        keys_copy(&v->pending_dot, &v->rec);
        bool has;
        v->pending_count = (v->has1 || v->has2) ? total_count(v, &has) : 0;
        v->pending_reg = v->reg;
        v->pending_valid = true;
    }
    reset_command(v);
}

static void leave_insert(vim *v)
{
    size_t length = total(v), delta = length > v->ins_length0 ? length - v->ins_length0 : 0;
    char *typed = NULL;
    size_t typed_length = 0;
    if (delta > 0 && v->cursor >= v->ins_start + delta) {
        typed = copy_range(v, v->ins_start, v->ins_start + delta);
        typed_length = delta;
        v->cursor = v->ins_start + delta;
    }
    if (typed && v->ins_count > 1) {
        for (size_t i = 1; i < v->ins_count; ++i) {
            char *piece = typed;
            size_t n = typed_length;
            char *with_break = NULL;
            if (v->ins_kind == 1) {
                with_break = malloc(typed_length + 1);
                if (with_break) {
                    with_break[0] = '\n';
                    memcpy(with_break + 1, typed, typed_length);
                    piece = with_break;
                    n = typed_length + 1;
                }
            }
            edit(v, v->cursor, v->cursor, piece, n);
            v->cursor += n;
            free(with_break);
        }
    }
    if (!v->replaying && v->pending_valid) {
        keys_copy(&v->dot, &v->pending_dot);
        v->dot_count = v->pending_count;
        v->dot_reg = v->pending_reg;
        free(v->dot_insert);
        v->dot_insert = typed ? malloc(typed_length + 1) : NULL;
        if (v->dot_insert) {
            memcpy(v->dot_insert, typed, typed_length);
            v->dot_insert[typed_length] = 0;
        }
        v->dot_valid = true;
    }
    v->pending_valid = false;
    free(typed);
    v->mode = VIM_NORMAL;
    size_t line = lof(v, v->cursor);
    if (v->cursor > ls(v, line)) v->cursor = prev_ch(v, v->cursor);
    v->cursor = clamp(v, v->cursor);
    v->want = vcol_of(v, v->cursor);
    v->want_end = false;
    close_group(v);
}

/* ---- Case ---- */

static uint32_t toggle_case(uint32_t c, int how) /* 0 toggle, 1 lower, 2 upper */
{
    bool lower = false, upper = false;
    uint32_t base = 0;
    if (c >= 'a' && c <= 'z') { lower = true; base = c - 32; }
    else if (c >= 'A' && c <= 'Z') { upper = true; base = c + 32; }
    else if (c >= 0xe0 && c <= 0xfe && c != 0xf7) { lower = true; base = c - 32; }
    else if (c >= 0xc0 && c <= 0xde && c != 0xd7) { upper = true; base = c + 32; }
    else if (c >= 0xff41 && c <= 0xff5a) { lower = true; base = c - 32; }
    else if (c >= 0xff21 && c <= 0xff3a) { upper = true; base = c + 32; }
    else if (c >= 0x3b1 && c <= 0x3c9 && c != 0x3c2) { lower = true; base = c - 32; }
    else if (c >= 0x391 && c <= 0x3a9) { upper = true; base = c + 32; }
    else if (c >= 0x430 && c <= 0x44f) { lower = true; base = c - 32; }
    else if (c >= 0x410 && c <= 0x42f) { upper = true; base = c + 32; }
    if (lower && how != 1) return base;
    if (upper && how != 2) return base;
    return c;
}

static size_t put_utf8(char *out, uint32_t c)
{
    if (c < 0x80) { out[0] = (char)c; return 1; }
    if (c < 0x800) { out[0] = (char)(0xc0 | c >> 6); out[1] = (char)(0x80 | (c & 0x3f)); return 2; }
    if (c < 0x10000) {
        out[0] = (char)(0xe0 | c >> 12);
        out[1] = (char)(0x80 | ((c >> 6) & 0x3f));
        out[2] = (char)(0x80 | (c & 0x3f));
        return 3;
    }
    out[0] = (char)(0xf0 | c >> 18);
    out[1] = (char)(0x80 | ((c >> 12) & 0x3f));
    out[2] = (char)(0x80 | ((c >> 6) & 0x3f));
    out[3] = (char)(0x80 | (c & 0x3f));
    return 4;
}

static void change_case(vim *v, size_t a, size_t b, int how)
{
    char *text = copy_range(v, a, b);
    if (!text) return;
    size_t cap = (b - a) * 2 + 8, n = 0;
    char *out = malloc(cap);
    if (!out) { free(text); return; }
    for (size_t p = 0; p < b - a;) {
        unsigned char c = (unsigned char)text[p];
        size_t w = c < 0x80 ? 1 : c < 0xe0 ? 2 : c < 0xf0 ? 3 : 4;
        if (p + w > b - a) w = b - a - p;
        uint32_t cp = w == 1 ? c : c & (0x7fu >> w);
        for (size_t i = 1; i < w; ++i) cp = cp << 6 | ((unsigned char)text[p + i] & 0x3f);
        uint32_t changed = toggle_case(cp, how);
        if (changed == cp) {
            memcpy(out + n, text + p, w);
            n += w;
        } else {
            n += put_utf8(out + n, changed);
        }
        p += w;
        if (n + 8 > cap) break;
    }
    if (n != b - a || memcmp(out, text, n) != 0) edit(v, a, b, out, n);
    free(out);
    free(text);
}

/* ---- Indenting ---- */

static void shift_lines(vim *v, size_t first, size_t last, int direction, size_t amount)
{
    for (size_t line = last + 1; line-- > first;) {
        size_t start = ls(v, line), end = indent_end(v, line);
        if (direction > 0 && le(v, line) == start) continue;
        size_t column = 0;
        for (size_t p = start; p < end;) {
            size_t w;
            uint32_t c = cp_at(v, p, &w);
            column += cell_of(v, c, column);
            p += w;
        }
        size_t step = (size_t)v->o.shiftwidth * amount;
        if (direction > 0) column += step;
        else column = column > step ? column - step : 0;
        char indent[256];
        size_t n = 0, ts = (size_t)v->o.tabstop, done = 0;
        if (!v->o.expandtab) {
            while (done + ts <= column && n < sizeof(indent) - 1) { indent[n++] = '\t'; done += ts; }
        }
        while (done < column && n < sizeof(indent) - 1) { indent[n++] = ' '; ++done; }
        edit(v, start, end, indent, n);
    }
}

/* ---- Searching ---- */

static bool search_text(vim *v, const char *doc, size_t length, size_t at, const char *pat, size_t plen, bool fold)
{
    if (at + plen > length) return false;
    for (size_t i = 0; i < plen; ++i) {
        unsigned char x = (unsigned char)doc[at + i], y = (unsigned char)pat[i];
        if (fold) { x = (unsigned char)tolower(x); y = (unsigned char)tolower(y); }
        if (x != y) return false;
    }
    if (v->pattern_word) {
        size_t w;
        if (at > 0) {
            size_t before = at;
            do { --before; } while (before > 0 && ((unsigned char)doc[before] & 0xc0) == 0x80);
            (void)w;
            uint32_t c = (unsigned char)doc[before];
            if (c >= 0x80) {
                size_t k = c < 0xe0 ? 2 : c < 0xf0 ? 3 : 4;
                c &= 0x7fu >> k;
                for (size_t i = 1; i < k && before + i < length; ++i) c = c << 6 | ((unsigned char)doc[before + i] & 0x3f);
            }
            if (word_char(c)) return false;
        }
        if (at + plen < length) {
            uint32_t c = (unsigned char)doc[at + plen];
            if (c >= 0x80) {
                size_t k = c < 0xe0 ? 2 : c < 0xf0 ? 3 : 4;
                c &= 0x7fu >> k;
                for (size_t i = 1; i < k && at + plen + i < length; ++i) c = c << 6 | ((unsigned char)doc[at + plen + i] & 0x3f);
            }
            if (word_char(c)) return false;
        }
    }
    return true;
}

static bool fold_case(vim *v)
{
    if (!v->o.ignorecase) return false;
    if (v->o.smartcase && v->pattern_smart) {
        for (const char *p = v->pattern; *p; ++p) {
            if (isupper((unsigned char)*p)) return false;
        }
    }
    return true;
}

/* The match after from, or before it, going round the text. */
static bool find_pattern(vim *v, size_t from, bool backward, size_t *found)
{
    if (!v->pattern || !*v->pattern) { say(v, "E35: No previous regular expression"); return false; }
    size_t length = total(v), plen = strlen(v->pattern);
    char *doc = copy_range(v, 0, length);
    if (!doc) return false;
    bool fold = fold_case(v), ok = false, wrapped = false;
    if (!backward) {
        size_t p = from < length ? next_ch(v, from) : length;
        for (size_t pass = 0; pass < 2 && !ok; ++pass) {
            size_t limit = pass == 0 ? length : (from < length ? from + 1 : length);
            for (; p + plen <= length && p < limit + (pass ? 0 : 1); ++p) {
                if (search_text(v, doc, length, p, v->pattern, plen, fold)) { *found = p; ok = true; break; }
            }
            if (!ok) { p = 0; wrapped = true; }
        }
    } else {
        size_t p = from;
        for (size_t pass = 0; pass < 2 && !ok; ++pass) {
            size_t start = pass == 0 ? p : length;
            size_t stop = pass == 0 ? 0 : from;
            for (size_t q = start; q > stop;) {
                --q;
                if (search_text(v, doc, length, q, v->pattern, plen, fold)) { *found = q; ok = true; break; }
            }
            if (!ok) wrapped = true;
        }
    }
    free(doc);
    if (!ok) {
        char buf[200];
        snprintf(buf, sizeof(buf), "E486: Pattern not found: %s", v->pattern);
        say(v, buf);
    } else if (wrapped) {
        say(v, backward ? "search hit TOP, continuing at BOTTOM" : "search hit BOTTOM, continuing at TOP");
    }
    return ok;
}

static void set_pattern(vim *v, const char *text, size_t length, bool backward, bool word, bool smart)
{
    free(v->pattern);
    v->pattern = malloc(length + 1);
    if (!v->pattern) return;
    memcpy(v->pattern, text, length);
    v->pattern[length] = 0;
    v->pattern_back = backward;
    v->pattern_word = word;
    v->pattern_smart = smart;
}

/* ---- Brackets ---- */

static bool bracket_kind(uint32_t c, uint32_t *partner, bool *opening)
{
    switch (c) {
    case '(': *partner = ')'; *opening = true; return true;
    case ')': *partner = '('; *opening = false; return true;
    case '[': *partner = ']'; *opening = true; return true;
    case ']': *partner = '['; *opening = false; return true;
    case '{': *partner = '}'; *opening = true; return true;
    case '}': *partner = '{'; *opening = false; return true;
    default: return false;
    }
}

static uint32_t char_at(vim *v, size_t offset)
{
    size_t w;
    return cp_at(v, offset, &w);
}

/* From a bracket to its partner, counting those in between. */
static bool match_from(vim *v, size_t from, size_t *to)
{
    uint32_t partner;
    bool opening;
    uint32_t c = char_at(v, from);
    if (!bracket_kind(c, &partner, &opening)) return false;
    long depth = 0;
    size_t p = from, n = total(v);
    if (opening) {
        while (p < n) {
            uint32_t d = char_at(v, p);
            if (d == c) ++depth;
            else if (d == partner && --depth == 0) { *to = p; return true; }
            p = next_ch(v, p);
        }
    } else {
        for (;;) {
            uint32_t d = char_at(v, p);
            if (d == c) ++depth;
            else if (d == partner && --depth == 0) { *to = p; return true; }
            if (p == 0) break;
            p = prev_ch(v, p);
        }
    }
    return false;
}

static bool pair_forward(vim *v, size_t from, uint32_t open, uint32_t close, size_t *to)
{
    long depth = 0;
    for (size_t p = from, n = total(v); p < n; p = next_ch(v, p)) {
        uint32_t d = char_at(v, p);
        if (d == open) ++depth;
        else if (d == close && --depth == 0) { *to = p; return true; }
    }
    return false;
}

static bool pair_backward(vim *v, size_t from, uint32_t open, uint32_t close, size_t *to)
{
    long depth = 0;
    size_t p = from;
    for (;;) {
        uint32_t d = char_at(v, p);
        if (d == close) ++depth;
        else if (d == open && --depth == 0) { *to = p; return true; }
        if (p == 0) break;
        p = prev_ch(v, p);
    }
    return false;
}

/* The unmatched opening bracket before or at the offset. */
static bool enclosing_open(vim *v, size_t from, uint32_t open, uint32_t close, size_t *found)
{
    long depth = 0;
    size_t p = from;
    for (;;) {
        uint32_t c = char_at(v, p);
        if (c == close && p != from) ++depth;
        else if (c == open) {
            if (depth == 0) { *found = p; return true; }
            --depth;
        }
        if (p == 0) break;
        p = prev_ch(v, p);
    }
    return false;
}

/* ---- Motions ---- */

typedef struct { size_t target; int kind; bool ok; bool keep_want; bool end_want; } motion_t;

static size_t clamp_line(vim *v, size_t line)
{
    size_t n = nlines(v);
    return line < n ? line : n - 1;
}

static size_t at_want(vim *v, size_t line)
{
    if (v->want_end) {
        size_t e = le(v, line);
        return e > ls(v, line) ? prev_ch(v, e) : e;
    }
    size_t p = offset_at_vcol(v, line, v->want);
    size_t e = le(v, line);
    if (p >= e && e > ls(v, line)) p = prev_ch(v, e);
    return p;
}

static bool find_in_line(vim *v, size_t *offset, int kind, uint32_t c, long count, bool repeating)
{
    size_t line = lof(v, *offset), start = ls(v, line), end = le(v, line);
    bool forward = kind == 'f' || kind == 't', till = kind == 't' || kind == 'T';
    bool stop = !(till && count == 1 && repeating);
    size_t p = *offset;
    while (count-- > 0) {
        for (;;) {
            if (forward) {
                p = next_ch(v, p);
                if (p >= end) return false;
            } else {
                if (p <= start) return false;
                p = prev_ch(v, p);
            }
            if (char_at(v, p) == c && stop) break;
            stop = true;
        }
    }
    if (till) {
        if (forward) p = prev_ch(v, p);
        else p = next_ch(v, p);
    }
    *offset = p;
    return true;
}

static bool paragraph_move(vim *v, size_t *offset, bool forward, long count, bool *inclusive)
{
    long n = (long)nlines(v), curr = (long)lof(v, *offset);
    while (count-- > 0) {
        bool skipped = false;
        for (bool first = true;; first = false) {
            if (le(v, (size_t)curr) > ls(v, (size_t)curr)) skipped = true;
            if (!first && skipped && le(v, (size_t)curr) == ls(v, (size_t)curr)) break;
            curr += forward ? 1 : -1;
            if (curr < 0 || curr >= n) {
                if (count) return false;
                curr -= forward ? 1 : -1;
                break;
            }
        }
    }
    *inclusive = false;
    if (curr == n - 1 && forward) {
        size_t e = le(v, (size_t)curr);
        if (e > ls(v, (size_t)curr)) {
            *offset = prev_ch(v, e);
            *inclusive = true;
            return true;
        }
    }
    *offset = ls(v, (size_t)curr);
    return true;
}

/* Works out where a motion goes. key is the character, and sub the one after g
 * or the character that f, t, F or T look for. */
static motion_t compute_motion(vim *v, uint32_t key, uint32_t sub, bool gprefix)
{
    motion_t m = {v->cursor, MK_EXCL, true, false, false};
    bool has;
    size_t count0 = total_count(v, &has);
    long count = (long)count0;
    bool oppend = v->op != OP_NONE;
    size_t at = v->cursor, line = lof(v, at);
    size_t n = nlines(v);

    if (gprefix) {
        switch (sub) {
        case 'g': {
            size_t target = has ? clamp_line(v, count0 - 1) : 0;
            m.target = first_nonblank(v, target);
            m.kind = MK_LINE;
            return m;
        }
        case 'j': key = 'j'; gprefix = false; break;
        case 'k': key = 'k'; gprefix = false; break;
        case '_': {
            size_t target = clamp_line(v, line + count0 - 1);
            size_t e = le(v, target), p = e;
            while (p > ls(v, target)) {
                size_t q = prev_ch(v, p);
                uint32_t c = char_at(v, q);
                if (c != ' ' && c != '\t') { p = q; break; }
                p = q;
            }
            if (p == e && e > ls(v, target)) p = prev_ch(v, e);
            if (p >= e && e > ls(v, target)) p = prev_ch(v, e);
            m.target = p;
            m.kind = MK_INCL;
            return m;
        }
        case 'e':
        case 'E': {
            size_t p = at;
            m.ok = bckend_word(v, &p, count, sub == 'E');
            m.target = p;
            m.kind = MK_INCL;
            if (!m.ok && !oppend) m.target = at;
            return m;
        }
        case '*':
        case '#': m.ok = false; return m;
        default: m.ok = false; return m;
        }
        if (gprefix) return m;
    }

    switch (key) {
    case 'h':
    case VIM_KEY_LEFT:
    case VIM_KEY_BACKSPACE: {
        size_t p = at;
        long moved = 0;
        while (moved < count && p > ls(v, line)) { p = prev_ch(v, p); ++moved; }
        m.target = p;
        m.ok = moved > 0 || oppend; /* With an operator, going nowhere is an empty range. */
        return m;
    }
    case 'l':
    case VIM_KEY_RIGHT: {
        size_t p = at, end = le(v, line);
        long moved = 0;
        while (moved < count) {
            size_t q = next_ch(v, p);
            if (q > end || p >= end) break;
            if (q == end && !oppend) break;
            p = q;
            ++moved;
        }
        m.target = p;
        m.ok = moved > 0;
        return m;
    }
    case ' ': {
        size_t p = at;
        long moved = 0;
        while (moved < count) {
            size_t end = le(v, lof(v, p));
            size_t q = next_ch(v, p);
            if (q < end || (q == end && oppend)) { p = q; ++moved; continue; }
            size_t l = lof(v, p);
            if (l + 1 < n) { p = ls(v, l + 1); ++moved; continue; }
            break;
        }
        m.target = p;
        m.ok = moved > 0;
        return m;
    }
    case 'j':
    case VIM_KEY_DOWN:
    case 'k':
    case VIM_KEY_UP: {
        bool down = key == 'j' || key == VIM_KEY_DOWN;
        size_t target;
        if (down) {
            if (line + 1 >= n) { m.ok = false; return m; }
            target = clamp_line(v, line + count0);
        } else {
            if (line == 0) { m.ok = false; return m; }
            target = (size_t)count0 > line ? 0 : line - count0;
        }
        m.target = at_want(v, target);
        m.kind = MK_LINE;
        m.keep_want = true;
        return m;
    }
    case '0':
        m.target = ls(v, line);
        return m;
    case '^': {
        size_t p = first_nonblank(v, line);
        if (p >= le(v, line) && p > ls(v, line)) p = prev_ch(v, p);
        m.target = p;
        return m;
    }
    case '$': {
        size_t target = line + count0 - 1;
        if (target >= n) { m.ok = false; return m; }
        size_t e = le(v, target);
        m.target = (e > ls(v, target) && !in_visual(v)) ? prev_ch(v, e) : e;
        m.kind = MK_INCL;
        m.end_want = true;
        m.keep_want = true;
        return m;
    }
    case '+':
    case VIM_KEY_RETURN:
    case '-':
    case '_': {
        size_t target;
        if (key == '-') {
            if ((size_t)count0 > line) { m.ok = false; return m; }
            target = line - count0;
        } else if (key == '_') {
            target = line + count0 - 1;
            if (target >= n) { m.ok = false; return m; }
        } else {
            target = line + count0;
            if (target >= n) { m.ok = false; return m; }
        }
        m.target = first_nonblank(v, target);
        m.kind = MK_LINE;
        return m;
    }
    case 'G': {
        size_t target = has ? clamp_line(v, count0 - 1) : n - 1;
        m.target = first_nonblank(v, target);
        m.kind = MK_LINE;
        return m;
    }
    case 'w':
    case 'W': {
        bool big = key == 'W';
        size_t p = at;
        if (v->op == OP_CHANGE) {
            size_t w;
            uint32_t c = cp_at(v, at, &w);
            if (at < le(v, line) && c != ' ' && c != '\t') {
                m.ok = end_word(v, &p, count, big, true, false);
                m.target = p;
                m.kind = MK_INCL;
                if (m.target >= le(v, lof(v, m.target)) && m.target > ls(v, lof(v, m.target))) m.target = prev_ch(v, m.target);
                return m;
            }
        }
        bool ok = fwd_word(v, &p, count, big, oppend);
        m.ok = ok || oppend;
        if (p > at && p >= le(v, lof(v, p)) && p > ls(v, lof(v, p))) {
            p = prev_ch(v, p);
            m.kind = MK_INCL;
        }
        m.target = p;
        return m;
    }
    case 'b':
    case 'B': {
        size_t p = at;
        m.ok = bck_word(v, &p, count, key == 'B', false);
        m.target = p;
        return m;
    }
    case 'e':
    case 'E': {
        size_t p = at;
        m.ok = end_word(v, &p, count, key == 'E', false, false);
        m.target = p;
        m.kind = MK_INCL;
        if (p >= le(v, lof(v, p)) && p > ls(v, lof(v, p))) m.target = prev_ch(v, p);
        return m;
    }
    case '%': {
        size_t p = at, end = le(v, line);
        uint32_t partner;
        bool opening;
        while (p < end && !bracket_kind(char_at(v, p), &partner, &opening)) p = next_ch(v, p);
        size_t to;
        if (p >= end || !match_from(v, p, &to)) { m.ok = false; return m; }
        m.target = to;
        m.kind = MK_INCL;
        return m;
    }
    case 'f':
    case 'F':
    case 't':
    case 'T': {
        size_t p = at;
        if (!find_in_line(v, &p, (int)key, sub, count, false)) { m.ok = false; return m; }
        m.target = p;
        m.kind = (key == 'f' || key == 't') ? MK_INCL : MK_EXCL;
        return m;
    }
    case ';':
    case ',': {
        if (!v->find_kind) { m.ok = false; return m; }
        int kind = v->find_kind;
        if (key == ',') kind = kind == 'f' ? 'F' : kind == 'F' ? 'f' : kind == 't' ? 'T' : 't';
        size_t p = at;
        if (!find_in_line(v, &p, kind, v->find_char, count, true)) { m.ok = false; return m; }
        m.target = p;
        m.kind = (kind == 'f' || kind == 't') ? MK_INCL : MK_EXCL;
        return m;
    }
    case '}':
    case '{': {
        size_t p = at;
        bool inclusive = false;
        if (!paragraph_move(v, &p, key == '}', count, &inclusive)) { m.ok = false; return m; }
        m.target = p;
        m.kind = inclusive ? MK_INCL : MK_EXCL;
        return m;
    }
    case 'n':
    case 'N': {
        bool back = v->pattern_back;
        if (key == 'N') back = !back;
        size_t p = at;
        for (long i = 0; i < count; ++i) {
            size_t found;
            if (!find_pattern(v, p, back, &found)) { m.ok = false; return m; }
            p = found;
        }
        m.target = p;
        return m;
    }
    case '*':
    case '#': {
        size_t p = at, end = le(v, line);
        while (p < end && !word_char(char_at(v, p))) p = next_ch(v, p);
        if (p >= end) { say(v, "E348: No string under cursor"); return m; } /* Vim goes on with the next key. */
        size_t a = p, b = next_ch(v, p);
        while (a > ls(v, line) && word_char(char_at(v, prev_ch(v, a)))) a = prev_ch(v, a);
        while (b < end && word_char(char_at(v, b))) b = next_ch(v, b);
        char *word = copy_range(v, a, b);
        if (!word) { m.ok = false; return m; }
        bool back = key == '#';
        set_pattern(v, word, b - a, back, true, false);
        free(word);
        size_t from = back ? a : a;
        size_t q = from;
        for (long i = 0; i < count; ++i) {
            size_t found;
            if (!find_pattern(v, q, back, &found)) { m.ok = false; return m; }
            q = found;
        }
        m.target = q;
        return m;
    }
    default:
        m.ok = false;
        return m;
    }
}

/* ---- Text objects ---- */

typedef struct { size_t a, b; int kind; bool ok; } object_t;

static object_t object_word(vim *v, bool around, bool big, long count)
{
    object_t r = {0, 0, MK_EXCL, false};
    size_t at = v->cursor, line = lof(v, at), end = le(v, line);
    if (at >= end) {
        if (end == ls(v, line)) { r.a = r.b = at; r.ok = true; return r; }
    }
    size_t start = at;
    int klass = cls(v, start, big);
    while (start > ls(v, line) && cls(v, prev_ch(v, start), big) == klass) start = prev_ch(v, start);
    size_t stop = start;
    long left = count;
    bool first = true;
    bool include_white_after = false;
    while (left > 0) {
        int k = cls(v, stop, big);
        if (stop >= end) break;
        size_t p = stop;
        while (p < end && cls(v, p, big) == k) p = next_ch(v, p);
        if (around) {
            if (first) {
                if (k == 0) {
                    /* On white space: the white space and the word after it. */
                    size_t q = p;
                    int k2 = q < end ? cls(v, q, big) : 0;
                    while (q < end && cls(v, q, big) == k2 && k2 != 0) q = next_ch(v, q);
                    p = q;
                } else {
                    size_t q = p;
                    while (q < end && cls(v, q, big) == 0) q = next_ch(v, q);
                    if (q > p) { p = q; include_white_after = true; }
                }
            } else if (k == 0) {
                size_t q = p;
                int k2 = q < end ? cls(v, q, big) : 0;
                while (q < end && cls(v, q, big) == k2 && k2 != 0) q = next_ch(v, q);
                p = q;
            } else {
                size_t q = p;
                while (q < end && cls(v, q, big) == 0) q = next_ch(v, q);
                p = q;
            }
        }
        stop = p;
        first = false;
        --left;
    }
    if (around && !include_white_after && klass != 0) {
        /* No white space after the word: take what is before it. */
        size_t q = start;
        while (q > ls(v, line) && cls(v, prev_ch(v, q), big) == 0) q = prev_ch(v, q);
        if (q > ls(v, line) || true) start = q;
    }
    r.a = start;
    r.b = stop;
    r.kind = MK_EXCL;
    r.ok = stop > start;
    return r;
}

static object_t object_paragraph(vim *v, bool around, long count)
{
    object_t r = {0, 0, MK_LINE, false};
    size_t n = nlines(v), line = lof(v, v->cursor);
    bool blank = le(v, line) == ls(v, line);
    size_t first = line;
    while (first > 0 && (le(v, first - 1) == ls(v, first - 1)) == blank) --first;
    size_t last = line;
    long left = count;
    bool kind_blank = blank;
    size_t cur_first = first;
    while (left > 0) {
        while (last + 1 < n && (le(v, last + 1) == ls(v, last + 1)) == kind_blank) ++last;
        if (around) {
            if (last + 1 < n) {
                ++last;
                bool b2 = le(v, last) == ls(v, last);
                while (last + 1 < n && (le(v, last + 1) == ls(v, last + 1)) == b2) ++last;
            } else if (!kind_blank && cur_first > 0) {
                size_t f = cur_first;
                while (f > 0 && le(v, f - 1) == ls(v, f - 1)) --f;
                first = f;
            }
        }
        --left;
        if (left > 0) {
            if (last + 1 >= n) break;
            ++last;
            kind_blank = le(v, last) == ls(v, last);
        }
    }
    r.a = first;
    r.b = last;
    r.ok = true;
    return r;
}

static object_t object_block(vim *v, bool around, uint32_t open, uint32_t close, long count)
{
    object_t r = {0, 0, MK_EXCL, false};
    size_t at = v->cursor, o = at, c;
    uint32_t here = char_at(v, at);
    if (here == open) {
        o = at;
    } else if (here == close) {
        size_t to;
        if (!pair_backward(v, at, open, close, &to)) return r;
        o = to;
    } else if (!enclosing_open(v, at, open, close, &o)) {
        /* Outside a block, Vim takes the next one after the cursor. */
        size_t e = total(v), p = at;
        while (p < e && char_at(v, p) != open) p = next_ch(v, p);
        if (p >= e) return r;
        o = p;
    }
    for (long k = 1; k < count; ++k) {
        if (o == 0) return r;
        size_t outer;
        if (!enclosing_open(v, prev_ch(v, o), open, close, &outer)) return r;
        o = outer;
    }
    if (!pair_forward(v, o, open, close, &c)) return r;
    if (around) {
        r.a = o;
        r.b = next_ch(v, c);
        r.kind = MK_EXCL;
        r.ok = true;
        return r;
    }
    size_t start = o;
    p_incl(v, &start);
    size_t cursor = c;
    bool sol = cursor == ls(v, lof(v, cursor));
    p_decl(v, &cursor);
    while (cursor < first_nonblank(v, lof(v, cursor)) + 0 && cursor + 1 <= first_nonblank(v, lof(v, cursor))) {
        sol = true;
        if (p_decl(v, &cursor) != 0) break;
    }
    r.a = start;
    if (sol) {
        size_t e = cursor;
        p_incl(v, &e);
        r.b = e;
        r.kind = MK_EXCL;
    } else if (start <= cursor) {
        r.b = cursor;
        r.kind = MK_INCL;
    } else {
        r.b = start;
        r.kind = MK_EXCL;
    }
    r.ok = true;
    return r;
}

static object_t object_quote(vim *v, bool around, uint32_t quote)
{
    object_t r = {0, 0, MK_EXCL, false};
    size_t at = v->cursor, line = lof(v, at), s = ls(v, line), e = le(v, line);
    size_t quotes[256], count = 0;
    for (size_t p = s; p < e && count < 256;) {
        uint32_t c = char_at(v, p);
        if (c == '\\') { p = next_ch(v, p); if (p < e) p = next_ch(v, p); continue; }
        if (c == quote) quotes[count++] = p;
        p = next_ch(v, p);
    }
    size_t open = 0, close = 0;
    bool found = false;
    for (size_t i = 0; i + 1 < count; i += 2) {
        if (quotes[i] <= at && at <= quotes[i + 1]) { open = quotes[i]; close = quotes[i + 1]; found = true; break; }
    }
    if (!found) {
        for (size_t i = 0; i + 1 < count; i += 2) {
            if (quotes[i] > at) { open = quotes[i]; close = quotes[i + 1]; found = true; break; }
        }
    }
    if (!found) return r;
    if (!around) {
        r.a = next_ch(v, open);
        r.b = close;
        r.kind = MK_EXCL;
        r.ok = true;
        return r;
    }
    size_t a = open, b = next_ch(v, close);
    size_t q = b;
    while (q < e && (char_at(v, q) == ' ' || char_at(v, q) == '\t')) q = next_ch(v, q);
    if (q > b) b = q;
    else {
        size_t p = a;
        while (p > s && (char_at(v, prev_ch(v, p)) == ' ' || char_at(v, prev_ch(v, p)) == '\t')) p = prev_ch(v, p);
        a = p;
    }
    r.a = a;
    r.b = b;
    r.ok = true;
    return r;
}

static object_t compute_object(vim *v, bool around, uint32_t key, long count)
{
    object_t none = {0, 0, MK_EXCL, false};
    switch (key) {
    case 'w': return object_word(v, around, false, count);
    case 'W': return object_word(v, around, true, count);
    case 'p': return object_paragraph(v, around, count);
    case '(': case ')': case 'b': return object_block(v, around, '(', ')', count);
    case '{': case '}': case 'B': return object_block(v, around, '{', '}', count);
    case '[': case ']': return object_block(v, around, '[', ']', count);
    case '<': case '>': return object_block(v, around, '<', '>', count);
    case '"': case '\'': case '`': return object_quote(v, around, key);
    default: return none;
    }
}

/* ---- Operators ---- */

static void put_buffer(vim *v, char *text, size_t length, bool lines, bool before, long count, bool cursor_after);

static void apply_lines_delete(vim *v, size_t first, size_t last, bool change)
{
    size_t a, b;
    if (change) {
        char *text = copy_range(v, ls(v, first), le(v, last));
        if (text) {
            size_t n = le(v, last) - ls(v, first);
            char *with = malloc(n + 2);
            if (with) {
                memcpy(with, text, n);
                with[n] = '\n';
                reg_set(v, v->reg, with, n + 1, true, true);
                free(with);
            }
            free(text);
        }
        size_t indent_n = 0;
        char indent[256];
        if (v->o.autoindent) {
            size_t e = indent_end(v, first);
            indent_n = e - ls(v, first) < sizeof(indent) ? e - ls(v, first) : sizeof(indent);
            if (indent_n) HOST.copy(CTX, ls(v, first), ls(v, first) + indent_n, indent);
        }
        size_t start = ls(v, first);
        edit(v, start, le(v, last), indent, indent_n);
        v->cursor = start + indent_n;
        return;
    }
    lines_span(v, first, last, &a, &b);
    char *text = copy_range(v, ls(v, first), last + 1 < nlines(v) ? ls(v, last + 1) : total(v));
    if (text) {
        size_t n = (last + 1 < nlines(v) ? ls(v, last + 1) : total(v)) - ls(v, first);
        if (n == 0 || text[n - 1] != '\n') { char *with = realloc(text, n + 2); if (with) { text = with; text[n++] = '\n'; } }
        reg_set(v, v->reg, text, n, true, true);
        free(text);
    }
    edit(v, a, b, "", 0);
    size_t n = nlines(v);
    size_t line = first < n ? first : n - 1;
    if (total(v) == 0) line = 0;
    v->cursor = first_nonblank(v, line);
}

static void apply_op(vim *v, int op, size_t from, size_t to, int kind, size_t amount, bool visual)
{
    size_t lo = from < to ? from : to, hi = from < to ? to : from;
    size_t l1 = lof(v, lo), l2 = lof(v, hi);
    size_t a = lo, b = hi;
    if (kind == MK_EXCL && !visual && hi == ls(v, l2) && l2 > l1) {
        --l2;
        if (white_before(v, lo)) {
            kind = MK_LINE;
        } else {
            b = le(v, l2);
            hi = b;
            kind = MK_EXCL;
        }
    }
    if (kind != MK_LINE) {
        if (kind == MK_INCL) {
            size_t e = le(v, lof(v, hi));
            b = hi < e ? next_ch(v, hi) : (visual && hi < total(v) ? hi + 1 : hi);
        } else {
            b = hi;
        }
        if (op == OP_DELETE && !visual && lof(v, a) < lof(v, b > a ? prev_ch(v, b) : b)) {
            size_t e2 = le(v, lof(v, b));
            size_t p = b;
            while (p < e2 && (char_at(v, p) == ' ' || char_at(v, p) == '\t')) p = next_ch(v, p);
            if (p >= e2 && white_before(v, a)) {
                kind = MK_LINE;
                l1 = lof(v, a);
                l2 = lof(v, b > a ? prev_ch(v, b) : b);
                if (b == ls(v, lof(v, b)) && lof(v, b) > l1) l2 = lof(v, b) - 1;
            }
        }
        if (kind != MK_LINE) {
            l1 = lof(v, a);
            l2 = lof(v, b);
        }
    }
    if (kind == MK_LINE && l2 < l1) l2 = l1;
    switch (op) {
    case OP_YANK: {
        if (kind == MK_LINE) {
            size_t end = l2 + 1 < nlines(v) ? ls(v, l2 + 1) : total(v);
            size_t n = end - ls(v, l1);
            char *text = copy_range(v, ls(v, l1), end);
            if (text) {
                if (n == 0 || text[n - 1] != '\n') { char *w = realloc(text, n + 2); if (w) { text = w; text[n++] = '\n'; } }
                reg_set(v, v->reg, text, n, true, false);
                free(text);
            }
            size_t cl = lof(v, v->cursor);
            if (l1 < cl || visual) {
                v->cursor = visual ? ls(v, lof(v, lo)) : lo;
            }
        } else {
            char *text = copy_range(v, a, b);
            if (text) {
                reg_set(v, v->reg, text, b - a, false, false);
                free(text);
            }
            v->cursor = a;
        }
        break;
    }
    case OP_DELETE:
        if (kind == MK_LINE) {
            apply_lines_delete(v, l1, l2, false);
        } else {
            char *text = copy_range(v, a, b);
            if (text) {
                reg_set(v, v->reg, text, b - a, false, true);
                free(text);
            }
            edit(v, a, b, "", 0);
            v->cursor = a;
        }
        break;
    case OP_CHANGE:
        if (kind == MK_LINE) {
            apply_lines_delete(v, l1, l2, true);
        } else {
            char *text = copy_range(v, a, b);
            if (text) {
                reg_set(v, v->reg, text, b - a, false, true);
                free(text);
            }
            edit(v, a, b, "", 0);
            v->cursor = a;
        }
        enter_insert(v, v->cursor, 0, 1);
        return;
    case OP_LEFT:
    case OP_RIGHT:
        shift_lines(v, l1, l2, op == OP_RIGHT ? 1 : -1, amount);
        v->cursor = first_nonblank(v, l1);
        break;
    case OP_TILDE:
    case OP_LOWER:
    case OP_UPPER: {
        int how = op == OP_TILDE ? 0 : op == OP_LOWER ? 1 : 2;
        if (kind == MK_LINE) { a = ls(v, l1); b = le(v, l2); }
        else if (a == b && a < le(v, lof(v, a))) b = next_ch(v, a); /* An empty range still takes the character. */
        change_case(v, a, b, how);
        v->cursor = kind == MK_LINE ? (lof(v, v->cursor) == l1 ? v->cursor : offset_at_vcol(v, l1, v->want)) : a;
        if (kind == MK_LINE && lo < v->cursor) v->cursor = lo;
        if (kind == MK_LINE && visual) v->cursor = ls(v, l1);
        break;
    }
    default: break;
    }
    if (!in_visual(v)) v->cursor = clamp(v, v->cursor);
}

/* ---- Put and join ---- */

/* Puts text, and frees it. */
static void put_buffer(vim *v, char *text, size_t length, bool lines, bool before, long count, bool cursor_after)
{
    size_t line = lof(v, v->cursor);
    if (lines) {
        size_t body = length;
        if (body > 0 && text[body - 1] == '\n') --body;
        size_t piece = body + 1;
        char *all = malloc(piece * (size_t)count + 1);
        if (!all) { free(text); return; }
        size_t n = 0;
        for (long i = 0; i < count; ++i) {
            memcpy(all + n, text, body);
            n += body;
            all[n++] = '\n';
        }
        size_t at, first_line;
        bool no_final_break = false;
        if (before) {
            at = ls(v, line);
            first_line = line;
        } else {
            if (line + 1 < nlines(v) || (le(v, line) < total(v))) {
                at = line + 1 < nlines(v) ? ls(v, line + 1) : total(v);
                if (line + 1 >= nlines(v)) { /* The last line ends with a line break. */ }
            } else {
                at = total(v);
                no_final_break = true;
            }
            first_line = line + 1;
        }
        if (no_final_break) {
            /* The text has no line break at its end: the break goes first. */
            char *moved = malloc(n + 1);
            if (moved) {
                moved[0] = '\n';
                memcpy(moved + 1, all, n - 1);
                edit(v, at, at, moved, n);
                free(moved);
            }
        } else {
            edit(v, at, at, all, n);
        }
        free(all);
        v->cursor = cursor_after ? ls(v, first_line + (size_t)count) : first_nonblank(v, first_line);
        if (cursor_after && first_line + (size_t)count >= nlines(v)) v->cursor = ls(v, nlines(v) - 1);
        free(text);
        return;
    }
    size_t at = v->cursor;
    size_t end = le(v, line);
    if (!before && at < end) at = next_ch(v, at);
    char *all = malloc(length * (size_t)count + 1);
    if (!all) { free(text); return; }
    size_t n = 0;
    for (long i = 0; i < count; ++i) { memcpy(all + n, text, length); n += length; }
    edit(v, at, at, all, n);
    bool multi = memchr(text, '\n', length) != NULL;
    if (cursor_after) v->cursor = at + n;
    else if (multi) v->cursor = at;
    else v->cursor = n ? prev_ch(v, at + n) : at;
    free(all);
    free(text);
}

static void put_text(vim *v, int name, bool before, long count, bool cursor_after)
{
    size_t length;
    bool lines;
    char *text = reg_get(v, name, &length, &lines);
    if (!text) { say(v, "E353: Nothing in register"); return; }
    put_buffer(v, text, length, lines, before, count, cursor_after);
}

static void join_lines(vim *v, size_t first, size_t last, bool spaces)
{
    size_t n = nlines(v);
    if (last >= n) last = n - 1;
    if (first >= last) return;
    size_t cap = le(v, last) - ls(v, first) + (last - first) + 8;
    char *out = malloc(cap);
    if (!out) return;
    size_t len = 0, junction = 0;
    for (size_t l = first; l <= last; ++l) {
        size_t s = ls(v, l), e = le(v, l);
        if (l > first && spaces) {
            while (s < e && (char_at(v, s) == ' ' || char_at(v, s) == '\t')) s = next_ch(v, s);
        }
        size_t piece = e - s;
        if (l == first) {
            HOST.copy(CTX, s, e, out);
            len = piece;
            junction = len;
            continue;
        }
        bool space = false;
        if (spaces && piece > 0 && char_at(v, s) != ')' && len > 0 && out[len - 1] != '\t' && out[len - 1] != ' ') space = true;
        junction = len;
        if (space) out[len++] = ' ';
        if (piece) HOST.copy(CTX, s, e, out + len);
        len += piece;
    }
    size_t start = ls(v, first), end = le(v, last);
    edit(v, start, end, out, len);
    v->cursor = start + junction;
    free(out);
}

/* ---- Ex commands ---- */

static bool parse_address(vim *v, const char **s, size_t *line, bool *have)
{
    const char *p = *s;
    while (*p == ' ') ++p;
    long value = 0;
    bool found = false;
    size_t n = nlines(v);
    if (*p >= '0' && *p <= '9') {
        long x = 0;
        while (*p >= '0' && *p <= '9') x = x * 10 + (*p++ - '0');
        value = x - 1;
        found = true;
    } else if (*p == '.') {
        value = (long)lof(v, v->cursor);
        found = true;
        ++p;
    } else if (*p == '$') {
        value = (long)n - 1;
        found = true;
        ++p;
    } else if (*p == '\'' && (p[1] == '<' || p[1] == '>')) {
        if (!v->vis_valid) return false;
        value = (long)(p[1] == '<' ? v->vis_first : v->vis_last);
        found = true;
        p += 2;
    }
    while (*p == '+' || *p == '-') {
        char sign = *p++;
        long x = 0;
        bool digits = false;
        while (*p >= '0' && *p <= '9') { x = x * 10 + (*p++ - '0'); digits = true; }
        if (!digits) x = 1;
        if (!found) { value = (long)lof(v, v->cursor); found = true; }
        value += sign == '+' ? x : -x;
    }
    *s = p;
    *have = found;
    if (found) {
        if (value < 0) value = 0;
        *line = (size_t)value;
    }
    return true;
}

static void substitute(vim *v, size_t first, size_t last, const char *args)
{
    char delim = *args;
    if (!delim || isalnum((unsigned char)delim) || delim == ' ') { say(v, "E476: Invalid command"); return; }
    const char *p = args + 1;
    char pat[256], rep[256];
    size_t pn = 0, rn = 0;
    while (*p && *p != delim) {
        if (*p == '\\' && p[1]) {
            if (p[1] == delim) { pat[pn++] = delim; p += 2; continue; }
            pat[pn++] = p[1];
            p += 2;
            continue;
        }
        if (pn < sizeof(pat) - 1) pat[pn++] = *p;
        ++p;
    }
    pat[pn] = 0;
    if (*p == delim) ++p;
    while (*p && *p != delim) {
        if (*p == '\\' && p[1]) {
            if (p[1] == delim) { rep[rn++] = delim; p += 2; continue; }
            if (p[1] == 'r' || p[1] == 'n') { rep[rn++] = '\n'; p += 2; continue; }
            if (p[1] == 't') { rep[rn++] = '\t'; p += 2; continue; }
            if (p[1] == '&') { rep[rn++] = 1; p += 2; continue; }
            rep[rn++] = p[1];
            p += 2;
            continue;
        }
        if (*p == '&') { rep[rn++] = 1; ++p; continue; }
        if (rn < sizeof(rep) - 1) rep[rn++] = *p;
        ++p;
    }
    rep[rn] = 0;
    if (*p == delim) ++p;
    bool global = false, icase = v->o.ignorecase;
    for (; *p; ++p) {
        if (*p == 'g') global = true;
        else if (*p == 'i') icase = true;
        else if (*p == 'I') icase = false;
    }
    if (pn == 0) { say(v, "E35: No previous regular expression"); return; }
    size_t done = 0, cursor_line = first, added = 0;
    bool saved_word = v->pattern_word;
    v->pattern_word = false;
    for (size_t line = first; line <= last; ++line) {
        size_t current = line + added;
        size_t s = ls(v, current), e = le(v, current);
        char *text = copy_range(v, s, e);
        if (!text) continue;
        size_t tl = e - s, cap = tl * 4 + rn * 8 + 16, on = 0, i = 0;
        char *out = malloc(cap);
        bool changed = false;
        if (!out) { free(text); continue; }
        while (i <= tl) {
            if (i + pn <= tl && search_text(v, text, tl, i, pat, pn, icase)) {
                for (size_t k = 0; k < rn; ++k) {
                    if (on + pn + 8 > cap) break;
                    if (rep[k] == 1) { memcpy(out + on, text + i, pn); on += pn; }
                    else out[on++] = rep[k];
                }
                i += pn;
                changed = true;
                ++done;
                if (!global) break;
            } else {
                if (i < tl) out[on++] = text[i];
                ++i;
            }
            if (on + 16 > cap) break;
        }
        if (changed) {
            if (i < tl) { memcpy(out + on, text + i, tl - i); on += tl - i; }
            edit(v, s, e, out, on);
            size_t breaks = 0;
            for (size_t k = 0; k < on; ++k) breaks += out[k] == '\n';
            added += breaks;
            cursor_line = current + breaks;
        }
        free(out);
        free(text);
    }
    v->pattern_word = saved_word;
    if (done == 0) {
        char buf[300];
        snprintf(buf, sizeof(buf), "E486: Pattern not found: %s", pat);
        say(v, buf);
        return;
    }
    set_pattern(v, pat, pn, false, false, true);
    v->cursor = clamp(v, first_nonblank(v, cursor_line < nlines(v) ? cursor_line : nlines(v) - 1));
}

static void ex_command(vim *v, const char *line)
{
    const char *p = line;
    while (*p == ' ' || *p == ':') ++p;
    size_t first = lof(v, v->cursor), last = first;
    bool have = false;
    size_t n = nlines(v);
    if (*p == '%') {
        first = 0;
        last = n - 1;
        have = true;
        ++p;
    } else {
        size_t a;
        bool got = false;
        if (!parse_address(v, &p, &a, &got)) { say(v, "E20: Mark not set"); return; }
        if (got) {
            first = last = a;
            have = true;
            while (*p == ' ') ++p;
            if (*p == ',' || *p == ';') {
                ++p;
                size_t b;
                bool got2 = false;
                if (!parse_address(v, &p, &b, &got2)) { say(v, "E20: Mark not set"); return; }
                last = got2 ? b : first;
            }
        }
    }
    while (*p == ' ') ++p;
    if (last >= n) last = n - 1;
    if (first > last) { size_t t = first; first = last; last = t; }
    if (!*p) {
        if (have) {
            v->cursor = clamp(v, first_nonblank(v, last));
            v->want = vcol_of(v, v->cursor);
        }
        return;
    }
    char name[16];
    size_t nn = 0;
    while (isalpha((unsigned char)*p) && nn < sizeof(name) - 1) name[nn++] = *p++;
    name[nn] = 0;
    if (nn == 0 && *p == '&') { name[0] = '&'; name[1] = 0; ++p; }
    if (nn == 0 && (*p == '<' || *p == '>')) { name[0] = *p++; name[1] = 0; }
    while (*p == ' ') ++p;
    if (!strcmp(name, "s") || !strcmp(name, "su") || !strcmp(name, "substitute")) {
        substitute(v, first, last, p);
    } else if (!strcmp(name, "d") || !strcmp(name, "de") || !strcmp(name, "del") || !strcmp(name, "delete")) {
        v->reg = 0;
        apply_lines_delete(v, first, last, false);
    } else if (!strcmp(name, "noh") || !strcmp(name, "nohlsearch")) {
        /* The host shows no search highlights yet. */
    } else if (!strcmp(name, "set") || !strcmp(name, "se")) {
        while (*p) {
            char word[64];
            size_t wn = 0;
            while (*p && *p != ' ' && wn < sizeof(word) - 1) word[wn++] = *p++;
            word[wn] = 0;
            while (*p == ' ') ++p;
            if (!strcmp(word, "ignorecase") || !strcmp(word, "ic")) v->o.ignorecase = true;
            else if (!strcmp(word, "noignorecase") || !strcmp(word, "noic")) v->o.ignorecase = false;
            else if (!strcmp(word, "smartcase") || !strcmp(word, "scs")) v->o.smartcase = true;
            else if (!strcmp(word, "nosmartcase") || !strcmp(word, "noscs")) v->o.smartcase = false;
            else if (!strcmp(word, "expandtab") || !strcmp(word, "et")) v->o.expandtab = true;
            else if (!strcmp(word, "noexpandtab") || !strcmp(word, "noet")) v->o.expandtab = false;
            else if (!strncmp(word, "shiftwidth=", 11) || !strncmp(word, "sw=", 3)) {
                int x = atoi(strchr(word, '=') + 1);
                if (x > 0 && x <= 16) v->o.shiftwidth = x;
            } else if (!strncmp(word, "tabstop=", 8) || !strncmp(word, "ts=", 3)) {
                int x = atoi(strchr(word, '=') + 1);
                if (x > 0 && x <= 16) v->o.tabstop = x;
            } else {
                char buf[120];
                snprintf(buf, sizeof(buf), "E518: Unknown option: %s", word);
                say(v, buf);
            }
        }
    } else if (!strcmp(name, ">") || !strcmp(name, "<")) {
        shift_lines(v, first, last, name[0] == '>' ? 1 : -1, 1);
        v->cursor = first_nonblank(v, last);
    } else if (!(HOST.command && HOST.command(CTX, line))) {
        char buf[200];
        snprintf(buf, sizeof(buf), "E492: Not an editor command: %s", line + (line[0] == ':'));
        say(v, buf);
    }
}

/* ---- The command line ---- */

static void start_command_line(vim *v, int type)
{
    bool from_visual = type == ':' && in_visual(v);
    if (from_visual) leave_visual(v);
    v->before_command = v->mode;
    v->mode = VIM_COMMAND;
    v->cmd_type = type;
    v->cmd_length = 0;
    v->cmd[0] = 0;
    if (from_visual) {
        const char *range = "'<,'>";
        v->cmd_length = strlen(range);
        memcpy(v->cmd, range, v->cmd_length + 1);
    }
}

static void cmd_append(vim *v, uint32_t key)
{
    char buf[4];
    size_t n = put_utf8(buf, key);
    if (v->cmd_length + n >= sizeof(v->cmd)) return;
    memcpy(v->cmd + v->cmd_length, buf, n);
    v->cmd_length += n;
    v->cmd[v->cmd_length] = 0;
}

static void apply_motion(vim *v, motion_t m);

static void run_command_line(vim *v)
{
    int type = v->cmd_type;
    char text[512];
    memcpy(text, v->cmd, v->cmd_length + 1);
    v->mode = v->before_command;
    if (type == ':') {
        reset_command(v);
        ex_command(v, text);
        if (v->mode == VIM_NORMAL) v->cursor = clamp(v, v->cursor);
        return;
    }
    bool back = type == '?';
    if (*text) set_pattern(v, text, strlen(text), back, false, true);
    else if (!v->pattern) { say(v, "E35: No previous regular expression"); reset_command(v); return; }
    else v->pattern_back = back;
    bool has;
    size_t count = total_count(v, &has);
    size_t at = v->cursor, found = at;
    bool ok = true;
    for (size_t i = 0; i < count && ok; ++i) {
        ok = find_pattern(v, at, back, &found);
        at = found;
    }
    if (ok) {
        motion_t m = {found, MK_EXCL, true, false, false};
        apply_motion(v, m);
    } else {
        reset_command(v);
    }
}

static bool command_line_key(vim *v, uint32_t key)
{
    if (key == VIM_KEY_ESCAPE || key == 3) {
        v->mode = v->before_command;
        reset_command(v);
        return true;
    }
    if (key == VIM_KEY_RETURN || key == '\n') {
        run_command_line(v);
        return true;
    }
    if (key == VIM_KEY_BACKSPACE || key == 8) {
        if (v->cmd_length == 0) {
            v->mode = v->before_command;
            reset_command(v);
            return true;
        }
        size_t i = v->cmd_length - 1;
        while (i > 0 && ((unsigned char)v->cmd[i] & 0xc0) == 0x80) --i;
        v->cmd_length = i;
        v->cmd[i] = 0;
        return true;
    }
    if (key == 21) { v->cmd_length = 0; v->cmd[0] = 0; return true; }
    if (key >= 0x20) cmd_append(v, key);
    return true;
}

/* ---- Normal and Visual mode ---- */

static void apply_motion(vim *v, motion_t m)
{
    if (!m.ok) {
        v->failed = true;
        reset_command(v);
        return;
    }
    if (v->op != OP_NONE) {
        int op = v->op;
        size_t amount = 1;
        bool has;
        (void)total_count(v, &has);
        bool changed = op != OP_YANK;
        if (!in_visual(v)) {
            size_t from = v->cursor;
            apply_op(v, op, from, m.target, m.kind, amount, false);
            if (op == OP_CHANGE) return;
            if (changed) finish_change(v);
            else reset_command(v);
            if (v->mode == VIM_NORMAL) {
                v->cursor = clamp(v, v->cursor);
                v->want = vcol_of(v, v->cursor);
                v->want_end = false;
            }
            return;
        }
    }
    v->cursor = in_visual(v) ? m.target : clamp(v, m.target);
    if (in_visual(v) && v->cursor > total(v)) v->cursor = total(v);
    if (!m.keep_want) {
        v->want = vcol_of(v, v->cursor);
        v->want_end = false;
    }
    if (m.end_want) v->want_end = true;
    reset_command(v);
}

static void run_visual_op(vim *v, int op, size_t amount)
{
    size_t lo = v->anchor < v->cursor ? v->anchor : v->cursor, hi = v->anchor < v->cursor ? v->cursor : v->anchor;
    bool lines = v->mode == VIM_VISUAL_LINE;
    leave_visual(v);
    v->cursor = lo;
    apply_op(v, op, lo, hi, lines ? MK_LINE : MK_INCL, amount, true);
    if (op == OP_CHANGE) return;
    if (v->mode == VIM_NORMAL) {
        v->cursor = clamp(v, v->cursor);
        v->want = vcol_of(v, v->cursor);
        v->want_end = false;
    }
    reset_command(v);
}

static void start_operator(vim *v, int op, uint32_t key)
{
    if (in_visual(v)) {
        bool has;
        size_t count = total_count(v, &has);
        run_visual_op(v, op, has ? count : 1);
        return;
    }
    (void)key;
    v->op = op;
}

static void line_operator(vim *v)
{
    bool has;
    size_t count = total_count(v, &has);
    size_t line = lof(v, v->cursor), n = nlines(v);
    if (count > 1 && line + 1 >= n) { /* Vim cannot go down from the last line. */
        v->failed = true;
        reset_command(v);
        return;
    }
    size_t last = line + count - 1 >= n ? n - 1 : line + count - 1;
    int op = v->op;
    size_t amount = 1;
    size_t saved = v->cursor;
    apply_op(v, op, ls(v, line), ls(v, last), MK_LINE, amount, false);
    if (op == OP_YANK) v->cursor = saved;
    if (op == OP_CHANGE) return;
    if (op != OP_YANK) finish_change(v);
    else reset_command(v);
    v->cursor = clamp(v, v->cursor);
    v->want = vcol_of(v, v->cursor);
    v->want_end = false;
}

static void toggle_chars(vim *v, long count)
{
    size_t line = lof(v, v->cursor), end = le(v, line), p = v->cursor;
    if (p >= end) return;
    size_t q = p;
    for (long i = 0; i < count && q < end; ++i) q = next_ch(v, q);
    change_case(v, p, q, 0);
    v->cursor = q;
    v->cursor = clamp(v, v->cursor);
}

static void replace_chars(vim *v, uint32_t c, long count)
{
    size_t line = lof(v, v->cursor), end = le(v, line), p = v->cursor, q = p;
    long have = 0;
    while (have < count && q < end) { q = next_ch(v, q); ++have; }
    if (have < count || p >= end) { v->failed = true; reset_command(v); return; }
    if (c == VIM_KEY_RETURN) {
        edit(v, p, q, "\n", 1);
        v->cursor = p + 1;
        return;
    }
    char buf[4];
    size_t w = put_utf8(buf, c);
    size_t cap = w * (size_t)count;
    char *text = malloc(cap + 1);
    if (!text) return;
    for (long i = 0; i < count; ++i) memcpy(text + (size_t)i * w, buf, w);
    edit(v, p, q, text, cap);
    free(text);
    v->cursor = p + cap - w;
}

static bool replay_dot(vim *v, size_t new_count);

static void enter_insert_cmd(vim *v, size_t at, int kind)
{
    bool has;
    size_t count = total_count(v, &has);
    enter_insert(v, at, kind, has ? count : 1);
}

static bool normal_key(vim *v, uint32_t k)
{
    bool visual = in_visual(v);
    if (v->pend == PEND_REG) {
        v->pend = PEND_NONE;
        if ((k >= 'a' && k <= 'z') || (k >= 'A' && k <= 'Z') || (k >= '0' && k <= '9') || k == '_' || k == '+' ||
            k == '*' || k == '-' || k == '"') v->reg = (int)k;
        return true;
    }
    if (k == VIM_KEY_ESCAPE || k == 3) {
        if (visual) leave_visual(v);
        reset_command(v);
        return true;
    }
    if (v->pend == PEND_NONE && ((k >= '1' && k <= '9') || (k == '0' && (v->op ? v->has2 : v->has1)))) {
        size_t *c = v->op ? &v->count2 : &v->count1;
        bool *h = v->op ? &v->has2 : &v->has1;
        if (*c < 100000000) *c = *c * 10 + (k - '0');
        *h = true;
        show_add(v, k);
        return true;
    }
    if (v->pend == PEND_NONE && k == '"') {
        v->pend = PEND_REG;
        show_add(v, k);
        return true;
    }
    if (!v->replaying) keys_add(&v->rec, k);
    show_add(v, k);
    bool has;
    size_t count = total_count(v, &has);
    long lcount = (long)count;

    if (v->pend == PEND_FIND) {
        int kind = (int)v->pend_arg;
        v->pend = PEND_NONE;
        v->find_kind = kind;
        v->find_char = k;
        motion_t m = compute_motion(v, (uint32_t)kind, k, false);
        apply_motion(v, m);
        return true;
    }
    if (v->pend == PEND_REPLACE) {
        v->pend = PEND_NONE;
        if (visual) {
            size_t lo = v->anchor < v->cursor ? v->anchor : v->cursor, hi = v->anchor < v->cursor ? v->cursor : v->anchor;
            bool lines = v->mode == VIM_VISUAL_LINE;
            leave_visual(v);
            size_t a = lines ? ls(v, lof(v, lo)) : lo;
            size_t b = lines ? le(v, lof(v, hi)) : (hi < le(v, lof(v, hi)) ? next_ch(v, hi) : hi);
            char buf[4];
            size_t w = put_utf8(buf, k);
            char *src = copy_range(v, a, b);
            if (src) {
                char *out = malloc((b - a) * 4 + 4);
                size_t n = 0;
                for (size_t p = 0; out && p < b - a;) {
                    unsigned char c = (unsigned char)src[p];
                    size_t cw = c < 0x80 ? 1 : c < 0xe0 ? 2 : c < 0xf0 ? 3 : 4;
                    if (c == '\n') { out[n++] = '\n'; p += 1; continue; }
                    memcpy(out + n, buf, w);
                    n += w;
                    p += cw;
                }
                if (out) edit(v, a, b, out, n);
                free(out);
                free(src);
            }
            v->cursor = clamp(v, a);
            reset_command(v);
            return true;
        }
        replace_chars(v, k, lcount);
        v->cursor = clamp(v, v->cursor);
        v->want = vcol_of(v, v->cursor);
        finish_change(v);
        return true;
    }
    if (v->pend == PEND_OBJECT) {
        bool around = v->pend_arg == 'a';
        v->pend = PEND_NONE;
        object_t o = compute_object(v, around, k, lcount);
        if (!o.ok) { v->failed = true; reset_command(v); return true; }
        if (visual) {
            if (o.kind == MK_LINE) {
                v->mode = VIM_VISUAL_LINE;
                v->anchor = ls(v, o.a);
                v->cursor = ls(v, o.b);
            } else {
                if (v->mode == VIM_VISUAL_LINE) v->mode = VIM_VISUAL; /* These objects are characterwise. */
                v->anchor = o.a;
                v->cursor = o.kind == MK_INCL ? o.b : o.b > o.a ? prev_ch(v, o.b) : o.a;
            }
            reset_command(v);
            return true;
        }
        if (v->op == OP_NONE) { reset_command(v); return true; }
        int op = v->op;
        if (o.kind == MK_LINE) {
            apply_op(v, op, ls(v, o.a), ls(v, o.b), MK_LINE, 1, false);
        } else {
            apply_op(v, op, o.a, o.b, o.kind, 1, false);
        }
        if (op == OP_CHANGE) return true;
        if (op != OP_YANK) finish_change(v);
        else reset_command(v);
        v->cursor = clamp(v, v->cursor);
        v->want = vcol_of(v, v->cursor);
        return true;
    }
    if (v->pend == PEND_G) {
        v->pend = PEND_NONE;
        switch (k) {
        case 'g': case '_': case 'e': case 'E': case 'j': case 'k': {
            motion_t m = compute_motion(v, 'g', k, true);
            apply_motion(v, m);
            return true;
        }
        case '~': case 'u': case 'U': {
            int op = k == '~' ? OP_TILDE : k == 'u' ? OP_LOWER : OP_UPPER;
            if (v->op == op) { line_operator(v); return true; }
            start_operator(v, op, k);
            return true;
        }
        case 'J': {
            if (visual) {
                size_t lo = v->anchor < v->cursor ? v->anchor : v->cursor, hi = v->anchor < v->cursor ? v->cursor : v->anchor;
                size_t f = lof(v, lo), l = lof(v, hi);
                leave_visual(v);
                join_lines(v, f, l > f ? l : f + 1, false);
                v->cursor = clamp(v, v->cursor);
                reset_command(v);
                return true;
            }
            size_t line = lof(v, v->cursor);
            join_lines(v, line, line + (count > 2 ? count - 1 : 1), false);
            v->cursor = clamp(v, v->cursor);
            finish_change(v);
            return true;
        }
        case 'I':
            enter_insert_cmd(v, ls(v, lof(v, v->cursor)), 0);
            return true;
        default:
            reset_command(v);
            return true;
        }
    }

    if (v->op >= OP_TILDE && !visual) {
        uint32_t again = v->op == OP_TILDE ? '~' : v->op == OP_LOWER ? 'u' : 'U';
        if (k == again) { line_operator(v); return true; }
    }
    /* A key that finishes an operator that was started with the same key. */
    if (v->op != OP_NONE && !visual && ((k == (uint32_t)v->op && v->op < 256) )) {
        line_operator(v);
        return true;
    }

    switch (k) {
    case 'd': case 'c': case 'y': case '<': case '>':
        start_operator(v, (int)k, k);
        return true;
    case 'g':
        v->pend = PEND_G;
        return true;
    case 'f': case 'F': case 't': case 'T':
        v->pend = PEND_FIND;
        v->pend_arg = k;
        return true;
    case 'r':
        v->pend = PEND_REPLACE;
        return true;
    case 'i': case 'a':
        if (v->op != OP_NONE || visual) {
            v->pend = PEND_OBJECT;
            v->pend_arg = k;
            return true;
        }
        if (k == 'i') {
            enter_insert_cmd(v, v->cursor, 0);
        } else {
            size_t line = lof(v, v->cursor);
            size_t p = v->cursor < le(v, line) ? next_ch(v, v->cursor) : v->cursor;
            enter_insert_cmd(v, p, 0);
        }
        return true;
    case 'I':
        if (visual) { reset_command(v); return true; }
        enter_insert_cmd(v, first_nonblank(v, lof(v, v->cursor)), 0);
        return true;
    case 'A':
        if (visual) { reset_command(v); return true; }
        enter_insert_cmd(v, le(v, lof(v, v->cursor)), 0);
        return true;
    case 'o':
    case 'O': {
        if (visual) {
            size_t t = v->anchor;
            v->anchor = v->cursor;
            v->cursor = t;
            reset_command(v);
            return true;
        }
        size_t line = lof(v, v->cursor);
        size_t e = le(v, line), s = ls(v, line);
        char indent[256];
        size_t in = 0;
        if (v->o.autoindent) {
            size_t ie = indent_end(v, line);
            in = ie - s < sizeof(indent) ? ie - s : sizeof(indent);
            if (in) HOST.copy(CTX, s, s + in, indent);
        }
        char *text = malloc(in + 2);
        if (!text) return true;
        if (k == 'o') {
            text[0] = '\n';
            memcpy(text + 1, indent, in);
            edit(v, e, e, text, in + 1);
            free(text);
            enter_insert_cmd(v, e + 1 + in, 1);
        } else {
            memcpy(text, indent, in);
            text[in] = '\n';
            edit(v, s, s, text, in + 1);
            free(text);
            enter_insert_cmd(v, s + in, 1);
            v->ins_kind = 1;
        }
        return true;
    }
    case 'x': case VIM_KEY_BACKSPACE + 1000:
        if (visual) { start_operator(v, OP_DELETE, k); return true; }
        if (le(v, lof(v, v->cursor)) == v->cursor) { reset_command(v); return true; }
        v->op = OP_DELETE;
        apply_motion(v, compute_motion(v, 'l', 0, false));
        return true;
    case 'X':
        if (visual) { v->mode = VIM_VISUAL_LINE; start_operator(v, OP_DELETE, k); return true; }
        if (v->cursor == ls(v, lof(v, v->cursor))) { reset_command(v); return true; }
        v->op = OP_DELETE;
        apply_motion(v, compute_motion(v, 'h', 0, false));
        return true;
    case 'D':
        if (visual) { v->mode = VIM_VISUAL_LINE; start_operator(v, OP_DELETE, k); return true; }
        v->op = OP_DELETE;
        apply_motion(v, compute_motion(v, '$', 0, false));
        return true;
    case 'C':
        if (visual) { v->mode = VIM_VISUAL_LINE; start_operator(v, OP_CHANGE, k); return true; }
        v->op = OP_CHANGE;
        apply_motion(v, compute_motion(v, '$', 0, false));
        return true;
    case 's':
        if (visual) { start_operator(v, OP_CHANGE, k); return true; }
        v->op = OP_CHANGE;
        if (le(v, lof(v, v->cursor)) == v->cursor) { apply_op(v, OP_CHANGE, v->cursor, v->cursor, MK_EXCL, 1, false); return true; }
        apply_motion(v, compute_motion(v, 'l', 0, false));
        return true;
    case 'S':
        if (visual) { v->mode = VIM_VISUAL_LINE; start_operator(v, OP_CHANGE, k); return true; }
        v->op = OP_CHANGE;
        line_operator(v);
        return true;
    case 'Y':
        if (visual) { v->mode = VIM_VISUAL_LINE; start_operator(v, OP_YANK, k); return true; }
        v->op = OP_YANK;
        line_operator(v);
        return true;
    case 'p': case 'P': {
        if (visual) {
            size_t length;
            bool lines;
            char *text = reg_get(v, v->reg, &length, &lines);
            if (!text) { reset_command(v); return true; }
            bool vlines = v->mode == VIM_VISUAL_LINE;
            size_t lo = v->anchor < v->cursor ? v->anchor : v->cursor, hi = v->anchor < v->cursor ? v->cursor : v->anchor;
            size_t first = lof(v, lo);
            size_t at = vlines ? ls(v, first) : lo;
            int saved = v->reg;
            v->reg = k == 'P' ? '_' : 0;
            run_visual_op(v, OP_DELETE, 1);
            v->reg = saved;
            (void)hi;
            size_t n = nlines(v);
            if (vlines) {
                bool empty = total(v) == 0;
                if (first >= n || empty) {
                    v->cursor = ls(v, n - 1);
                    if (empty) { edit(v, 0, 0, "\n", 1); v->cursor = 0; }
                    put_buffer(v, text, length, true, empty, lcount, false);
                    if (empty) {
                        /* The empty line that was left goes. */
                        size_t last = nlines(v) - 1;
                        size_t a2, b2;
                        lines_span(v, last, last, &a2, &b2);
                        if (le(v, last) == ls(v, last)) edit(v, a2, b2, "", 0);
                    }
                } else {
                    v->cursor = ls(v, first);
                    put_buffer(v, text, length, true, true, lcount, false);
                }
            } else {
                size_t line = lof(v, at);
                if (lines) {
                    edit(v, at, at, "\n", 1);
                    v->cursor = at;
                    put_buffer(v, text, length, true, false, lcount, false);
                } else if (at >= le(v, line) && at > ls(v, line)) {
                    v->cursor = prev_ch(v, at);
                    put_buffer(v, text, length, false, false, lcount, false);
                } else {
                    v->cursor = at;
                    put_buffer(v, text, length, false, true, lcount, false);
                }
            }
            v->cursor = clamp(v, v->cursor);
            v->want = vcol_of(v, v->cursor);
            v->want_end = false;
            finish_change(v);
            return true;
        }
        put_text(v, v->reg, k == 'P', lcount, false);
        v->cursor = clamp(v, v->cursor);
        v->want = vcol_of(v, v->cursor);
        v->want_end = false;
        finish_change(v);
        return true;
    }
    case 'J': {
        if (visual) {
            size_t lo = v->anchor < v->cursor ? v->anchor : v->cursor, hi = v->anchor < v->cursor ? v->cursor : v->anchor;
            size_t f = lof(v, lo), l = lof(v, hi);
            leave_visual(v);
            join_lines(v, f, l > f ? l : f + 1, true);
            v->cursor = clamp(v, v->cursor);
            reset_command(v);
            return true;
        }
        size_t line = lof(v, v->cursor);
        if (line + 1 >= nlines(v)) { reset_command(v); return true; }
        size_t last = line + (count > 2 ? count - 1 : 1);
        join_lines(v, line, last, true);
        v->cursor = clamp(v, v->cursor);
        v->want = vcol_of(v, v->cursor);
        finish_change(v);
        return true;
    }
    case '~':
        if (visual) { start_operator(v, OP_TILDE, k); return true; }
        toggle_chars(v, lcount);
        v->want = vcol_of(v, v->cursor);
        finish_change(v);
        return true;
    case 'u':
        if (visual) { start_operator(v, OP_LOWER, k); return true; }
        close_group(v);
        size_t restored = (size_t)-1;
        for (long i = 0; i < lcount; ++i) {
            if (!HOST.undo || !HOST.undo(CTX)) { v->failed = true; break; }
            if (v->un > 0) {
                restored = v->ucur[--v->un];
                stack_push(&v->rcur, &v->rn, &v->rcap, restored);
            }
        }
        v->host_known = false;
        pull_host(v);
        if (restored != (size_t)-1) v->cursor = restored < total(v) ? restored : total(v);
        v->cursor = clamp(v, v->cursor);
        v->want = vcol_of(v, v->cursor);
        reset_command(v);
        return true;
    case 'U':
        if (visual) { start_operator(v, OP_UPPER, k); return true; }
        reset_command(v);
        return true;
    case 18: /* Ctrl-R */
        close_group(v);
        for (long i = 0; i < lcount; ++i) {
            if (!HOST.redo || !HOST.redo(CTX)) { v->failed = true; break; }
            if (v->rn > 0) stack_push(&v->ucur, &v->un, &v->ucap, v->rcur[--v->rn]);
        }
        v->host_known = false;
        pull_host(v);
        v->cursor = clamp(v, v->cursor);
        v->want = vcol_of(v, v->cursor);
        reset_command(v);
        return true;
    case '.':
        reset_command(v);
        if (!v->dot.count) v->failed = true;
        replay_dot(v, has ? count : 0);
        return true;
    case 'v':
        if (v->mode == VIM_VISUAL) { leave_visual(v); reset_command(v); return true; }
        if (v->mode == VIM_VISUAL_LINE) { v->mode = VIM_VISUAL; reset_command(v); return true; }
        v->mode = VIM_VISUAL;
        v->anchor = v->cursor;
        reset_command(v);
        return true;
    case 'V':
        if (v->mode == VIM_VISUAL_LINE) { leave_visual(v); reset_command(v); return true; }
        if (v->mode == VIM_VISUAL) { v->mode = VIM_VISUAL_LINE; reset_command(v); return true; }
        v->mode = VIM_VISUAL_LINE;
        v->anchor = v->cursor;
        reset_command(v);
        return true;
    case ':':
        start_command_line(v, ':');
        return true;
    case '/':
    case '?':
        start_command_line(v, (int)k);
        return true;
    default:
        break;
    }
    /* Motions. */
    static const char motions[] = "hjkl0^$wWbBeE%;,{}nN*#+-_G ";
    if (k == VIM_KEY_LEFT || k == VIM_KEY_RIGHT || k == VIM_KEY_UP || k == VIM_KEY_DOWN || k == VIM_KEY_RETURN ||
        k == VIM_KEY_BACKSPACE || (k < 0x80 && k != 0 && strchr(motions, (int)k))) {
        apply_motion(v, compute_motion(v, k, 0, false));
        return true;
    }
    v->failed = true;
    reset_command(v);
    return true;
}

static bool replay_dot(vim *v, size_t new_count)
{
    if (!v->dot_valid || v->replaying) return false;
    keylist keys = {0};
    keys_copy(&keys, &v->dot);
    char *insert = v->dot_insert ? strdup(v->dot_insert) : NULL;
    int reg = v->dot_reg;
    size_t count = new_count ? new_count : v->dot_count;
    if (new_count) v->dot_count = new_count;
    v->replaying = true;
    if (reg) { normal_key(v, '"'); normal_key(v, (uint32_t)reg); }
    if (count) {
        char digits[24];
        snprintf(digits, sizeof(digits), "%zu", count);
        for (char *d = digits; *d; ++d) normal_key(v, (uint32_t)*d);
    }
    for (size_t i = 0; i < keys.count; ++i) normal_key(v, keys.keys[i]);
    if (v->mode == VIM_INSERT) {
        if (insert && *insert) {
            size_t n = strlen(insert);
            edit(v, v->cursor, v->cursor, insert, n);
            v->cursor += n;
        }
        leave_insert(v);
    }
    v->replaying = false;
    free(keys.keys);
    free(insert);
    return true;
}

/* ---- The public side ---- */

vim *vim_create(const vim_host *host)
{
    vim *v = calloc(1, sizeof(vim));
    if (!v) return NULL;
    v->h = *host;
    v->mode = VIM_NORMAL;
    v->o.shiftwidth = 8;
    v->o.tabstop = 8;
    v->unnamed = '0';
    return v;
}

void vim_destroy(vim *v)
{
    if (!v) return;
    for (int i = 0; i < 128; ++i) free(v->regs[i].text);
    free(v->ucur);
    free(v->rcur);
    free(v->rec.keys);
    free(v->dot.keys);
    free(v->pending_dot.keys);
    free(v->dot_insert);
    free(v->pattern);
    free(v->last_clip);
    free(v);
}

vim_options *vim_options_of(vim *v) { return &v->o; }

void vim_reset(vim *v)
{
    close_group(v);
    if (v->mode == VIM_INSERT) leave_insert(v);
    v->mode = VIM_NORMAL;
    reset_command(v);
    v->host_known = false;
    v->un = v->rn = 0; /* Another text has its own undo history. */
}

bool vim_failed(const vim *v) { return v->failed; }

bool vim_key(vim *v, uint32_t key)
{
    v->message[0] = 0;
    v->failed = false;
    pull_host(v);
    bool used = true;
    switch (v->mode) {
    case VIM_INSERT:
        if (key == VIM_KEY_ESCAPE || key == 3) leave_insert(v);
        else used = false;
        break;
    case VIM_COMMAND:
        used = command_line_key(v, key);
        break;
    default:
        if (key == 0 || (key < 0x20 && key != VIM_KEY_ESCAPE && key != 18 && key != 3 && key != VIM_KEY_RETURN)) {
            used = false;
        } else {
            used = normal_key(v, key);
        }
        break;
    }
    if (used) {
        if (v->mode != VIM_INSERT) close_group(v);
        push_host(v);
    }
    return used;
}

void vim_text(vim *v, const char *text, size_t length)
{
    if (v->mode == VIM_INSERT) return;
    for (size_t i = 0; i < length;) {
        unsigned char c = (unsigned char)text[i];
        size_t w = c < 0x80 ? 1 : c < 0xe0 ? 2 : c < 0xf0 ? 3 : 4;
        if (i + w > length) w = length - i;
        uint32_t cp = w == 1 ? c : c & (0x7fu >> w);
        for (size_t j = 1; j < w; ++j) cp = cp << 6 | ((unsigned char)text[i + j] & 0x3f);
        vim_key(v, cp);
        i += w;
    }
}

bool vim_wants_text(const vim *v)
{
    return v->mode == VIM_COMMAND || v->pend == PEND_FIND || v->pend == PEND_REPLACE;
}

vim_mode vim_mode_of(const vim *v) { return v->mode; }
size_t vim_cursor(const vim *v) { return v->cursor; }
const char *vim_message(const vim *v) { return v->message; }

size_t vim_status(const vim *v, char *out, size_t capacity)
{
    if (!capacity) return 0;
    const char *text;
    char buf[640];
    switch (v->mode) {
    case VIM_INSERT: text = "-- INSERT --"; break;
    case VIM_VISUAL: text = "-- VISUAL --"; break;
    case VIM_VISUAL_LINE: text = "-- VISUAL LINE --"; break;
    case VIM_COMMAND:
        snprintf(buf, sizeof(buf), "%c%s", v->cmd_type, v->cmd);
        text = buf;
        break;
    default: text = v->message[0] ? v->message : ""; break;
    }
    int n = snprintf(out, capacity, "%s%s%s", text, v->show[0] && v->mode != VIM_COMMAND ? "  " : "",
                     v->mode == VIM_COMMAND ? "" : v->show);
    if (n < 0) n = 0;
    return (size_t)n < capacity ? (size_t)n : capacity - 1;
}
