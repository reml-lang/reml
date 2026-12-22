#include "lsp.h"

/* Positions count UTF-16 units. Text is UTF-8. */

size_t lsp_byte_of(const char *line, size_t length, uint32_t character)
{
    size_t at = 0;
    for (uint32_t units = 0; at < length && units < character;) {
        units += (unsigned char)line[at] >= 0xf0 ? 2 : 1;
        do ++at; while (at < length && ((unsigned char)line[at] & 0xc0) == 0x80);
    }
    return at;
}

uint32_t lsp_character_of(const char *line, size_t offset)
{
    uint32_t units = 0;
    for (size_t i = 0; i < offset; ++i) {
        const unsigned char byte = (unsigned char)line[i];
        if ((byte & 0xc0) != 0x80) units += byte >= 0xf0 ? 2 : 1;
    }
    return units;
}
