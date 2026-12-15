#ifndef LIBCOCOA_PASTEBOARD_H
#define LIBCOCOA_PASTEBOARD_H

#include "native.h"
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Use on the main thread. Returned objects are borrowed or autoreleased. */
libcocoa_ref libcocoa_pasteboard_general(void);
libcocoa_ref libcocoa_pasteboard_unique(void);
void libcocoa_pasteboard_release_globally(libcocoa_ref board);
int64_t libcocoa_pasteboard_change_count(libcocoa_ref board);
libcocoa_ref libcocoa_pasteboard_types(libcocoa_ref board_or_item);
libcocoa_ref libcocoa_pasteboard_items(libcocoa_ref board);
libcocoa_ref libcocoa_pasteboard_file_url_type(void);
libcocoa_ref libcocoa_pasteboard_item(void);
libcocoa_ref libcocoa_pasteboard_item_data(libcocoa_ref item, libcocoa_ref type);
void libcocoa_pasteboard_clear(libcocoa_ref board);
bool libcocoa_pasteboard_write(libcocoa_ref board, libcocoa_ref items);
bool libcocoa_pasteboard_set_string(libcocoa_ref board_or_item, libcocoa_ref string, libcocoa_ref type);
bool libcocoa_pasteboard_item_set_data(libcocoa_ref item, libcocoa_ref data, libcocoa_ref type);

/* macOS 10.6+. Returns an unowned NSString, or NULL if the board
 * provides no plain text. Multiple text items are joined with newlines. */
libcocoa_ref libcocoa_pasteboard_read_text(libcocoa_ref board);
/* macOS 10.6+. Replaces the board's contents with one plain-text item. Empty text is
 * allowed. NULL or invalid UTF-8 leaves the board untouched. A write
 * failure after clearing can leave the board empty. */
bool libcocoa_pasteboard_write_text(libcocoa_ref board, const char *text);

/* macOS 10.6+. Returns an unowned array of file NSURLs in pasteboard order,
 * which may be empty, or NULL if reading fails. */
libcocoa_ref libcocoa_pasteboard_read_file_urls(libcocoa_ref board);
/* Replaces the board with a nonempty NSArray of file NSURLs. Invalid input
 * leaves the board untouched. A write failure after clearing can leave it empty. */
bool libcocoa_pasteboard_write_file_urls(libcocoa_ref board, libcocoa_ref urls);

#ifdef __cplusplus
}
#endif

#endif
