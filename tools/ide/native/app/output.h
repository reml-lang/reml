#ifndef IDE_OUTPUT_H
#define IDE_OUTPUT_H

#include <stdbool.h>
#include <stddef.h>

/* Turns raw program output into displayable text and finds source locations. */

typedef struct {
    unsigned char pending[4];   /* An incomplete UTF-8 sequence. */
    size_t pending_length, column, total;
    int escape;                 /* Within a terminal control sequence. */
    bool truncated;
} output_filter;

/* The output buffer needs at least 3 * length + 256 bytes. Returns the number
 * of bytes produced: valid UTF-8 with '\n' line breaks, without terminal
 * control sequences, with long lines broken. Output past a limit is dropped
 * after a notice. */
size_t output_filter_feed(output_filter *filter, const char *bytes, size_t length, char *out);

/* Recognizes "  --> path:line:column" and "code: path:line:column: message"
 * lines as the Reml tools print them. Only absolute paths are reported. */
bool output_location(const char *text, char *path, size_t path_size, size_t *line, size_t *column);

#endif
