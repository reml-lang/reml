#ifndef REML_PARSE_H
#define REML_PARSE_H

/**
 * @file reml_parse.h
 * @brief MVP C ABI for `std.parse`.
 *
 * Provides the minimal ABI for the backend to call parser combinators.
 * This header includes reml_runtime.h. Keep the dependency in that direction
 * to avoid an include cycle.
 *
 * Phase 2-1 provides a minimal implementation in `parse_stub.c`.
 * The `ok`, `fail`, `then`, `map`, `symbol`, and `run` entries evaluate input.
 * Remaining APIs are planned for later phases.
 */

#include "reml_runtime.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef struct reml_std_parse_parser_t reml_std_parse_parser_t;
typedef struct reml_std_parse_run_config_t reml_std_parse_run_config_t;
typedef struct reml_std_parse_error_t reml_std_parse_error_t;

/**
 * @brief Minimal result structure returned by `reml_std_parse_run`.
 *
 * A NULL `value` represents failure (None). A non-null value represents success (Some).
 * `diagnostics` is an implementation-specific opaque handle.
 */
typedef struct {
    void* value;       /**< NULL = None, non-NULL = Some(value) */
    void* diagnostics; /**< Opaque diagnostics. */
} reml_std_parse_result_t;

/**
 * @brief Returns the default parser execution configuration.
 *
 * @return Pointer to the read-only default configuration.
 */
const reml_std_parse_run_config_t* reml_std_parse_run_config_default(void);

/**
 * @brief Retains one reference to the parser handle.
 *
 * @param[in] parser Parser handle. Behavior for NULL depends on the implementation.
 */
void reml_std_parse_parser_retain(reml_std_parse_parser_t* parser);

/**
 * @brief Releases one reference to the parser handle.
 *
 * @param[in] parser Parser handle. Behavior for NULL depends on the implementation.
 */
void reml_std_parse_parser_release(reml_std_parse_parser_t* parser);

/** @brief Creates a parser that always succeeds. */
reml_std_parse_parser_t* reml_std_parse_ok(void);
/** @brief Creates a parser that always succeeds with the given value. */
reml_std_parse_parser_t* reml_std_parse_ok_value(void* value);
/** @brief Creates a parser for whitespace. */
reml_std_parse_parser_t* reml_std_parse_space(void);
/** @brief Creates a parser that fails with the given message. */
reml_std_parse_parser_t* reml_std_parse_fail(const reml_string_t* msg);
/** @brief Creates a parser that fails with an existing error. */
reml_std_parse_parser_t* reml_std_parse_fail_error(reml_std_parse_error_t* err);
/** @brief Releases a parse error object. */
void reml_std_parse_error_release(reml_std_parse_error_t* err);
/** @brief Creates a parser that checks for the end of input. */
reml_std_parse_parser_t* reml_std_parse_eof(void);
/** @brief Creates a parser with a rule name. */
reml_std_parse_parser_t* reml_std_parse_rule(const reml_string_t* name, reml_std_parse_parser_t* p);
/** @brief Creates a parser with a diagnostic label. */
reml_std_parse_parser_t* reml_std_parse_label(const reml_string_t* name, reml_std_parse_parser_t* p);

/** @brief Creates a sequence parser that applies `q` after `p`. */
reml_std_parse_parser_t* reml_std_parse_then(reml_std_parse_parser_t* p, reml_std_parse_parser_t* q);
/** @brief Creates a parser that applies a mapper after `p` succeeds. */
reml_std_parse_parser_t* reml_std_parse_and_then(reml_std_parse_parser_t* p, void* mapper);
/** @brief Creates a parser that runs both parsers and keeps the left result. */
reml_std_parse_parser_t* reml_std_parse_skip_l(reml_std_parse_parser_t* p, reml_std_parse_parser_t* q);
/** @brief Creates a parser that discards the left result and returns the right result. */
reml_std_parse_parser_t* reml_std_parse_skip_r(reml_std_parse_parser_t* p, reml_std_parse_parser_t* q);
/** @brief Creates a parser that tries alternatives. */
reml_std_parse_parser_t* reml_std_parse_or(reml_std_parse_parser_t* p, reml_std_parse_parser_t* q);
/** @brief Creates a cut parser that stops backtracking. */
reml_std_parse_parser_t* reml_std_parse_cut(reml_std_parse_parser_t* p);
/** @brief Creates a parser that inserts a cut at the current position. */
reml_std_parse_parser_t* reml_std_parse_cut_here(void);
/** @brief Creates a parser that can backtrack over input consumed by `p`. */
reml_std_parse_parser_t* reml_std_parse_attempt(reml_std_parse_parser_t* p);
/** @brief Creates a parser with trace information. */
reml_std_parse_parser_t* reml_std_parse_trace(reml_std_parse_parser_t* p);
/** @brief Creates a parser that matches zero or one occurrence. */
reml_std_parse_parser_t* reml_std_parse_opt(reml_std_parse_parser_t* p);
/** @brief Creates a parser that matches zero or more occurrences. */
reml_std_parse_parser_t* reml_std_parse_many(reml_std_parse_parser_t* p);
/** @brief Creates a parser that matches one or more occurrences. */
reml_std_parse_parser_t* reml_std_parse_many1(reml_std_parse_parser_t* p);
/**
 * @brief Creates a parser with bounded repetition.
 *
 * @param[in] p Parser to repeat.
 * @param[in] min Minimum count.
 * @param[in] max Maximum count. A negative value means no maximum.
 * @return Newly created parser.
 */
reml_std_parse_parser_t* reml_std_parse_repeat(reml_std_parse_parser_t* p, int64_t min, int64_t max);
/** @brief Creates a parser for zero or more separated items. */
reml_std_parse_parser_t* reml_std_parse_sep_by(reml_std_parse_parser_t* p, reml_std_parse_parser_t* sep);
/** @brief Creates a parser for one or more separated items. */
reml_std_parse_parser_t* reml_std_parse_sep_by1(reml_std_parse_parser_t* p, reml_std_parse_parser_t* sep);
/** @brief Creates a parser that repeats `p` until `end` matches. */
reml_std_parse_parser_t* reml_std_parse_many_till(reml_std_parse_parser_t* p, reml_std_parse_parser_t* end);
/** @brief Creates a parser that recognizes `open p close`. */
reml_std_parse_parser_t* reml_std_parse_between(
    reml_std_parse_parser_t* open,
    reml_std_parse_parser_t* p,
    reml_std_parse_parser_t* close
);
/** @brief Creates a parser that runs a preceding parser before the target parser. */
reml_std_parse_parser_t* reml_std_parse_preceded(reml_std_parse_parser_t* pre, reml_std_parse_parser_t* p);
/** @brief Creates a parser that requires a terminator after the target parser. */
reml_std_parse_parser_t* reml_std_parse_terminated(reml_std_parse_parser_t* p, reml_std_parse_parser_t* post);
/** @brief Creates a delimited parser that returns the middle result of `a b c`. */
reml_std_parse_parser_t* reml_std_parse_delimited(
    reml_std_parse_parser_t* a,
    reml_std_parse_parser_t* b,
    reml_std_parse_parser_t* c
);
/** @brief Creates a recovery parser that synchronizes using `until`. */
reml_std_parse_parser_t* reml_std_parse_recover(reml_std_parse_parser_t* p, reml_std_parse_parser_t* until);
/** @brief Creates a recovery parser that supplies a default value. */
reml_std_parse_parser_t* reml_std_parse_recover_with_default(
    reml_std_parse_parser_t* p,
    reml_std_parse_parser_t* until
);
/** @brief Creates a recovery parser that skips to `until` and resumes parsing. */
reml_std_parse_parser_t* reml_std_parse_recover_until(reml_std_parse_parser_t* p, reml_std_parse_parser_t* until);
/** @brief Creates a recovery parser that inserts a token. */
reml_std_parse_parser_t* reml_std_parse_recover_with_insert(
    reml_std_parse_parser_t* p,
    reml_std_parse_parser_t* until,
    const reml_string_t* token
);
/** @brief Creates a recovery parser with additional context. */
reml_std_parse_parser_t* reml_std_parse_recover_with_context(
    reml_std_parse_parser_t* p,
    reml_std_parse_parser_t* until,
    const reml_string_t* message
);
/** @brief Creates a parser that recovers from a missing token. */
reml_std_parse_parser_t* reml_std_parse_recover_missing(
    reml_std_parse_parser_t* p,
    reml_std_parse_parser_t* until,
    const reml_string_t* token
);
/** @brief Creates a parser that synchronizes to `until` in panic mode. */
reml_std_parse_parser_t* reml_std_parse_panic_until(reml_std_parse_parser_t* p, reml_std_parse_parser_t* until);
/** @brief Creates a panic-mode recovery parser that uses block boundaries. */
reml_std_parse_parser_t* reml_std_parse_panic_block(
    reml_std_parse_parser_t* p,
    reml_std_parse_parser_t* open,
    reml_std_parse_parser_t* close
);
/** @brief Creates a lookahead parser that consumes no input. */
reml_std_parse_parser_t* reml_std_parse_lookahead(reml_std_parse_parser_t* p);
/** @brief Creates a negative lookahead parser. */
reml_std_parse_parser_t* reml_std_parse_not_followed_by(reml_std_parse_parser_t* p);
/** @brief Creates a left-associative chain parser. */
reml_std_parse_parser_t* reml_std_parse_chainl1(reml_std_parse_parser_t* term, reml_std_parse_parser_t* op);
/** @brief Creates a right-associative chain parser. */
reml_std_parse_parser_t* reml_std_parse_chainr1(reml_std_parse_parser_t* term, reml_std_parse_parser_t* op);
/** @brief Creates a parser that returns the current position. */
reml_std_parse_parser_t* reml_std_parse_position(void);
/** @brief Creates a parser that attaches a source span. */
reml_std_parse_parser_t* reml_std_parse_spanned(reml_std_parse_parser_t* p);
/** @brief Creates a lexeme parser that uses `space`. */
reml_std_parse_parser_t* reml_std_parse_lexeme(reml_std_parse_parser_t* space, reml_std_parse_parser_t* p);
/** @brief Creates a parser that allows leading and trailing whitespace. */
reml_std_parse_parser_t* reml_std_parse_padded(reml_std_parse_parser_t* p, reml_std_parse_parser_t* space);
/** @brief Creates a parser that applies a synchronization point parser. */
reml_std_parse_parser_t* reml_std_parse_sync_to(reml_std_parse_parser_t* sync);
/** @brief Creates a parser that applies a map function. */
reml_std_parse_parser_t* reml_std_parse_map(reml_std_parse_parser_t* p, void* mapper);
/** @brief Creates a parser with a default `space` parser bound to it. */
reml_std_parse_parser_t* reml_std_parse_with_space(reml_std_parse_parser_t* p, reml_std_parse_parser_t* space);
/** @brief Returns the internal ID assigned to a space parser. */
int64_t reml_std_parse_space_id(reml_std_parse_parser_t* p);
/** @brief Creates a choice parser from an array of parsers. */
reml_std_parse_parser_t* reml_std_parse_choice(reml_array_t* parsers);
/** @brief Creates a choice parser by borrowing an array of Reml-managed parser boxes. */
reml_std_parse_parser_t* reml_std_parse_choice_from_array_v1(reml_array_t* parsers);

/** @brief Creates a symbol parser that reads the given string. */
reml_std_parse_parser_t* reml_std_parse_symbol(reml_std_parse_parser_t* space, const reml_string_t* text);
/** @brief Creates a keyword parser that checks keyword boundaries. */
reml_std_parse_parser_t* reml_std_parse_keyword(reml_std_parse_parser_t* space, const reml_string_t* text);

/** @brief Creates a lexer parser that tests one character with a predicate. */
reml_std_parse_parser_t* reml_std_parse_satisfy_v1(void* pred);
reml_std_parse_parser_t* reml_std_parse_satisfy_v1(void* pred);
/** @brief Creates a lexer parser that checks a Unicode General Category. */
reml_std_parse_parser_t* reml_std_parse_unicode_category_v1(const reml_string_t* name);
reml_std_parse_parser_t* reml_std_parse_unicode_category_v1(const reml_string_t* name);
/** @brief Creates a lexer parser that checks a Unicode Script. */
reml_std_parse_parser_t* reml_std_parse_unicode_script_v1(const reml_string_t* name);
reml_std_parse_parser_t* reml_std_parse_unicode_script_v1(const reml_string_t* name);
/** @brief Creates a lexer parser that checks a Unicode property. */
reml_std_parse_parser_t* reml_std_parse_unicode_property_v1(const reml_string_t* name);
reml_std_parse_parser_t* reml_std_parse_unicode_property_v1(const reml_string_t* name);
/** @brief Creates a lexer parser for a fixed string. */
reml_std_parse_parser_t* reml_std_parse_string_v1(const reml_string_t* text);
reml_std_parse_parser_t* reml_std_parse_string_v1(const reml_string_t* text);
/** @brief Creates a lexer parser for one character from a given set. */
reml_std_parse_parser_t* reml_std_parse_one_of_v1(const reml_string_t* chars);
reml_std_parse_parser_t* reml_std_parse_one_of_v1(const reml_string_t* chars);
/** @brief Creates a lexer parser for one character outside a given set. */
reml_std_parse_parser_t* reml_std_parse_none_of_v1(const reml_string_t* chars);
reml_std_parse_parser_t* reml_std_parse_none_of_v1(const reml_string_t* chars);
/** @brief Creates a lexer parser for zero or more characters satisfying a predicate. */
reml_std_parse_parser_t* reml_std_parse_take_while_v1(void* pred);
reml_std_parse_parser_t* reml_std_parse_take_v1_while(void* pred);
reml_std_parse_parser_t* reml_std_parse_take_while_v1(void* pred);
/** @brief Creates a lexer parser for one or more characters satisfying a predicate. */
reml_std_parse_parser_t* reml_std_parse_take_while1_v1(void* pred);
reml_std_parse_parser_t* reml_std_parse_take_while1_v1(void* pred);
/** @brief Creates a lexer parser that reads up to `end`. */
reml_std_parse_parser_t* reml_std_parse_till_v1(reml_std_parse_parser_t* end);
reml_std_parse_parser_t* reml_std_parse_till_v1(reml_std_parse_parser_t* end);
/** @brief Creates a lexer parser that reads a fixed number of bytes. */
reml_std_parse_parser_t* reml_std_parse_take_v1(int64_t bytes);
/** @brief Creates a lexer parser that reads a fixed number of code points. */
reml_std_parse_parser_t* reml_std_parse_take_codepoints_v1(int64_t count);
reml_std_parse_parser_t* reml_std_parse_take_codepoints_v1(int64_t count);
/** @brief Creates a lexer parser that reads one grapheme. */
reml_std_parse_parser_t* reml_std_parse_grapheme_v1(void);
reml_std_parse_parser_t* reml_std_parse_grapheme_v1(void);
/** @brief Creates a lexer parser that reads a line ending. */
reml_std_parse_parser_t* reml_std_parse_line_ending_v1(void);
reml_std_parse_parser_t* reml_std_parse_line_ending_v1(void);
/** @brief Creates a lexer parser that checks the start of a line. */
reml_std_parse_parser_t* reml_std_parse_bol_v1(void);
reml_std_parse_parser_t* reml_std_parse_bol_v1(void);
/** @brief Creates a lexer parser that checks the end of a line. */
reml_std_parse_parser_t* reml_std_parse_eol_v1(void);
reml_std_parse_parser_t* reml_std_parse_eol_v1(void);
/** @brief Creates a parser that checks whether the current indentation equals column. */
reml_std_parse_parser_t* reml_std_parse_indent_eq_v1(int64_t column);
reml_std_parse_parser_t* reml_std_parse_indent_eq_v1(int64_t column);
/** @brief Creates a parser that checks whether the current indentation exceeds column. */
reml_std_parse_parser_t* reml_std_parse_indent_gt_v1(int64_t column);
reml_std_parse_parser_t* reml_std_parse_indent_gt_v1(int64_t column);
/** @brief Creates a lexer parser that returns the current column. */
reml_std_parse_parser_t* reml_std_parse_column_v1(void);
reml_std_parse_parser_t* reml_std_parse_column_v1(void);
/** @brief Creates a lexer parser that observes the next token without consuming it. */
reml_std_parse_parser_t* reml_std_parse_peek_v1(void);
reml_std_parse_parser_t* reml_std_parse_peek_v1(void);
/** @brief Creates a lexer parser for whitespace, line endings, and comments. */
reml_std_parse_parser_t* reml_std_parse_whitespace_v1(void);
reml_std_parse_parser_t* reml_std_parse_whitespace_v1(void);
/** @brief Creates a parser for zero or more horizontal or vertical whitespace characters. */
reml_std_parse_parser_t* reml_std_parse_spaces0_v1(void);
reml_std_parse_parser_t* reml_std_parse_spaces0_v1(void);
/** @brief Creates a parser for zero or more horizontal whitespace characters. */
reml_std_parse_parser_t* reml_std_parse_hspace0_v1(void);
reml_std_parse_parser_t* reml_std_parse_hspace0_v1(void);
/** @brief Creates a parser for one or more horizontal whitespace characters. */
reml_std_parse_parser_t* reml_std_parse_hspace1_v1(void);
reml_std_parse_parser_t* reml_std_parse_hspace1_v1(void);
/** @brief Creates a parser for zero or more vertical whitespace characters. */
reml_std_parse_parser_t* reml_std_parse_vspace0_v1(void);
reml_std_parse_parser_t* reml_std_parse_vspace0_v1(void);
/** @brief Creates a parser for line comments. */
reml_std_parse_parser_t* reml_std_parse_comment_line_v1(const reml_string_t* prefix);
reml_std_parse_parser_t* reml_std_parse_comment_line_v1(const reml_string_t* prefix);
/** @brief Creates a parser for block comments. */
reml_std_parse_parser_t* reml_std_parse_comment_block_v1(
    const reml_string_t* start,
    const reml_string_t* end,
    bool nested
);
reml_std_parse_parser_t* reml_std_parse_comment_block_v1(
    const reml_string_t* start,
    const reml_string_t* end,
    bool nested
);
/** @brief Creates a parser based on a trivia profile. */
reml_std_parse_parser_t* reml_std_parse_config_trivia_v1(void* profile);
reml_std_parse_parser_t* reml_std_parse_config_trivia_v1(void* profile);
/** @brief Creates a lexeme parser using the supplied configuration. */
reml_std_parse_parser_t* reml_std_parse_config_lexeme_v1(
    void* profile,
    reml_std_parse_parser_t* parser
);
reml_std_parse_parser_t* reml_std_parse_config_lexeme_v1(
    void* profile,
    reml_std_parse_parser_t* parser
);
/** @brief Creates a symbol parser using the supplied configuration. */
reml_std_parse_parser_t* reml_std_parse_config_symbol_v1(
    void* profile,
    const reml_string_t* text
);
reml_std_parse_parser_t* reml_std_parse_config_symbol_v1(
    void* profile,
    const reml_string_t* text
);
/** @brief Creates a lexer parser that repeatedly applies `p` and discards its results. */
reml_std_parse_parser_t* reml_std_parse_skip_many_v1(reml_std_parse_parser_t* p);
reml_std_parse_parser_t* reml_std_parse_skip_many_v1(reml_std_parse_parser_t* p);
/** @brief Creates a parser that applies whitespace parsers around `p` and returns its result. */
reml_std_parse_parser_t* reml_std_parse_trim_v1(reml_std_parse_parser_t* space, reml_std_parse_parser_t* p);
reml_std_parse_parser_t* reml_std_parse_trim_v1(reml_std_parse_parser_t* space, reml_std_parse_parser_t* p);
reml_std_parse_parser_t* reml_std_parse_trim_with_v1(reml_std_parse_parser_t* p, reml_std_parse_parser_t* space);
/** @brief Creates a parser that applies a space parser after a token parser. */
reml_std_parse_parser_t* reml_std_parse_token_v1(reml_std_parse_parser_t* p, reml_std_parse_parser_t* space);
reml_std_parse_parser_t* reml_std_parse_token_v1(reml_std_parse_parser_t* p, reml_std_parse_parser_t* space);
/** @brief Creates a lexer parser for identifiers. */
reml_std_parse_parser_t* reml_std_parse_identifier_v1(void);
reml_std_parse_parser_t* reml_std_parse_identifier_v1(void);

/**
 * @brief Creates a diagnostic object for numeric overflow.
 *
 * @param[in] digits Input digit string.
 * @param[in] min Lower bound as a string.
 * @param[in] max Upper bound as a string.
 * @param[in] target Target type name.
 * @param[in] radix Number base.
 * @param[in] span Opaque error span.
 * @return Newly created parse error.
 */
reml_std_parse_error_t* reml_std_parse_numeric_overflow_error_v1(
    const reml_string_t* digits,
    const reml_string_t* min,
    const reml_string_t* max,
    const reml_string_t* target,
    int64_t radix,
    void* span
);
reml_std_parse_error_t* reml_std_parse_numeric_overflow_error_v1(
    const reml_string_t* digits,
    const reml_string_t* min,
    const reml_string_t* max,
    const reml_string_t* target,
    int64_t radix,
    void* span
);

/**
 * @brief Creates a diagnostic object for a numeric parse failure.
 *
 * @param[in] repr Original representation.
 * @param[in] cause Reason for the failure.
 * @param[in] span Opaque error span.
 * @return Newly created parse error.
 */
reml_std_parse_error_t* reml_std_parse_numeric_parse_error_v1(
    const reml_string_t* repr,
    const reml_string_t* cause,
    void* span
);
reml_std_parse_error_t* reml_std_parse_numeric_parse_error_v1(
    const reml_string_t* repr,
    const reml_string_t* cause,
    void* span
);

/**
 * @brief Creates a span object representing a range of input.
 *
 * @return Newly created opaque span object.
 */
void* reml_std_parse_span_new(
    int64_t start_byte,
    int64_t start_line,
    int64_t start_column,
    int64_t end_byte,
    int64_t end_line,
    int64_t end_column
);
/** @brief Creates a lexer parser for decimal integers. */
reml_std_parse_parser_t* reml_std_parse_int10_v1(void);
reml_std_parse_parser_t* reml_std_parse_int_v110(void);
reml_std_parse_parser_t* reml_std_parse_int10_v1(void);
/** @brief Creates a lexer parser that infers the integer base from its prefix. */
reml_std_parse_parser_t* reml_std_parse_int_auto_v1(void);
reml_std_parse_parser_t* reml_std_parse_int_auto_v1(void);
/** @brief Creates a lexer parser for integers in the given base. */
reml_std_parse_parser_t* reml_std_parse_int_v1(int64_t radix);
/** @brief Creates a lexer parser for floating-point numbers. */
reml_std_parse_parser_t* reml_std_parse_float_v1(void);
reml_std_parse_parser_t* reml_std_parse_float_v1(void);
/** @brief Creates a lexer parser for ordinary string literals. */
reml_std_parse_parser_t* reml_std_parse_string_lit_v1(void);
reml_std_parse_parser_t* reml_std_parse_string_lit_v1(void);
/** @brief Creates a lexer parser for raw string literals. */
reml_std_parse_parser_t* reml_std_parse_string_raw_v1(void);
reml_std_parse_parser_t* reml_std_parse_string_raw_v1(void);
/** @brief Creates a lexer parser for raw string literals with a specified `#` delimiter count. */
reml_std_parse_parser_t* reml_std_parse_string_raw_hash_v1(int64_t level);
reml_std_parse_parser_t* reml_std_parse_string_raw_hash_v1(int64_t level);
/** @brief Creates a lexer parser for multiline strings. */
reml_std_parse_parser_t* reml_std_parse_string_multiline_v1(bool dedent);
reml_std_parse_parser_t* reml_std_parse_string_multiline_v1(bool dedent);
/** @brief Creates a lexer parser for character literals. */
reml_std_parse_parser_t* reml_std_parse_char_lit_v1(void);
reml_std_parse_parser_t* reml_std_parse_char_lit_v1(void);
/** @brief Creates a validation parser that rejects bidirectional control characters. */
reml_std_parse_parser_t* reml_std_parse_forbid_bidi_controls_v1(void);
reml_std_parse_parser_t* reml_std_parse_forbid_bidi_controls_v1(void);
/** @brief Creates a lexer parser based on layout rules. */
reml_std_parse_parser_t* reml_std_parse_layout_v1(void* profile);
reml_std_parse_parser_t* reml_std_parse_layout_v1(void* profile);
/** @brief Creates a layout-aware token parser. */
reml_std_parse_parser_t* reml_std_parse_layout_token(void* profile, const reml_string_t* text);

/**
 * @brief Applies the parser to the input and returns its value and diagnostics.
 *
 * @param[in] parser Parser to run.
 * @param[in] input Input string.
 * @param[in] config Execution configuration. NULL uses the implementation default.
 * @return Parse execution result.
 */
reml_std_parse_result_t reml_std_parse_run(
    reml_std_parse_parser_t* parser,
    const reml_string_t* input,
    const reml_std_parse_run_config_t* config
);

/**
 * @brief Streaming execution entry point (Phase A shim).
 *
 * This provisional implementation returns a not-implemented diagnostic.
 */
reml_std_parse_result_t reml_std_parse_run_stream(
    reml_std_parse_parser_t* parser,
    void* feeder,
    void* streaming_config
);

/**
 * @brief Streaming continuation resume entry point (Phase A shim).
 *
 * This provisional implementation returns a not-implemented diagnostic.
 */
reml_std_parse_result_t reml_std_parse_resume(void* continuation, const reml_string_t* more);

/**
 * @brief Returns the first diagnostic message.
 *
 * @param[in] result Result of `reml_std_parse_run`.
 * @return First diagnostic message, or the equivalent of an empty string if absent.
 */
reml_string_t reml_std_parse_diagnostics_first_message(reml_std_parse_result_t result);


#ifdef __cplusplus
}
#endif

#endif /* REML_PARSE_H */
