/**
 * @file reml_pattern_table.h
 * @brief Reads the transition tables of regular expression patterns.
 *
 * The compiler builds the tables. `compiler/pattern-table/src/lib.rs` describes the layout.
 */
#ifndef REML_PATTERN_TABLE_H
#define REML_PATTERN_TABLE_H

#define REML_PATTERN_TABLE_CLASSES 4
#define REML_PATTERN_TABLE_TRANSITIONS 260

/** Reads a 16-bit little-endian word, which need not be aligned. */
static inline unsigned reml_pattern_table_word(const unsigned char* bytes) {
    return bytes[0] | (unsigned)bytes[1] << 8;
}

static inline unsigned reml_pattern_table_start(const unsigned char* table) {
    return reml_pattern_table_word(table);
}

/** Returns the next state. State 0 rejects every continuation and must not be passed back. */
static inline unsigned reml_pattern_table_next(
    const unsigned char* table, unsigned state, unsigned char byte
) {
    unsigned transition = state + table[REML_PATTERN_TABLE_CLASSES + byte];
    return reml_pattern_table_word(table + REML_PATTERN_TABLE_TRANSITIONS + 2 * transition);
}

static inline int reml_pattern_table_accepts(const unsigned char* table, unsigned state) {
    return state != 0 && state < reml_pattern_table_word(table + 2);
}

#endif
