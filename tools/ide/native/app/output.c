#include "output.h"

#include <textbuffer/textbuffer.h>

#include <stdlib.h>
#include <string.h>

enum { LINE_LIMIT = 2000, TOTAL_LIMIT = 2 * 1024 * 1024 };

static const char replacement[] = "\xef\xbf\xbd";
static const char notice[] = "\n[出力が多いため、以降は省略しました]\n";

static size_t sequence_length(unsigned char lead)
{
    if (lead < 0x80) return 1;
    if (lead >= 0xc2 && lead <= 0xdf) return 2;
    if (lead >= 0xe0 && lead <= 0xef) return 3;
    return lead >= 0xf0 && lead <= 0xf4 ? 4 : 0;
}

static size_t emit(output_filter *filter, char *out, size_t used, const void *bytes, size_t length)
{
    if (filter->column >= LINE_LIMIT) {
        out[used++] = '\n';
        filter->column = 0;
    }
    memcpy(out + used, bytes, length);
    filter->column += length;
    return used + length;
}

static size_t one_byte(output_filter *filter, unsigned char byte, char *out, size_t used)
{
    if (filter->pending_length) {
        if ((byte & 0xc0) == 0x80) {
            filter->pending[filter->pending_length++] = byte;
            if (filter->pending_length < sequence_length(filter->pending[0])) return used;
            const size_t length = filter->pending_length;
            filter->pending_length = 0;
            return tb_utf8_valid((const char *)filter->pending, length)
                ? emit(filter, out, used, filter->pending, length)
                : emit(filter, out, used, replacement, 3);
        }
        filter->pending_length = 0;
        used = emit(filter, out, used, replacement, 3);
    }
    if (filter->escape) { /* ESC, then either one byte or "[ ... letter". */
        if (filter->escape == 1) filter->escape = byte == '[' ? 2 : 0;
        else if (byte >= 0x40 && byte <= 0x7e) filter->escape = 0;
        return used;
    }
    if (byte == 0x1b) {
        filter->escape = 1;
        return used;
    }
    if (byte == '\r') return used;
    if (byte == '\n') {
        out[used++] = '\n';
        filter->column = 0;
        return used;
    }
    if (byte && byte < 0x80) return emit(filter, out, used, &byte, 1);
    if (sequence_length(byte) < 2) return emit(filter, out, used, replacement, 3);
    filter->pending[0] = byte;
    filter->pending_length = 1;
    return used;
}

size_t output_filter_feed(output_filter *filter, const char *bytes, size_t length, char *out)
{
    if (filter->truncated) return 0;
    size_t used = 0;
    for (size_t i = 0; i < length; ++i) used = one_byte(filter, (unsigned char)bytes[i], out, used);
    filter->total += used;
    if (filter->total > TOTAL_LIMIT) {
        filter->truncated = true;
        memcpy(out + used, notice, sizeof(notice) - 1);
        used += sizeof(notice) - 1;
    }
    return used;
}

/* Reads ":line:column" starting at a colon. */
static const char *numbers(const char *text, size_t *line, size_t *column)
{
    char *end;
    if (text[0] != ':' || text[1] < '0' || text[1] > '9') return NULL;
    *line = strtoul(text + 1, &end, 10);
    if (end[0] != ':' || end[1] < '0' || end[1] > '9') return NULL;
    *column = strtoul(end + 1, &end, 10);
    return end;
}

/* Where a path starts: at a slash, or on Windows also at a drive. */
static bool absolute_path(const char *at)
{
    if (*at == '/') return true;
#ifdef _WIN32
    return ((*at >= 'A' && *at <= 'Z') || (*at >= 'a' && *at <= 'z')) && at[1] == ':' && (at[2] == '/' || at[2] == '\\');
#else
    return false;
#endif
}

bool output_location(const char *text, char *path, size_t path_size, size_t *line, size_t *column)
{
    const char *start = text;
    while (*start == ' ') ++start;
    const bool arrow = !strncmp(start, "--> ", 4);
    if (arrow) {
        start += 4;
    } else {
        const char *separator = strstr(start, ": ");
        while (separator && !absolute_path(separator + 2)) separator = strstr(separator + 1, ": ");
        if (!separator || memchr(start, ' ', (size_t)(separator - start))) return false;
        start = separator + 2;
    }
    if (!absolute_path(start)) return false;
    for (const char *colon = strchr(start, ':'); colon; colon = strchr(colon + 1, ':')) {
        const char *end = numbers(colon, line, column);
        if (!end || (arrow ? *end != '\0' : *end != ':')) continue;
        const size_t size = (size_t)(colon - start);
        if (size >= path_size) return false;
        memcpy(path, start, size);
        path[size] = '\0';
        return true;
    }
    return false;
}
