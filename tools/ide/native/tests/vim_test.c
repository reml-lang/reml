/* Runs key sequences through the Vim state machine on a plain string. The
 * expected results come from the real Vim (tests/vim_golden.py writes them),
 * so a failure is a difference from Vim.
 *
 *   vim_test cases.txt            checks every case
 *   vim_test --run TEXT KEYS      prints the line, the byte column and the text */

#include "vim.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { char *text; size_t length; } snapshot;

typedef struct {
    char *text;
    size_t length, anchor, cursor;
    snapshot *undo, *redo;
    size_t undo_count, redo_count;
    int depth;
    bool fresh;
    char *clipboard;
} fake;

static void snap_push(snapshot **list, size_t *count, const fake *f)
{
    *list = realloc(*list, (*count + 1) * sizeof(snapshot));
    (*list)[*count].text = malloc(f->length + 1);
    memcpy((*list)[*count].text, f->text, f->length);
    (*list)[*count].length = f->length;
    ++*count;
}

static size_t f_length(void *c) { return ((fake *)c)->length; }

static size_t f_count(void *c)
{
    fake *f = c;
    size_t n = 1;
    for (size_t i = 0; i < f->length; ++i) n += f->text[i] == '\n';
    return n;
}

static size_t f_start(void *c, size_t line)
{
    fake *f = c;
    size_t p = 0;
    while (line > 0 && p < f->length) {
        if (f->text[p++] == '\n') --line;
    }
    return line ? f->length : p;
}

static size_t f_end(void *c, size_t line)
{
    fake *f = c;
    size_t p = f_start(c, line);
    while (p < f->length && f->text[p] != '\n') ++p;
    return p;
}

static size_t f_line_of(void *c, size_t offset)
{
    fake *f = c;
    size_t line = 0;
    for (size_t i = 0; i < offset && i < f->length; ++i) line += f->text[i] == '\n';
    return line;
}

static void f_copy(void *c, size_t a, size_t b, char *out)
{
    fake *f = c;
    memcpy(out, f->text + a, b - a);
}

static void f_replace(void *c, size_t a, size_t b, const char *text, size_t n)
{
    fake *f = c;
    if (f->fresh) {
        snap_push(&f->undo, &f->undo_count, f);
        f->redo_count = 0;
        f->fresh = false;
    }
    char *grown = malloc(f->length - (b - a) + n + 1);
    memcpy(grown, f->text, a);
    memcpy(grown + a, text, n);
    memcpy(grown + a + n, f->text + b, f->length - b);
    f->length = f->length - (b - a) + n;
    free(f->text);
    f->text = grown;
    f->anchor = f->cursor = a + n;
}

static void f_get(void *c, size_t *a, size_t *k)
{
    fake *f = c;
    *a = f->anchor;
    *k = f->cursor;
}

static void f_select(void *c, size_t a, size_t k)
{
    fake *f = c;
    f->anchor = a;
    f->cursor = k;
}

static void f_begin(void *c)
{
    fake *f = c;
    ++f->depth;
}

static void f_end_group(void *c) { if (((fake *)c)->depth > 0) --((fake *)c)->depth; }

static bool f_undo(void *c)
{
    fake *f = c;
    if (!f->undo_count) return false;
    snap_push(&f->redo, &f->redo_count, f);
    snapshot s = f->undo[--f->undo_count];
    f->fresh = true;
    free(f->text);
    f->text = s.text;
    f->length = s.length;
    f->anchor = f->cursor = f->cursor > f->length ? f->length : f->cursor;
    return true;
}

static bool f_redo(void *c)
{
    fake *f = c;
    if (!f->redo_count) return false;
    snap_push(&f->undo, &f->undo_count, f);
    snapshot s = f->redo[--f->redo_count];
    f->fresh = true;
    free(f->text);
    f->text = s.text;
    f->length = s.length;
    f->anchor = f->cursor = f->cursor > f->length ? f->length : f->cursor;
    return true;
}

static char *f_clip_get(void *c)
{
    fake *f = c;
    return f->clipboard ? strdup(f->clipboard) : NULL;
}

static void f_clip_set(void *c, const char *text, size_t n)
{
    fake *f = c;
    free(f->clipboard);
    f->clipboard = malloc(n + 1);
    memcpy(f->clipboard, text, n);
    f->clipboard[n] = 0;
}

static vim_host make_host(fake *f)
{
    vim_host h = {f, f_length, f_count, f_start, f_end, f_line_of, f_copy, f_replace, f_get, f_select,
                  f_begin, f_end_group, f_undo, f_redo, f_clip_get, f_clip_set, NULL};
    return h;
}

/* Turns "a\nb" with escapes into bytes. */
static char *unescape(const char *s, size_t *length)
{
    char *out = malloc(strlen(s) + 1);
    size_t n = 0;
    for (; *s; ++s) {
        if (*s == '\\' && s[1] == 'n') { out[n++] = '\n'; ++s; }
        else if (*s == '\\' && s[1] == 't') { out[n++] = '\t'; ++s; }
        else if (*s == '\\' && s[1] == '\\') { out[n++] = '\\'; ++s; }
        else out[n++] = *s;
    }
    out[n] = 0;
    *length = n;
    return out;
}

static uint32_t *parse_keys(const char *s, size_t *count)
{
    uint32_t *keys = malloc((strlen(s) + 1) * sizeof(uint32_t));
    size_t n = 0;
    while (*s) {
        if (*s == '<') {
            const char *e = strchr(s, '>');
            if (e) {
                size_t len = (size_t)(e - s) + 1;
                if (len == 5 && !strncmp(s, "<Esc>", 5)) { keys[n++] = 0x1b; s += len; continue; }
                if (len == 4 && !strncmp(s, "<CR>", 4)) { keys[n++] = '\r'; s += len; continue; }
                if (len == 4 && !strncmp(s, "<BS>", 4)) { keys[n++] = 0x7f; s += len; continue; }
                if (len == 5 && !strncmp(s, "<Tab>", 5)) { keys[n++] = '\t'; s += len; continue; }
                if (len == 4 && !strncmp(s, "<lt>", 4)) { keys[n++] = '<'; s += len; continue; }
                if (len == 6 && !strncmp(s, "<Sync>", 6)) { keys[n++] = 0xffffffffu; s += len; continue; }
                if (len == 5 && !strncmp(s, "<C-", 3) && s[3] >= 'a' && s[3] <= 'z') { keys[n++] = (uint32_t)(s[3] - 'a' + 1); s += len; continue; }
                if (len == 5 && !strncmp(s, "<C-", 3) && s[3] >= 'A' && s[3] <= 'Z') { keys[n++] = (uint32_t)(s[3] - 'A' + 1); s += len; continue; }
            }
        }
        unsigned char c = (unsigned char)*s;
        size_t w = c < 0x80 ? 1 : c < 0xe0 ? 2 : c < 0xf0 ? 3 : 4;
        uint32_t cp = w == 1 ? c : c & (0x7fu >> w);
        for (size_t i = 1; i < w && s[i]; ++i) cp = cp << 6 | ((unsigned char)s[i] & 0x3f);
        keys[n++] = cp;
        s += w;
    }
    *count = n;
    return keys;
}

static size_t encode(char *out, uint32_t c)
{
    if (c < 0x80) { out[0] = (char)c; return 1; }
    if (c < 0x800) { out[0] = (char)(0xc0 | c >> 6); out[1] = (char)(0x80 | (c & 0x3f)); return 2; }
    if (c < 0x10000) { out[0] = (char)(0xe0 | c >> 12); out[1] = (char)(0x80 | ((c >> 6) & 0x3f)); out[2] = (char)(0x80 | (c & 0x3f)); return 3; }
    out[0] = (char)(0xf0 | c >> 18); out[1] = (char)(0x80 | ((c >> 12) & 0x3f)); out[2] = (char)(0x80 | ((c >> 6) & 0x3f)); out[3] = (char)(0x80 | (c & 0x3f));
    return 4;
}

typedef struct { char *text; size_t line, column; char message[160]; } outcome;

static void run(const char *text_escaped, const char *keys_text, bool clipboard, outcome *out)
{
    fake f = {0};
    size_t tl;
    char *text = unescape(text_escaped, &tl);
    f.text = text;
    f.fresh = true; /* In Vim every change since the last undo is one block here. */
    f.length = tl;
    vim_host host = make_host(&f);
    vim *v = vim_create(&host);
    vim_options_of(v)->clipboard = clipboard;
    size_t count;
    uint32_t *keys = parse_keys(keys_text, &count);
    bool dropping = false;
    f_begin(&f); /* One :normal command is one undo block in Vim. */
    for (size_t i = 0; i < count; ++i) {
        uint32_t k = keys[i];
        if (k == 0xffffffffu) { f_end_group(&f); f_begin(&f); dropping = false; continue; }
        if (dropping) continue;
        bool used = vim_key(v, k);
        if (vim_failed(v)) dropping = true; /* Vim drops the rest of what was typed in one :normal. */
        if (!used && vim_mode_of(v) == VIM_INSERT) {
            char buf[4];
            if (k == '\r') f_replace(&f, f.cursor, f.cursor, "\n", 1);
            else if (k == 0x7f) {
                if (f.cursor > 0) {
                    size_t a = f.cursor - 1;
                    while (a > 0 && ((unsigned char)f.text[a] & 0xc0) == 0x80) --a;
                    f_replace(&f, a, f.cursor, "", 0);
                }
            } else {
                size_t w = encode(buf, k);
                f_replace(&f, f.cursor, f.cursor, buf, w);
            }
        }
    }
    f_end_group(&f);
    size_t cursor = vim_mode_of(v) == VIM_INSERT ? f.cursor : vim_cursor(v);
    size_t line = 1, start = 0;
    for (size_t i = 0; i < cursor && i < f.length; ++i) {
        if (f.text[i] == '\n') { ++line; start = i + 1; }
    }
    out->line = line;
    out->column = cursor - start + 1;
    out->text = malloc(f.length + 1);
    memcpy(out->text, f.text, f.length);
    out->text[f.length] = 0;
    snprintf(out->message, sizeof(out->message), "%s", vim_message(v));
    vim_destroy(v);
    free(keys);
    free(f.text);
    free(f.clipboard);
}

static void print_escaped(const char *s)
{
    for (; *s; ++s) {
        if (*s == '\n') fputs("\\n", stdout);
        else if (*s == '\t') fputs("\\t", stdout);
        else if (*s == '\\') fputs("\\\\", stdout);
        else putchar(*s);
    }
}

int main(int argc, char **argv)
{
    if (argc >= 4 && !strcmp(argv[1], "--run")) {
        outcome o;
        run(argv[2], argv[3], false, &o);
        printf("%zu %zu\n", o.line, o.column);
        print_escaped(o.text);
        printf("\n");
        free(o.text);
        return 0;
    }
    if (argc < 2) { fprintf(stderr, "usage: vim_test CASES | --run TEXT KEYS\n"); return 2; }
    FILE *file = fopen(argv[1], "r");
    if (!file) { fprintf(stderr, "cannot open %s\n", argv[1]); return 2; }
#ifdef _WIN32 /* No getline. The longest case line is far shorter than this. */
    static char line[1 << 16];
#else
    char *line = NULL;
    size_t capacity = 0;
#endif
    int checked = 0, failed = 0, skipped = 0;
#ifdef _WIN32
    while (fgets(line, sizeof(line), file)) {
#else
    while (getline(&line, &capacity, file) > 0) {
#endif
        size_t n = strlen(line);
        while (n && (line[n - 1] == '\n' || line[n - 1] == '\r')) line[--n] = 0;
        if (!n || line[0] == '#') continue;
        char *fields[8] = {0};
        size_t nf = 0;
        char *p = line;
        while (nf < 8) {
            fields[nf++] = p;
            char *tab = strchr(p, '\t');
            if (!tab) break;
            *tab = 0;
            p = tab + 1;
        }
        /* name, text, keys, flags, expected text, line, column */
        if (nf < 7) { ++skipped; continue; }
        outcome o;
        run(fields[1], fields[2], false, &o);
        size_t el;
        char *expected = unescape(fields[4], &el);
        bool text_ok = strcmp(o.text, expected) == 0;
        bool cursor_ok = true;
        if (strstr(fields[3], "nocursor") == NULL) {
            cursor_ok = (size_t)atoi(fields[5]) == o.line && (size_t)atoi(fields[6]) == o.column;
        }
        ++checked;
        if (!text_ok || !cursor_ok) {
            ++failed;
            printf("FAIL %s: keys=%s\n", fields[0], fields[2]);
            if (!text_ok) { printf("  expected text: "); print_escaped(expected); printf("\n  actual text:   "); print_escaped(o.text); printf("\n"); }
            if (!cursor_ok) printf("  expected cursor %s:%s, actual %zu:%zu\n", fields[5], fields[6], o.line, o.column);
        }
        free(expected);
        free(o.text);
    }
#ifndef _WIN32
    free(line);
#endif
    fclose(file);
    printf("%d cases, %d failed%s\n", checked, failed, skipped ? " (some lines skipped)" : "");
    return failed ? 1 : 0;
}
