#include "../app/emacs.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* The Emacs state machine against a plain text buffer. */

enum { CAPACITY = 4096, UNDO_MAX = 64 };

typedef struct { char text[CAPACITY]; size_t length, anchor, cursor; } snapshot;

static struct {
    snapshot now;
    snapshot undo[UNDO_MAX], redo[UNDO_MAX];
    size_t undo_count, redo_count;
    char clip[CAPACITY];
    bool clip_set_by_us;
    int last_command;
} fake;

static size_t f_length(void *c) { (void)c; return fake.now.length; }

static size_t f_line_count(void *c)
{
    (void)c;
    size_t n = 1;
    for (size_t i = 0; i < fake.now.length; ++i) n += fake.now.text[i] == '\n';
    return n;
}

static size_t f_line_start(void *c, size_t line)
{
    (void)c;
    size_t at = 0;
    for (; line > 0; --line) {
        while (at < fake.now.length && fake.now.text[at] != '\n') ++at;
        if (at < fake.now.length) ++at;
    }
    return at;
}

static size_t f_line_end(void *c, size_t line)
{
    size_t at = f_line_start(c, line);
    while (at < fake.now.length && fake.now.text[at] != '\n') ++at;
    return at;
}

static size_t f_line_of(void *c, size_t offset)
{
    (void)c;
    size_t line = 0;
    for (size_t i = 0; i < offset && i < fake.now.length; ++i) line += fake.now.text[i] == '\n';
    return line;
}

static void f_copy(void *c, size_t start, size_t end, char *out)
{
    (void)c;
    memcpy(out, fake.now.text + start, end - start);
}

static void f_replace(void *c, size_t start, size_t end, const char *text, size_t length)
{
    (void)c;
    if (fake.undo_count < UNDO_MAX) fake.undo[fake.undo_count++] = fake.now;
    fake.redo_count = 0;
    memmove(fake.now.text + start + length, fake.now.text + end, fake.now.length - end);
    memcpy(fake.now.text + start, text, length);
    fake.now.length = fake.now.length - (end - start) + length;
    fake.now.anchor = fake.now.cursor = start + length;
}

static void f_get_selection(void *c, size_t *anchor, size_t *cursor) { (void)c; *anchor = fake.now.anchor; *cursor = fake.now.cursor; }
static void f_select(void *c, size_t anchor, size_t cursor) { (void)c; fake.now.anchor = anchor; fake.now.cursor = cursor; }

static bool f_undo(void *c)
{
    (void)c;
    if (!fake.undo_count) return false;
    fake.redo[fake.redo_count++] = fake.now;
    fake.now = fake.undo[--fake.undo_count];
    return true;
}

static bool f_redo(void *c)
{
    (void)c;
    if (!fake.redo_count) return false;
    fake.undo[fake.undo_count++] = fake.now;
    fake.now = fake.redo[--fake.redo_count];
    return true;
}

static size_t f_page_lines(void *c) { (void)c; return 5; }
static char *f_clip_get(void *c) { (void)c; return fake.clip[0] ? strdup(fake.clip) : NULL; }

static void f_clip_set(void *c, const char *text, size_t length)
{
    (void)c;
    memcpy(fake.clip, text, length);
    fake.clip[length] = '\0';
}

static bool f_command(void *c, emacs_command command) { (void)c; fake.last_command = (int)command; return true; }

static emacs_host host(void)
{
    return (emacs_host){.length = f_length, .line_count = f_line_count, .line_start = f_line_start, .line_end = f_line_end,
                        .line_of = f_line_of, .copy = f_copy, .replace = f_replace, .get_selection = f_get_selection,
                        .select = f_select, .undo = f_undo, .redo = f_redo, .page_lines = f_page_lines,
                        .clipboard_get = f_clip_get, .clipboard_set = f_clip_set, .command = f_command};
}

/* "ab|c^d": the point is |, the mark ^ (either may be left out). */
static void load(const char *marked, size_t *mark_at)
{
    memset(&fake.now, 0, sizeof(fake.now));
    fake.undo_count = fake.redo_count = 0;
    size_t point = 0;
    *mark_at = (size_t)-1;
    for (const char *p = marked; *p; ++p) {
        if (*p == '|') point = fake.now.length;
        else if (*p == '^') *mark_at = fake.now.length;
        else fake.now.text[fake.now.length++] = *p;
    }
    fake.now.anchor = fake.now.cursor = point;
}

static void show(const emacs *e, char *out, bool with_mark)
{
    size_t mark;
    const bool has_mark = emacs_mark(e, &mark, NULL) && with_mark;
    size_t n = 0;
    for (size_t i = 0; i <= fake.now.length; ++i) {
        if (has_mark && i == mark) out[n++] = '^';
        if (i == fake.now.cursor) out[n++] = '|';
        if (i < fake.now.length) out[n++] = fake.now.text[i];
    }
    out[n] = '\0';
}

static size_t utf8_size(unsigned char c) { return c >= 0xf0 ? 4 : c >= 0xe0 ? 3 : c >= 0xc0 ? 2 : 1; }

/* Space-separated keys: C-f M-f C-M-_ RET DEL SPC ESC TAB <left> ..., or plain text typed key by key. */
static bool press(emacs *e, const char *keys, bool *last_taken)
{
    char copy[512];
    snprintf(copy, sizeof(copy), "%s", keys);
    for (char *token = strtok(copy, " "); token; token = strtok(NULL, " ")) {
        unsigned mods = 0;
        const char *base = token;
        while (base[0] && base[1] == '-' && (base[0] == 'C' || base[0] == 'M') && base[2]) {
            mods |= base[0] == 'C' ? EMACS_CTRL : EMACS_META;
            base += 2;
        }
        static const struct { const char *name; uint32_t code; } names[] = {
            {"RET", EMACS_KEY_RETURN}, {"DEL", EMACS_KEY_BACKSPACE}, {"SPC", ' '}, {"ESC", EMACS_KEY_ESCAPE},
            {"TAB", EMACS_KEY_TAB}, {"<left>", EMACS_KEY_LEFT}, {"<right>", EMACS_KEY_RIGHT}, {"<up>", EMACS_KEY_UP},
            {"<down>", EMACS_KEY_DOWN}, {"<home>", EMACS_KEY_HOME}, {"<end>", EMACS_KEY_END},
            {"<prior>", EMACS_KEY_PAGE_UP}, {"<next>", EMACS_KEY_PAGE_DOWN}, {"<delete>", EMACS_KEY_DELETE}};
        bool named = false;
        for (size_t i = 0; i < sizeof(names) / sizeof(names[0]); ++i) {
            if (!strcmp(base, names[i].name)) {
                *last_taken = emacs_key(e, (emacs_event){names[i].code, mods});
                named = true;
            }
        }
        if (named) continue;
        if (mods) {
            *last_taken = emacs_key(e, (emacs_event){(unsigned char)base[0], mods});
            continue;
        }
        for (const char *p = base; *p;) { /* Typed text, which the editor would insert. */
            const size_t size = utf8_size((unsigned char)*p);
            uint32_t code = (unsigned char)*p;
            if (size == 2) code = (code & 0x1fu) << 6 | (p[1] & 0x3fu);
            else if (size == 3) code = (code & 0x0fu) << 12 | (p[1] & 0x3fu) << 6 | (p[2] & 0x3fu);
            *last_taken = emacs_key(e, (emacs_event){code, 0});
            /* Insert it as the editor would. */
            if (!*last_taken) {
                const size_t at = fake.now.cursor;
                f_replace(NULL, at, at, p, size);
            }
            p += size;
        }
    }
    return true;
}

static int failures, total;

static emacs *make(void)
{
    const emacs_host h = host();
    emacs *e = emacs_create(&h);
    emacs_options_of(e)->clipboard = true;
    return e;
}

static void check(const char *name, const char *before, const char *keys, const char *after)
{
    size_t mark;
    load(before, &mark);
    fake.clip[0] = '\0';
    fake.last_command = -1;
    emacs *e = make();
    bool taken = false;
    press(e, keys, &taken);
    char got[CAPACITY];
    show(e, got, strchr(after, '^') != NULL);
    ++total;
    if (strcmp(got, after)) {
        ++failures;
        printf("FAIL %s: [%s] %s\n  expected [%s]\n  got      [%s]\n", name, before, keys, after, got);
    }
    emacs_destroy(e);
}

static void check_status(const char *name, const char *before, const char *keys, const char *contains)
{
    size_t mark;
    load(before, &mark);
    emacs *e = make();
    bool taken;
    press(e, keys, &taken);
    char status[128];
    emacs_status(e, status, sizeof(status));
    ++total;
    if (!strstr(status, contains)) {
        ++failures;
        printf("FAIL status %s: [%s] %s\n  wanted \"%s\" in \"%s\"\n", name, before, keys, contains, status);
    }
    emacs_destroy(e);
}

static void check_command(const char *name, const char *keys, emacs_command wanted)
{
    size_t mark;
    load("|x", &mark);
    fake.last_command = -1;
    emacs *e = make();
    bool taken;
    press(e, keys, &taken);
    ++total;
    if (fake.last_command != (int)wanted) {
        ++failures;
        printf("FAIL command %s: %s gave %d, wanted %d\n", name, keys, fake.last_command, (int)wanted);
    }
    emacs_destroy(e);
}

static void check_taken(const char *name, const char *keys, bool wanted)
{
    size_t mark;
    load("a|b", &mark);
    emacs *e = make();
    bool taken = !wanted;
    press(e, keys, &taken);
    ++total;
    if (taken != wanted) {
        ++failures;
        printf("FAIL taken %s: %s gave %d\n", name, keys, taken);
    }
    emacs_destroy(e);
}

static void check_clip(const char *name, const char *before, const char *keys, const char *clip)
{
    size_t mark;
    load(before, &mark);
    fake.clip[0] = '\0';
    emacs *e = make();
    bool taken;
    press(e, keys, &taken);
    ++total;
    if (strcmp(fake.clip, clip)) {
        ++failures;
        printf("FAIL clipboard %s: [%s] %s gave \"%s\", wanted \"%s\"\n", name, before, keys, fake.clip, clip);
    }
    emacs_destroy(e);
}

static void check_clip_yank(const char *name, const char *clip, const char *after)
{
    size_t mark;
    load("|", &mark);
    snprintf(fake.clip, sizeof(fake.clip), "%s", clip);
    emacs *e = make();
    bool taken;
    press(e, "C-y", &taken);
    char got[CAPACITY];
    show(e, got, false);
    ++total;
    if (strcmp(got, after)) {
        ++failures;
        printf("FAIL clipboard yank %s: got [%s], wanted [%s]\n", name, got, after);
    }
    emacs_destroy(e);
}

int main(void)
{
    /* Moving. */
    check("f", "a|bc", "C-f", "ab|c");
    check("b", "ab|c", "C-b", "a|bc");
    check("f ja", "あ|い", "C-f", "あい|");
    check("f end", "abc|", "C-f", "abc|");
    check("e", "a|b\ncd", "C-e", "ab|\ncd");
    check("a", "ab|\ncd", "C-a", "|ab\ncd");
    check("n", "ab|\ncd", "C-n", "ab\ncd|");
    check("n clamp", "abcd|\nef", "C-n", "abcd\nef|");
    check("n goal", "abcd|\nef\nghijk", "C-n C-n", "abcd\nef\nghij|k");
    check("n wide", "あい|\nabcd", "C-n", "あい\nabcd|");
    check("n narrow to wide", "ab|cd\nあいう", "C-n", "abcd\nあ|いう");
    check("p", "ab\ncd|", "C-p", "ab|\ncd");
    check("p first", "ab|", "C-p", "|ab");
    check("count", "|abcdef", "C-u 3 C-f", "abc|def");
    check("count C-u", "|abcdef", "C-u C-f", "abcd|ef");
    check("count 16", "|abcdefghijklmnopqrstuvwxyz", "C-u C-u C-f", "abcdefghijklmnop|qrstuvwxyz");
    check("count meta", "|abcdef", "M-3 C-f", "abc|def");
    check("count two digits", "|abcdefghijklmnop", "C-u 1 2 C-f", "abcdefghijkl|mnop");
    check("M-f", "|foo bar", "M-f", "foo| bar");
    check("M-f twice", "|foo bar", "M-f M-f", "foo bar|");
    check("M-b", "foo bar|", "M-b", "foo |bar");
    check("M-b twice", "foo bar|", "M-b M-b", "|foo bar");
    check("M-f ja", "|日本語のテスト", "M-f", "日本語|のテスト");
    check("M-f ja 2", "|日本語のテスト", "M-f M-f", "日本語の|テスト");
    check("M-f ja 3", "|日本語のテスト", "M-f M-f M-f", "日本語のテスト|");
    check("M-f spaces", "|  foo", "M-f", "  foo|");
    check("M-f underscore", "|foo_bar", "M-f", "foo|_bar");
    check("M-f newline", "|a\nb", "M-f M-f", "a\nb|");
    check("M-f count", "|a b c d", "M-2 M-f", "a b| c d");
    check("M-<", "ab|c", "M-<", "|abc");
    check("M->", "a|bc", "M->", "abc|");
    check("arrow left", "a|b", "<left>", "|ab");
    check("arrow right", "a|b", "<right>", "ab|");
    check("arrow down", "a|b\ncd", "<down>", "ab\nc|d");
    check("home end", "a|b\ncd", "<end> <home>", "|ab\ncd");
    check("C-v", "|a\nb\nc\nd\ne\nf", "C-v", "a\nb\nc\n|d\ne\nf");
    check("M-v", "a\nb\nc\n|d\ne\nf", "M-v", "|a\nb\nc\nd\ne\nf");
    check("M-m", "  ab|c", "M-m", "  |abc");
    check("meta right", "|foo bar", "M-<right>", "foo| bar");
    check("meta left", "foo bar|", "M-<left>", "foo |bar");

    /* Killing and yanking. */
    check("C-k", "a|bc def", "C-k", "a|");
    check("C-k yank", "a|bc def", "C-k C-y", "abc def|");
    check("C-k eol", "ab|\ncd", "C-k", "ab|cd");
    check("C-k line", "a|b  \ncd", "C-k", "a|\ncd");
    check("C-k blank rest", "ab|  \ncd", "C-k", "ab|cd");
    check("C-k twice", "a|b\ncd", "C-k C-k", "a|cd");
    check("C-k twice yank", "a|b\ncd", "C-k C-k C-y", "ab\n|cd");
    check("C-k count", "|ab\ncd\nef", "C-u 2 C-k", "|ef");
    check("C-k count yank", "|ab\ncd\nef", "C-u 2 C-k C-y", "ab\ncd\n|ef");
    check("C-k zero", "ab|cd", "C-u 0 C-k", "|cd");
    check("C-k end", "ab|", "C-k", "ab|");
    check("C-k not chained", "a|bc\nd", "C-k C-f C-k C-y", "a\nd|");
    check("C-w", "a|bc", "C-SPC C-f C-f C-w", "a|");
    check("C-w yank", "a|bc", "C-SPC C-f C-f C-w C-y", "abc|");
    check("C-w backwards", "abc|", "C-SPC C-b C-b C-w", "a|");
    check("M-w", "|abc", "C-SPC C-f C-f M-w", "ab|c");
    check("M-w yank", "|abc", "C-SPC C-f C-f M-w C-y", "abab|c");
    check("C-w no mark", "a|b", "C-w", "a|b");
    check("M-d", "|abc def", "M-d", "| def");
    check("M-d twice", "|abc def", "M-d M-d C-y", "abc def|");
    check("M-DEL", "abc def|", "M-DEL", "abc |");
    check("M-DEL twice", "abc def|", "M-DEL M-DEL C-y", "abc def|");
    check("M-d count", "|a b c", "M-2 M-d", "| c");
    check("yank pop", "|aa bb cc", "M-d C-f M-d C-y M-y", " aa| cc");
    check("yank pop twice", "|aa bb cc", "M-d C-f M-d C-y M-y M-y", " bb| cc");
    check("yank pop alone", "a|", "M-y", "a|");
    check("yank pop after move", "|aa bb", "M-d C-y C-b M-y", "a|a bb"); /* No effect: not right after C-y. */
    check("C-d", "a|bc", "C-d", "a|c");
    check("C-d end", "ab|", "C-d", "ab|");
    check("C-d ja", "|あい", "C-d", "|い");
    check("C-d count", "|abcd", "C-u 2 C-d", "|cd");
    check("delete key", "|abc", "<delete>", "|bc");
    check("C-t", "a|bc", "C-t", "ba|c");
    check("C-t end", "abc|", "C-t", "acb|");
    check("C-t start", "|abc", "C-t", "|abc");
    check("C-t eol", "ab|\nc", "C-t", "ba|\nc");
    check("C-t one char", "a|\nb", "C-t", "a|\nb");
    check("C-t ja", "あ|い", "C-t", "いあ|");
    check("M-t", "foo| bar", "M-t", "bar foo|");
    check("M-t inside", "f|oo bar", "M-t", "bar foo|");
    check("M-t last", "foo ba|r", "M-t", "foo ba|r");
    check("M-u", "|foo bar", "M-u", "FOO| bar");
    check("M-u count", "|foo bar", "M-2 M-u", "FOO BAR|");
    check("M-l", "|FOO BAR", "M-l", "foo| BAR");
    check("M-c", "|foo bar", "M-c M-c", "Foo Bar|");
    check("M-c inside", "f|oo", "M-c", "fOo|");
    check("M-c ja", "|あ foo", "M-c M-c", "あ Foo|");
    check("M-\\", "a  |  b", "M-\\", "a|b");
    check("M-SPC", "a  |  b", "M-SPC", "a |b");
    check("M-^", "foo\n  |bar", "M-^", "foo| bar");
    check("M-^ first line", "fo|o", "M-^", "fo|o");
    check("C-o", "ab|c", "C-o", "ab|\nc");
    check("C-j", "  ab|c", "C-j", "  ab\n  |c");
    check("C-u char", "|", "C-u 3 x", "xxx|");
    check("typed", "a|", "b c", "abc|");

    /* Undo. */
    check("undo", "a|bc", "C-d C-/", "a|bc");
    check("undo C-_", "a|bc", "C-d C-_", "a|bc");
    check("undo C-x u", "a|bc", "C-d C-x u", "a|bc");
    check("redo", "a|bc", "C-d C-/ C-?", "a|c");
    check("undo count", "|abc", "C-d C-d C-u 2 C-/", "|abc");
    check("undo nothing", "a|b", "C-/", "a|b");

    /* The mark. */
    check("mark", "ab|cd", "C-SPC C-b C-b", "|ab^cd");
    check("mark forward", "|abcd", "C-SPC C-f C-f", "^ab|cd");
    check("exchange", "ab|cd", "C-SPC C-f C-x C-x", "ab|c^d");
    check("mark whole", "ab|cd", "C-x h", "^abcd|");
    check("quit", "ab|cd", "C-SPC C-f C-g", "ab^c|d");
    check("mark word move", "|abcd", "C-@ C-e", "^abcd|");
    check("typing drops region", "a|bc", "C-SPC C-f x", "abx|c");
    check("edit moves mark", "ab|cd", "C-SPC C-f C-w M-<", "|ab^d");
    check("M-< pushes mark", "ab|cd", "M-<", "|ab^cd");

    /* ESC as Meta. */
    check("ESC f", "|foo bar", "ESC f", "foo| bar");
    check("ESC d", "|foo bar", "ESC d", "| bar");
    check("ESC ESC", "ab|cd", "C-SPC C-f ESC ESC", "ab^c|d");

    /* Status and prefixes. */
    check_status("C-x", "a|", "C-x", "C-x-");
    check_status("C-u", "a|", "C-u", "C-u-");
    check_status("C-u 5", "a|", "C-u 5", "C-u 5-");
    check_status("ESC", "a|", "ESC", "ESC-");
    check_status("M-g", "a|", "M-g", "M-g-");
    check_status("unbound", "a|", "C-x C-q", "C-x C-q");
    check_status("end", "ab|", "C-f", "バッファの終端");
    check_status("mark set", "ab|", "C-SPC", "マーク");
    check_status("yank empty", "ab|", "C-y", "キルリング");
    check_status("cleared", "ab|", "C-f C-b", "");
    check_status("M-x", "a|", "M-x", "未対応");

    /* Commands for the application. */
    check_command("save", "C-x C-s", EMACS_CMD_SAVE);
    check_command("save as", "C-x C-w", EMACS_CMD_SAVE_AS);
    check_command("open", "C-x C-f", EMACS_CMD_OPEN_FILE);
    check_command("close", "C-x k", EMACS_CMD_CLOSE_TAB);
    check_command("find", "C-s", EMACS_CMD_FIND_FORWARD);
    check_command("find back", "C-r", EMACS_CMD_FIND_BACKWARD);
    check_command("replace", "M-%", EMACS_CMD_REPLACE);
    check_command("comment", "M-;", EMACS_CMD_COMMENT);
    check_command("go to line", "M-g g", EMACS_CMD_GO_TO_LINE);
    check_command("go to line 2", "M-g M-g", EMACS_CMD_GO_TO_LINE);
    check_command("next tab", "C-x <right>", EMACS_CMD_NEXT_TAB);
    check_command("previous tab", "C-x <left>", EMACS_CMD_PREVIOUS_TAB);
    check_command("cancel", "C-g", EMACS_CMD_CANCEL);

    /* What is left to the editor. */
    check_taken("plain", "x", false);
    check_taken("return", "RET", false);
    check_taken("backspace", "DEL", false);
    check_taken("tab", "TAB", false);
    check_taken("C-c", "C-c", false);
    check_taken("C-z", "C-z", false);
    check_taken("C-f", "C-f", true);
    check_taken("C-x", "C-x", true);
    check_taken("M-f", "M-f", true);
    check_taken("arrow", "<left>", true);
    check_taken("unbound after prefix", "C-x C-q", true);

    /* The system clipboard. */
    check_clip("kill", "a|bc", "C-k", "bc");
    check_clip("kill chain", "a|b\nc", "C-k C-k", "b\n");
    check_clip("copy", "|abc", "C-SPC C-f M-w", "a");
    check_clip_yank("outside", "XY", "XY|");

    printf("%d of %d passed\n", total - failures, total);
    return failures ? 1 : 0;
}
