#ifndef LIBCOCOA_TEXT_LAYOUT_H
#define LIBCOCOA_TEXT_LAYOUT_H

#include "text_input.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Main-thread text layout. The caller owns the returned object. Character
 * positions use UTF-16 offsets and rectangles use top-left logical points. */
libcocoa_ref libcocoa_text_layout_create(double font_size, double inset, double empty_line_height);
bool libcocoa_text_layout_set_text(libcocoa_ref layout, const char *bytes, size_t length,
                                  libcocoa_text_range underline);
double libcocoa_text_layout_resize(libcocoa_ref layout, double width);
size_t libcocoa_text_layout_character(libcocoa_ref layout, double x, double y);
bool libcocoa_text_layout_first_rect(libcocoa_ref layout, libcocoa_text_range requested,
                                    libcocoa_text_range *actual, libcocoa_text_rect *rect);
/* Called during drawing in a flipped view. Draws the native text background,
 * glyphs, and selection or caret when requested. */
void libcocoa_text_layout_draw(libcocoa_ref layout, libcocoa_text_rect dirty, libcocoa_text_range selection,
                               bool highlight_selection, bool show_caret);

size_t libcocoa_utf16_length(const void *utf8, size_t size);
size_t libcocoa_string_utf16_length(libcocoa_ref string);
size_t libcocoa_string_utf8_offset(libcocoa_ref string, size_t character);
libcocoa_text_range libcocoa_string_grapheme(libcocoa_ref string, size_t character);

#ifdef __cplusplus
}
#endif

#endif
