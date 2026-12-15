#ifndef REML_SHIM_H
#define REML_SHIM_H

#include <stddef.h>
#include <stdint.h>

/* The Reml compiler's lexer, reduced to what colouring needs. */

enum {
    REML_TOKEN_KEYWORD = 1,
    REML_TOKEN_STRING,   /* Including character literals. */
    REML_TOKEN_NUMBER,
    REML_TOKEN_TYPE,     /* Capitalized identifiers. */
    REML_TOKEN_COMMENT,
    /* The opening of a multi-line string that is not closed. Text added later
     * can still turn what follows into that string. */
    REML_TOKEN_UNCLOSED
};

typedef struct {
    uint32_t start, end; /* Byte offsets. */
    uint32_t kind;
} reml_token;

/* Returns tokens sorted by position, to release with reml_tokens_free. Returns
 * NULL with a zero count for no tokens, or for input that is not UTF-8. */
reml_token *reml_tokens(const char *text, size_t length, size_t *count);
void reml_tokens_free(reml_token *tokens, size_t count);

#endif
