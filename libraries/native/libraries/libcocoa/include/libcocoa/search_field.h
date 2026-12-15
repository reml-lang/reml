#ifndef LIBCOCOA_SEARCH_FIELD_H
#define LIBCOCOA_SEARCH_FIELD_H

#include "native.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Main thread, macOS 10.10+. Returns an owned NSSearchField. The optional
 * UTF-8 placeholder is copied. Invalid UTF-8 returns NULL. */
libcocoa_ref libcocoa_search_field_create(const char *placeholder);

typedef void (*libcocoa_search_callback)(void *context, const char *query);
/* Receives search actions, including edits while typing. Query is UTF-8,
 * borrowed during the callback and empty after clearing the field.
 * Keep context alive while registered. Passing NULL removes the callback. */
bool libcocoa_search_field_set_callback(libcocoa_ref field, libcocoa_search_callback callback, void *context);
/* When enabled, waits for the user to submit the whole query rather than
 * sending it as they type. Newly created fields send changes immediately. */
bool libcocoa_search_field_set_submit_only(libcocoa_ref field, bool submit_only);
typedef struct {
    const char *heading;
    const char *empty_title;
    const char *clear_title;
} libcocoa_recent_search_menu;
/* Copies the UTF-8 titles and enables the field's native in-memory recent
 * search menu (macOS 10.10+). Pass NULL to remove the menu. Invalid titles
 * leave the current menu in place. This does not configure autosaving. */
bool libcocoa_search_field_set_recent_menu(libcocoa_ref field, const libcocoa_recent_search_menu *menu);
/* Limits recent searches to 0 through 254 entries (macOS 10.10+).
 * Use -1 for the AppKit default. New searches use the new limit. */
bool libcocoa_search_field_set_maximum_recents(libcocoa_ref field, long maximum);

#ifdef __cplusplus
}
#endif

#endif
