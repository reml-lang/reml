#ifndef LIBCOCOA_SECURE_ENTRY_H
#define LIBCOCOA_SECURE_ENTRY_H

#include "native.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Main thread, macOS 10.11+. Creates an owned masked text field with a
 * copied UTF-8 placeholder and the given positive width in points. */
libcocoa_ref libcocoa_secure_entry_create(const char *placeholder, double width);
/* Copies a new UTF-8 placeholder for a secure entry (macOS 10.11+).
 * Pass NULL to clear it. Keeps any value and active edit. */
bool libcocoa_secure_entry_set_placeholder(libcocoa_ref field, const char *placeholder);
/* Validates ongoing edits and returns the borrowed NSString value. */
libcocoa_ref libcocoa_secure_entry_value(libcocoa_ref field);
/* Clears the stored and visibly edited value. */
bool libcocoa_secure_entry_clear(libcocoa_ref field);

#ifdef __cplusplus
}
#endif

#endif
