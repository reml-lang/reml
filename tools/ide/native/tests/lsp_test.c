/* Talks to the real language server given as the argument. */
#ifdef _WIN32
#include "platform_win32.h"
#include <windows.h>
/* One step of the loop the application runs: due timers, then a short wait. */
#define libcocoa_run_loop_step(seconds) (platform_run_due(), Sleep((DWORD)((seconds) * 1000)))
#else
#include <libcocoa/native.h>
#include <unistd.h>
#endif

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "lsp.h"

#define CHECK(expression) do { \
    if (!(expression)) { \
        fprintf(stderr, "line %d: %s\n", __LINE__, #expression); \
        exit(EXIT_FAILURE); \
    } \
} while (0)

typedef struct {
    int reports, answers, stops, places, formats, hovers;
    size_t problems, items, extras;
    bool found, answered;
    lsp_range place;
    char *text;            /* The latest text given to the server, formatted. */
    char *formatted;
    size_t edits;
} record;

static void diagnostics(void *context, const lsp_diagnostic *list, size_t count)
{
    record *seen = context;
    ++seen->reports;
    seen->problems = count;
    if (count) CHECK(list[0].message && list[0].severity == 1 && list[0].range.start.line == 1);
}

static void completion(void *context, const lsp_item *items, size_t count)
{
    record *seen = context;
    ++seen->answers;
    seen->items = count;
    for (size_t i = 0; i < count; ++i) seen->extras += items[i].extra_count;
}

static void hover(void *context, const char *text)
{
    record *seen = context;
    CHECK(text && strstr(text, "自動伝播") && strstr(text, "Result") && strstr(text, "number"));
    ++seen->hovers;
}

static void definition(void *context, const lsp_range *where)
{
    record *seen = context;
    ++seen->places;
    seen->found = where != NULL;
    if (where) seen->place = *where;
}

static void formatting(void *context, const lsp_edit *edits, size_t count, bool answered)
{
    record *seen = context;
    ++seen->formats;
    seen->answered = answered;
    seen->edits = count;
    free(seen->formatted);
    size_t length;
    seen->formatted = seen->text ? lsp_apply_edits(seen->text, strlen(seen->text), edits, count, &length) : NULL;
}

static void stopped(void *context, const char *reason)
{
    (void)reason;
    ++((record *)context)->stops;
}

static void wait_for(const int *value, int wanted)
{
    for (int i = 0; i < 2000 && *value < wanted; ++i) libcocoa_run_loop_step(0.01);
    CHECK(*value >= wanted);
}

/* The helpers, which need no server. */
static void helpers(void)
{
    size_t length, start, end;
    const lsp_edit edits[] = {{{{1, 0}, {1, 2}}, "B"}, {{{0, 0}, {0, 0}}, "<"}, {{{0, 0}, {0, 0}}, ">"},
                              {{{9, 0}, {9, 0}}, "!"}};
    char *out = lsp_apply_edits("a😀\nbb\n", 9, edits, 4, &length);
    CHECK(out && !strcmp(out, "<>a😀\nB\n!") && length == strlen(out));
    free(out);
    const lsp_edit overlapping[] = {{{{0, 0}, {0, 2}}, ""}, {{{0, 1}, {0, 3}}, ""}};
    CHECK(!lsp_apply_edits("abcd", 4, overlapping, 2, &length));

    const char text[] = "あ f_1(x)";
    CHECK(lsp_name_at(text, strlen(text), 5, &start, &end) && start == 4 && end == 7);
    CHECK(lsp_name_at(text, strlen(text), 7, &start, &end) && start == 4 && end == 7);
    CHECK(lsp_name_at(text, strlen(text), 0, &start, &end) && start == 0 && end == 3);
    CHECK(!lsp_name_at(text, strlen(text), 99, &start, &end));
    const char japanese[] = "let 名前_1 = (面積、x)";   /* Words, but not the punctuation. */
    CHECK(lsp_name_at(japanese, strlen(japanese), 7, &start, &end) &&
          start == 4 && end == 4 + strlen("名前_1"));
    const size_t area = (size_t)(strstr(japanese, "面積") - japanese);
    CHECK(lsp_name_at(japanese, strlen(japanese), area + 1, &start, &end) && start == area && end == area + 6);
    CHECK(lsp_name_at(japanese, strlen(japanese), area + 6, &start, &end) && start == area && end == area + 6);
    CHECK(!lsp_name_at(japanese, strlen(japanese), area + 9, &start, &end) || start == area + 9);

    const char line[] = "あ ab = abc + ab";
    CHECK(lsp_find_name(line, strlen(line), "ab", 2, 16) == 4);       /* Past the end: the first. */
    CHECK(lsp_find_name(line, strlen(line), "ab", 2, 11) == 4);       /* Not at a name: the first. */
    CHECK(lsp_find_name(line, strlen(line), "ab", 2, 13) == 15);      /* UTF-16 units. */
    CHECK(lsp_find_name(japanese, strlen(japanese), "面積", 6, 12) == area);
    CHECK(lsp_find_name(line, strlen(line), "zz", 2, 0) == SIZE_MAX);
}

int main(int argc, char **argv)
{
    helpers();
#ifdef _WIN32
    if (argc < 2 || GetFileAttributesA(argv[1]) == INVALID_FILE_ATTRIBUTES) return 77; /* Skipped. */
    const char *const folder = "C:/", *const document = "C:/Users/日本 語/x.reml";
#else
    if (argc < 2 || access(argv[1], X_OK)) return 77; /* Skipped. */
    const char *const folder = "/tmp", *const document = "/tmp/日本 語/x.reml";
#endif
    record seen = {0};
    const lsp_callbacks callbacks = {.diagnostics = diagnostics, .completion = completion,
        .definition = definition, .hover = hover, .formatting = formatting, .stopped = stopped, .context = &seen};
    const char *const command[] = {argv[1], "--lsp", "--stdio", NULL};
    lsp *client = lsp_start(command, folder, &callbacks, NULL);
    CHECK(client && lsp_alive(client));

    const char broken[] = "fn main() {\n  let = 1\n}\n";
    lsp_open(client, document, broken, sizeof(broken) - 1);
    wait_for(&seen.reports, 1);
    CHECK(seen.problems > 0);

    /* Only the latest of several quick changes needs to be reported. */
    const char fixed[] = "fn main() {\n  gr\n}\n";
    lsp_change(client, broken, sizeof(broken) - 1);
    lsp_change(client, broken, sizeof(broken) - 1);
    lsp_change(client, fixed, sizeof(fixed) - 1);
    lsp_complete(client, (lsp_position){1, 4});
    wait_for(&seen.answers, 1);
    CHECK(seen.items > 0 && seen.extras > 0);
    for (int i = 0; i < 2000 && seen.problems; ++i) libcocoa_run_loop_step(0.01);
    CHECK(!seen.problems);

    /* A large document goes out in pieces without blocking. */
    static char large[600 * 1024];
    size_t length = 0;
    for (int i = 0; length + 64 < sizeof(large); ++i) {
        length += (size_t)snprintf(large + length, sizeof(large) - length, "// %d 長いコメントの行\n", i);
    }
    const int before = seen.reports;
    lsp_change(client, large, length);
    wait_for(&seen.reports, before + 1);
    CHECK(!seen.problems && !seen.stops);

    /* A definition: the name is looked for on the line the server gives. */
    const char named[] = "/* あ😀 */ fn area() -> Int = 1\nfn main() -> Int {\n  area()\n}\n";
    lsp_change(client, named, sizeof(named) - 1);
    lsp_define(client, (lsp_position){2, 4});
    wait_for(&seen.places, 1);
    CHECK(seen.found && seen.place.start.line == 0);
    const size_t line = strcspn(named, "\n");
    CHECK(lsp_find_name(named, line, "area", 4, seen.place.start.character) ==
          (size_t)(strstr(named, "area") - named));
    lsp_define(client, (lsp_position){1, 0});
    wait_for(&seen.places, 2);
    CHECK(!seen.found);

    /* A Japanese name, after wide characters: columns are UTF-16 units. */
    const char clean[] = "fn 面積(x: Int) -> Int = x\nfn main() -> Int {\n  let 余白 = 2\n  余白 + 面積(1)\n}\n";
    lsp_change(client, clean, sizeof(clean) - 1);
    lsp_define(client, (lsp_position){3, 3});
    wait_for(&seen.places, 3);
    CHECK(seen.found && seen.place.start.line == 2);
    lsp_define(client, (lsp_position){3, 8});
    wait_for(&seen.places, 4);
    CHECK(seen.found && seen.place.start.line == 0);

    /* Formatting follows the latest text, not an answer kept from before. */
    for (int round = 0; round < 2; ++round) {
        static char loose[] = "fn main()->Int{\n  let   y=1   \n  y\n}\n";
        static char again[] = "fn  other( )->Int{\n  2\n}\n";
        seen.text = round ? again : loose;
        lsp_change(client, seen.text, strlen(seen.text));
        lsp_format(client, 4);
        wait_for(&seen.formats, round + 1);
        CHECK(seen.answered && seen.edits && seen.formatted);
        CHECK(!strcmp(seen.formatted, round ? "fn other() -> Int {\n  2\n}\n"
                                            : "fn main() -> Int {\n  let y = 1\n  y\n}\n"));
    }
    free(seen.formatted);

    const char flow[] = "fn read() -> Result<int, int> = Ok(42)\n"
        "fn number() -> Result<int, int> = Ok(try {\n  let n = read()\n  n\n})\n";
    lsp_change(client, flow, sizeof(flow) - 1);
    lsp_hover(client, (lsp_position){2, 10});
    wait_for(&seen.hovers, 1);
    lsp_close_document(client);
    lsp_destroy(client);

#ifdef _WIN32
    const char *const exits[] = {"cmd.exe", "/d", "/c", "exit 0", NULL};
#else
    const char *const exits[] = {"/usr/bin/true", NULL};
#endif
    client = lsp_start(exits, folder, &callbacks, NULL);
    CHECK(client);
    wait_for(&seen.stops, 1);
    CHECK(!lsp_alive(client));
    lsp_destroy(client);
    return EXIT_SUCCESS;
}
