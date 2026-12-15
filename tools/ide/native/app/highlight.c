#include "highlight.h"

#include <stdlib.h>
#include <string.h>

#ifdef IDE_REML_HIGHLIGHT
#include <reml_shim.h>

/* Lexing resumes after the last token before a change and goes only as far as
 * the lines being drawn, so typing costs about a screenful. A token boundary is
 * a safe place to resume, because comments and strings are whole tokens. */
enum { SIZE_LIMIT = 1024 * 1024, MARGIN = 4096 };

static const uint32_t initial[HIGHLIGHT_COLORS] = {0, 0xffc79bf2, 0xff9ecb7b, 0xffd9a46c, 0xff77c8d6, 0xff7f8794};

struct highlight {
    editor *ed;
    reml_token *tokens;     /* Absolute offsets, sorted. */
    size_t count, capacity;
    size_t lexed;           /* Tokens are complete up to here. */
    size_t unclosed;        /* The first unclosed multi-line string. */
    uint64_t version;
    bool current, enabled;
    uint32_t colors[HIGHLIGHT_COLORS];
};

highlight *highlight_create(editor *ed)
{
    highlight *state = calloc(1, sizeof(*state));
    if (!state) return NULL;
    *state = (highlight){.ed = ed, .enabled = true, .unclosed = SIZE_MAX};
    memcpy(state->colors, initial, sizeof(initial));
    return state;
}

void highlight_destroy(highlight *state)
{
    if (!state) return;
    free(state->tokens);
    free(state);
}

void highlight_set_enabled(highlight *state, bool enabled)
{
    if (state) state->enabled = enabled;
}

void highlight_set_colors(highlight *state, const uint32_t colors[HIGHLIGHT_COLORS])
{
    if (state) memcpy(state->colors, colors, sizeof(state->colors));
}

/* Drops what a change may have affected. */
static void refresh(highlight *state)
{
    const document *doc = editor_document(state->ed);
    if (state->current && state->version == doc->text_version) return;
    size_t from = editor_take_change(state->ed);
    if (!state->current) from = 0;
    state->version = doc->text_version;
    state->current = true;
    if (from > doc_visible_length(doc)) from = doc_visible_length(doc);
    size_t resume = doc_line_start(doc, doc_line_of(doc, from));
    /* The change may close a string opened earlier. */
    if (state->unclosed < resume) resume = state->unclosed;
    /* Only a token spanning lines, such as an open comment, ends at a line
     * start, so those are dropped too. */
    while (state->count && state->tokens[state->count - 1].end >= resume) --state->count;
    if (state->lexed >= resume) state->lexed = state->count ? state->tokens[state->count - 1].end : 0;
    if (state->unclosed >= resume) state->unclosed = SIZE_MAX;
}

static bool append(highlight *state, reml_token token)
{
    if (state->count == state->capacity) {
        const size_t capacity = state->capacity ? state->capacity * 2 : 256;
        reml_token *tokens = realloc(state->tokens, capacity * sizeof(*tokens));
        if (!tokens) return false;
        state->tokens = tokens;
        state->capacity = capacity;
    }
    state->tokens[state->count++] = token;
    return true;
}

/* Lexes whole lines until tokens are complete up to target. */
static void extend(highlight *state, size_t target)
{
    const document *doc = editor_document(state->ed);
    const size_t length = doc_visible_length(doc);
    if (target > length) target = length;
    for (size_t margin = MARGIN; state->lexed < target; margin *= 4) {
        const size_t from = state->count ? state->tokens[state->count - 1].end : 0;
        size_t to = length;
        if (target + margin < length) to = doc_line_start(doc, doc_line_of(doc, target + margin) + 1);
        char *text = malloc(to - from + 1);
        if (!text) return;
        doc_visible_copy(doc, from, to, text);
        size_t count;
        reml_token *tokens = reml_tokens(text, to - from, &count);
        free(text);
        size_t reached = from;
        bool cut = false;
        for (size_t i = 0; i < count; ++i) {
            reml_token token = tokens[i];
            token.start += (uint32_t)from;
            token.end += (uint32_t)from;
            /* A token cut off by the window is lexed again with more text. */
            if ((token.end >= to || token.kind == REML_TOKEN_UNCLOSED) && to < length) {
                cut = true;
                break;
            }
            if (!append(state, token)) break;
            if (token.kind == REML_TOKEN_UNCLOSED && state->unclosed > token.start) state->unclosed = token.start;
            reached = token.end;
        }
        reml_tokens_free(tokens, count);
        state->lexed = cut ? reached : to;
        if (to == length) {
            state->lexed = length;
            break;
        }
    }
}

/* The first token ending after an offset. */
static size_t token_after(const highlight *state, size_t offset)
{
    size_t low = 0, high = state->count;
    while (low < high) {
        const size_t middle = low + (high - low) / 2;
        if (state->tokens[middle].end <= offset) low = middle + 1;
        else high = middle;
    }
    return low;
}

bool highlight_quoted(void *context, size_t offset)
{
    highlight *state = context;
    if (!state || !state->enabled || doc_visible_length(editor_document(state->ed)) > SIZE_LIMIT) return false;
    refresh(state);
    extend(state, offset + 1);
    const size_t at = token_after(state, offset);
    if (at >= state->count || state->tokens[at].start > offset) return false;
    const uint32_t kind = state->tokens[at].kind;
    return kind == REML_TOKEN_STRING || kind == REML_TOKEN_COMMENT || kind == REML_TOKEN_UNCLOSED;
}

size_t highlight_line(void *context, size_t line_start, const char *text, size_t length,
                      dr_span *spans, size_t capacity)
{
    highlight *state = context;
    (void)text;
    if (!state || !state->enabled || doc_visible_length(editor_document(state->ed)) > SIZE_LIMIT) {
        if (state) state->current = false;
        return 0;
    }
    refresh(state);
    extend(state, line_start + length);
    size_t count = 0;
    for (size_t i = token_after(state, line_start); i < state->count && count < capacity; ++i) {
        const reml_token *token = &state->tokens[i];
        if (token->start >= line_start + length) break;
        const size_t start = token->start > line_start ? token->start - line_start : 0;
        const size_t end = token->end - line_start < length ? token->end - line_start : length;
        if (token->kind < HIGHLIGHT_COLORS) {
            spans[count++] = (dr_span){(uint32_t)start, (uint32_t)end, state->colors[token->kind]};
        }
    }
    return count;
}

#else

highlight *highlight_create(editor *ed) { (void)ed; return NULL; }
void highlight_destroy(highlight *state) { (void)state; }
void highlight_set_enabled(highlight *state, bool enabled) { (void)state; (void)enabled; }
void highlight_set_colors(highlight *state, const uint32_t colors[HIGHLIGHT_COLORS]) { (void)state; (void)colors; }

bool highlight_quoted(void *context, size_t offset)
{
    (void)context; (void)offset;
    return false;
}

size_t highlight_line(void *context, size_t line_start, const char *text, size_t length,
                      dr_span *spans, size_t capacity)
{
    (void)context; (void)line_start; (void)text; (void)length; (void)spans; (void)capacity;
    return 0;
}

#endif
