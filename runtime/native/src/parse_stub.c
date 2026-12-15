/**
 * @file parse_stub.c
 * @brief Minimal implementation of the std.parse and OpBuilder APIs.
 *
 * Phase 2-1 evaluates input for ok, fail, then, map, symbol, and run,
 * gradually replacing stubs that returned only unit or NULL.
 */

#include "../include/reml_parse.h"

#include <ctype.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

typedef enum {
    REML_PARSE_KIND_OK = 0,
    REML_PARSE_KIND_OK_VALUE = 1,
    REML_PARSE_KIND_FAIL = 2,
    REML_PARSE_KIND_SYMBOL = 3,
    REML_PARSE_KIND_THEN = 4,
    REML_PARSE_KIND_MAP = 5,
    REML_PARSE_KIND_SPACE = 6,
} reml_std_parse_kind_t;

struct reml_std_parse_error_t {
    char* message;
};

typedef struct {
    const char* text;
    int64_t length;
} reml_std_parse_slice_t;

struct reml_std_parse_parser_t {
    uint32_t refcount;
    reml_std_parse_kind_t kind;
    union {
        void* value;
        reml_std_parse_error_t* error;
        struct {
            reml_std_parse_parser_t* left;
            reml_std_parse_parser_t* right;
        } pair;
        struct {
            reml_std_parse_parser_t* inner;
            void* mapper;
        } map;
        struct {
            reml_std_parse_parser_t* space;
            reml_std_parse_slice_t symbol;
        } symbol;
    } data;
};

struct reml_std_parse_run_config_t {
    int reserved;
};

typedef struct {
    bool ok;
    int64_t cursor;
    void* value;
    reml_std_parse_error_t* diagnostics;
} reml_std_parse_eval_t;

static uint8_t g_unit_value = 0;

static char* reml_std_parse_strdup_len(const char* text, int64_t length) {
    size_t n = (length > 0) ? (size_t)length : 0u;
    char* buffer = (char*)malloc(n + 1u);
    if (buffer == NULL) {
        return NULL;
    }
    if (n > 0u && text != NULL) {
        memcpy(buffer, text, n);
    }
    buffer[n] = '\0';
    return buffer;
}

static reml_std_parse_error_t* reml_std_parse_error_new(const char* message, int64_t length) {
    reml_std_parse_error_t* error = (reml_std_parse_error_t*)malloc(sizeof(reml_std_parse_error_t));
    if (error == NULL) {
        return NULL;
    }
    error->message = reml_std_parse_strdup_len(message, length);
    if (error->message == NULL) {
        free(error);
        return NULL;
    }
    return error;
}

static reml_std_parse_error_t* reml_std_parse_error_from_string(const reml_string_t* message) {
    if (message == NULL || message->data == NULL || message->length <= 0) {
        static const char fallback[] = "parse failed";
        return reml_std_parse_error_new(fallback, (int64_t)(sizeof(fallback) - 1u));
    }
    return reml_std_parse_error_new(message->data, message->length);
}

static reml_std_parse_error_t* reml_std_parse_error_clone(const reml_std_parse_error_t* error) {
    if (error == NULL || error->message == NULL) {
        return reml_std_parse_error_from_string(NULL);
    }
    return reml_std_parse_error_new(error->message, (int64_t)strlen(error->message));
}

void reml_std_parse_error_release(reml_std_parse_error_t* err) {
    if (err == NULL) {
        return;
    }
    free(err->message);
    err->message = NULL;
    free(err);
}

static reml_std_parse_parser_t* reml_std_parse_alloc_parser(reml_std_parse_kind_t kind) {
    reml_std_parse_parser_t* parser = (reml_std_parse_parser_t*)calloc(1, sizeof(reml_std_parse_parser_t));
    if (parser == NULL) {
        return NULL;
    }
    parser->refcount = 1u;
    parser->kind = kind;
    return parser;
}

void reml_std_parse_parser_retain(reml_std_parse_parser_t* parser) {
    if (parser == NULL) {
        return;
    }
    parser->refcount += 1u;
}

void reml_std_parse_parser_release(reml_std_parse_parser_t* parser) {
    if (parser == NULL) {
        return;
    }
    if (parser->refcount > 1u) {
        parser->refcount -= 1u;
        return;
    }

    switch (parser->kind) {
        case REML_PARSE_KIND_FAIL:
            reml_std_parse_error_release(parser->data.error);
            break;
        case REML_PARSE_KIND_SYMBOL:
            reml_std_parse_parser_release(parser->data.symbol.space);
            free((char*)parser->data.symbol.symbol.text);
            break;
        case REML_PARSE_KIND_THEN:
            reml_std_parse_parser_release(parser->data.pair.left);
            reml_std_parse_parser_release(parser->data.pair.right);
            break;
        case REML_PARSE_KIND_MAP:
            reml_std_parse_parser_release(parser->data.map.inner);
            break;
        case REML_PARSE_KIND_OK:
        case REML_PARSE_KIND_OK_VALUE:
        case REML_PARSE_KIND_SPACE:
        default:
            break;
    }

    free(parser);
}

static reml_std_parse_parser_t* reml_std_parse_make_ok_internal(void* value) {
    reml_std_parse_parser_t* parser = reml_std_parse_alloc_parser(REML_PARSE_KIND_OK_VALUE);
    if (parser == NULL) {
        return NULL;
    }
    parser->data.value = value;
    return parser;
}

static reml_std_parse_eval_t reml_std_parse_eval(
    reml_std_parse_parser_t* parser,
    const char* input,
    int64_t input_len,
    int64_t cursor
) {
    reml_std_parse_eval_t out;
    out.ok = false;
    out.cursor = cursor;
    out.value = NULL;
    out.diagnostics = NULL;

    if (parser == NULL) {
        static const char null_parser_msg[] = "parser is null";
        out.diagnostics = reml_std_parse_error_new(null_parser_msg, (int64_t)(sizeof(null_parser_msg) - 1u));
        return out;
    }

    switch (parser->kind) {
        case REML_PARSE_KIND_OK:
            out.ok = true;
            out.value = &g_unit_value;
            return out;

        case REML_PARSE_KIND_OK_VALUE:
            out.ok = true;
            out.value = parser->data.value;
            return out;

        case REML_PARSE_KIND_FAIL:
            out.diagnostics = reml_std_parse_error_clone(parser->data.error);
            return out;

        case REML_PARSE_KIND_SPACE: {
            int64_t next = cursor;
            while (next < input_len) {
                unsigned char ch = (unsigned char)input[next];
                if (!isspace((int)ch)) {
                    break;
                }
                next += 1;
            }
            out.ok = true;
            out.cursor = next;
            out.value = &g_unit_value;
            return out;
        }

        case REML_PARSE_KIND_SYMBOL: {
            int64_t base = cursor;
            if (parser->data.symbol.space != NULL) {
                reml_std_parse_eval_t spaced =
                    reml_std_parse_eval(parser->data.symbol.space, input, input_len, cursor);
                if (!spaced.ok) {
                    return spaced;
                }
                base = spaced.cursor;
            }

            const reml_std_parse_slice_t symbol = parser->data.symbol.symbol;
            if (symbol.length < 0 || base + symbol.length > input_len) {
                out.diagnostics = reml_std_parse_error_from_string(NULL);
                return out;
            }

            if (symbol.length == 0 ||
                memcmp(input + base, symbol.text, (size_t)symbol.length) == 0) {
                out.ok = true;
                out.cursor = base + symbol.length;
                out.value = &g_unit_value;
                return out;
            }

            out.diagnostics = reml_std_parse_error_from_string(NULL);
            return out;
        }

        case REML_PARSE_KIND_THEN: {
            reml_std_parse_eval_t left =
                reml_std_parse_eval(parser->data.pair.left, input, input_len, cursor);
            if (!left.ok) {
                return left;
            }
            reml_std_parse_eval_t right =
                reml_std_parse_eval(parser->data.pair.right, input, input_len, left.cursor);
            if (!right.ok) {
                return right;
            }
            out.ok = true;
            out.cursor = right.cursor;
            out.value = right.value != NULL ? right.value : &g_unit_value;
            return out;
        }

        case REML_PARSE_KIND_MAP: {
            reml_std_parse_eval_t inner =
                reml_std_parse_eval(parser->data.map.inner, input, input_len, cursor);
            if (!inner.ok) {
                return inner;
            }
            out.ok = true;
            out.cursor = inner.cursor;
            out.value = inner.value;
            return out;
        }

        default:
            out.diagnostics = reml_std_parse_error_from_string(NULL);
            return out;
    }
}

/** @brief Minimal precedence builder that returns the operand when available. */
void* reml_std_parse_precedence(void* operand, void* config) {
    (void)config;
    return operand != NULL ? operand : (void*)reml_std_parse_ok();
}

/** @brief Creates a parser that always succeeds. */
reml_std_parse_parser_t* reml_std_parse_ok(void) {
    reml_std_parse_parser_t* parser = reml_std_parse_alloc_parser(REML_PARSE_KIND_OK);
    if (parser == NULL) {
        return NULL;
    }
    return parser;
}

/** @brief Creates a parser that succeeds with the given value. */
reml_std_parse_parser_t* reml_std_parse_ok_value(void* value) {
    return reml_std_parse_make_ok_internal(value != NULL ? value : &g_unit_value);
}

/** @brief Creates a whitespace parser. */
reml_std_parse_parser_t* reml_std_parse_space(void) {
    return reml_std_parse_alloc_parser(REML_PARSE_KIND_SPACE);
}

/** @brief Creates a parser that always fails. */
reml_std_parse_parser_t* reml_std_parse_fail(const reml_string_t* msg) {
    reml_std_parse_parser_t* parser = reml_std_parse_alloc_parser(REML_PARSE_KIND_FAIL);
    if (parser == NULL) {
        return NULL;
    }
    parser->data.error = reml_std_parse_error_from_string(msg);
    return parser;
}

/** @brief Creates a failing parser that retains an existing error. */
reml_std_parse_parser_t* reml_std_parse_fail_error(reml_std_parse_error_t* err) {
    reml_std_parse_parser_t* parser = reml_std_parse_alloc_parser(REML_PARSE_KIND_FAIL);
    if (parser == NULL) {
        return NULL;
    }
    parser->data.error = reml_std_parse_error_clone(err);
    return parser;
}

/** @brief Creates a map parser. Phase 2-1 stores the mapper without invoking it. */
reml_std_parse_parser_t* reml_std_parse_map(reml_std_parse_parser_t* parser, void* func) {
    reml_std_parse_parser_t* mapped = reml_std_parse_alloc_parser(REML_PARSE_KIND_MAP);
    if (mapped == NULL) {
        return NULL;
    }
    reml_std_parse_parser_retain(parser);
    mapped->data.map.inner = parser;
    mapped->data.map.mapper = func;
    return mapped;
}

/** @brief Creates an and_then parser that behaves like map in this minimal implementation. */
reml_std_parse_parser_t* reml_std_parse_and_then(reml_std_parse_parser_t* parser, void* func) {
    return reml_std_parse_map(parser, func);
}

/** @brief Creates a sequence parser. */
reml_std_parse_parser_t* reml_std_parse_then(reml_std_parse_parser_t* p, reml_std_parse_parser_t* q) {
    reml_std_parse_parser_t* parser = reml_std_parse_alloc_parser(REML_PARSE_KIND_THEN);
    if (parser == NULL) {
        return NULL;
    }
    reml_std_parse_parser_retain(p);
    reml_std_parse_parser_retain(q);
    parser->data.pair.left = p;
    parser->data.pair.right = q;
    return parser;
}

/** @brief Creates a symbol parser. */
reml_std_parse_parser_t* reml_std_parse_symbol(reml_std_parse_parser_t* space, const reml_string_t* text) {
    reml_std_parse_parser_t* parser = reml_std_parse_alloc_parser(REML_PARSE_KIND_SYMBOL);
    if (parser == NULL) {
        return NULL;
    }

    reml_std_parse_parser_retain(space);
    parser->data.symbol.space = space;

    if (text == NULL || text->data == NULL || text->length <= 0) {
        parser->data.symbol.symbol.text = reml_std_parse_strdup_len("", 0);
        parser->data.symbol.symbol.length = 0;
    } else {
        parser->data.symbol.symbol.text = reml_std_parse_strdup_len(text->data, text->length);
        parser->data.symbol.symbol.length = text->length;
    }

    return parser;
}

/** @brief Stub for skip_many that returns the input parser when available. */
reml_std_parse_parser_t* reml_std_parse_skip_many_v1(reml_std_parse_parser_t* parser) {
    return parser != NULL ? parser : reml_std_parse_ok();
}

/** @brief Returns a space parser as the minimal whitespace implementation. */
reml_std_parse_parser_t* reml_std_parse_whitespace_v1(void) {
    return reml_std_parse_space();
}

/** @brief Returns space followed by parser as the minimal lexeme implementation. */
reml_std_parse_parser_t* reml_std_parse_lexeme(reml_std_parse_parser_t* space, reml_std_parse_parser_t* parser) {
    if (space == NULL) {
        return parser != NULL ? parser : reml_std_parse_ok();
    }
    return reml_std_parse_then(space, parser != NULL ? parser : reml_std_parse_ok());
}

/** @brief Returns space followed by parser as the minimal lexeme_with implementation. */
reml_std_parse_parser_t* reml_std_parse_lexeme_with(
    reml_std_parse_parser_t* parser,
    reml_std_parse_parser_t* space
) {
    return reml_std_parse_lexeme(space, parser);
}

/** @brief Placeholder for the decimal integer parser. */
reml_std_parse_parser_t* reml_std_parse_int10_v1(void) {
    return reml_std_parse_ok();
}

/** @brief Placeholder for the integer parser that detects its base. */
reml_std_parse_parser_t* reml_std_parse_int_auto_v1(void) {
    return reml_std_parse_ok();
}

/** @brief Placeholder for the integer parser with an explicit base. */
reml_std_parse_parser_t* reml_std_parse_int_v1(int64_t radix) {
    (void)radix;
    return reml_std_parse_ok();
}

/** @brief Placeholder for the till parser. */
reml_std_parse_parser_t* reml_std_parse_till_v1(reml_std_parse_parser_t* end) {
    (void)end;
    return reml_std_parse_ok();
}

/** @brief Placeholder for the take parser. */
reml_std_parse_parser_t* reml_std_parse_take_v1(int64_t bytes) {
    (void)bytes;
    return reml_std_parse_ok();
}

/** @brief Placeholder for the take_codepoints parser. */
reml_std_parse_parser_t* reml_std_parse_take_codepoints_v1(int64_t count) {
    (void)count;
    return reml_std_parse_ok();
}

/** @brief Placeholder for the grapheme parser. */
reml_std_parse_parser_t* reml_std_parse_grapheme_v1(void) {
    return reml_std_parse_ok();
}

/** @brief Placeholder for the Unicode category parser. */
reml_std_parse_parser_t* reml_std_parse_unicode_category_v1(const reml_string_t* name) {
    (void)name;
    return reml_std_parse_ok();
}

/** @brief Placeholder for the Unicode script parser. */
reml_std_parse_parser_t* reml_std_parse_unicode_script_v1(const reml_string_t* name) {
    (void)name;
    return reml_std_parse_ok();
}

/** @brief Placeholder for the Unicode property parser. */
reml_std_parse_parser_t* reml_std_parse_unicode_property_v1(const reml_string_t* name) {
    (void)name;
    return reml_std_parse_ok();
}

/** @brief Placeholder for the beginning-of-line parser. */
reml_std_parse_parser_t* reml_std_parse_bol_v1(void) {
    return reml_std_parse_ok();
}

/** @brief Placeholder for the end-of-line parser. */
reml_std_parse_parser_t* reml_std_parse_eol_v1(void) {
    return reml_std_parse_ok();
}

/** @brief Placeholder for the indent_eq parser. */
reml_std_parse_parser_t* reml_std_parse_indent_eq_v1(int64_t column) {
    (void)column;
    return reml_std_parse_ok();
}

/** @brief Placeholder for the indent_gt parser. */
reml_std_parse_parser_t* reml_std_parse_indent_gt_v1(int64_t column) {
    (void)column;
    return reml_std_parse_ok();
}

/** @brief Placeholder for the column parser. */
reml_std_parse_parser_t* reml_std_parse_column_v1(void) {
    return reml_std_parse_ok();
}

/** @brief Placeholder for the trivia configuration parser. */
reml_std_parse_parser_t* reml_std_parse_config_trivia_v1(void* profile) {
    (void)profile;
    return reml_std_parse_ok();
}

/** @brief Placeholder for the lexeme configuration parser. */
reml_std_parse_parser_t* reml_std_parse_config_lexeme_v1(void* profile, reml_std_parse_parser_t* parser) {
    (void)profile;
    return parser != NULL ? parser : reml_std_parse_ok();
}

/** @brief Placeholder for the symbol configuration parser. */
reml_std_parse_parser_t* reml_std_parse_config_symbol_v1(void* profile, const reml_string_t* text) {
    (void)profile;
    return reml_std_parse_symbol(NULL, text);
}

/** @brief Placeholder for a numeric overflow diagnostic. */
reml_std_parse_error_t* reml_std_parse_numeric_overflow_error_v1(
    const reml_string_t* digits,
    const reml_string_t* min,
    const reml_string_t* max,
    const reml_string_t* target,
    int64_t radix,
    void* span
) {
    (void)digits;
    (void)min;
    (void)max;
    (void)target;
    (void)radix;
    (void)span;
    static const char message[] = "numeric overflow";
    return reml_std_parse_error_new(message, (int64_t)(sizeof(message) - 1u));
}

/** @brief Placeholder for a numeric parse failure diagnostic. */
reml_std_parse_error_t* reml_std_parse_numeric_parse_error_v1(
    const reml_string_t* repr,
    const reml_string_t* cause,
    void* span
) {
    (void)repr;
    (void)cause;
    (void)span;
    static const char message[] = "numeric parse error";
    return reml_std_parse_error_new(message, (int64_t)(sizeof(message) - 1u));
}

/** @brief Placeholder for the span constructor. */
void* reml_std_parse_span_new(
    int64_t start_byte,
    int64_t start_line,
    int64_t start_column,
    int64_t end_byte,
    int64_t end_line,
    int64_t end_column
) {
    (void)start_byte;
    (void)start_line;
    (void)start_column;
    (void)end_byte;
    (void)end_line;
    (void)end_column;
    return &g_unit_value;
}

/**
 * @brief Evaluates the parser and returns the result.
 *
 * - On success, `value != NULL`.
 * - On failure, `value == NULL` and `diagnostics` holds the first error.
 */
reml_std_parse_result_t reml_std_parse_run(
    reml_std_parse_parser_t* parser,
    const reml_string_t* input,
    const reml_std_parse_run_config_t* config
) {
    (void)config;

    reml_std_parse_result_t result;
    result.value = NULL;
    result.diagnostics = NULL;

    const char* text = "";
    int64_t length = 0;
    if (input != NULL && input->data != NULL && input->length > 0) {
        text = input->data;
        length = input->length;
    }

    reml_std_parse_eval_t eval = reml_std_parse_eval(parser, text, length, 0);
    if (!eval.ok) {
        result.value = NULL;
        result.diagnostics = eval.diagnostics;
        return result;
    }

    result.value = eval.value != NULL ? eval.value : &g_unit_value;
    result.diagnostics = NULL;
    return result;
}

/** @brief Returns the default run configuration. */
const reml_std_parse_run_config_t* reml_std_parse_run_config_default(void) {
    static const reml_std_parse_run_config_t config = {0};
    return &config;
}

/** @brief Returns the first diagnostic message. */
reml_string_t reml_std_parse_diagnostics_first_message(reml_std_parse_result_t result) {
    reml_string_t out;
    out.data = NULL;
    out.length = 0;

    reml_std_parse_error_t* error = (reml_std_parse_error_t*)result.diagnostics;
    if (error == NULL || error->message == NULL) {
        return out;
    }

    out.data = error->message;
    out.length = (int64_t)strlen(error->message);
    return out;
}

/** @brief Placeholder for the precedence level API. */
void* reml_std_parse_precedence_level(void* builder, void* level_fn) {
    (void)level_fn;
    return builder != NULL ? builder : (void*)reml_std_parse_ok();
}

/** @brief Placeholder for the precedence build API. */
void* reml_std_parse_precedence_build(void* builder) {
    return builder != NULL ? builder : (void*)reml_std_parse_ok();
}

/** @brief Placeholder for constructing an OpBuilder. */
void* reml_std_parse_opbuilder_new(void) {
    return (void*)reml_std_parse_ok();
}

/** @brief Placeholder for the OpBuilder level API. */
void* reml_std_parse_opbuilder_level(void* builder, int64_t priority, void* fixity, void* tokens) {
    (void)priority;
    (void)fixity;
    (void)tokens;
    return builder != NULL ? builder : (void*)reml_std_parse_ok();
}

/** @brief Placeholder for the OpBuilder build API. */
void* reml_std_parse_opbuilder_build(void* builder, void* atom) {
    (void)atom;
    return builder != NULL ? builder : (void*)reml_std_parse_ok();
}

/** @brief Retains the C-only placeholder OpBuilder snapshot owner. */
void reml_std_parse_opbuilder_retain(void* builder) {
    (void)builder;
}

/** @brief Releases the C-only placeholder OpBuilder snapshot owner. */
void reml_std_parse_opbuilder_release(void* builder) {
    (void)builder;
}
