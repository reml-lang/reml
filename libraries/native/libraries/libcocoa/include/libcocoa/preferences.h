#ifndef LIBCOCOA_PREFERENCES_H
#define LIBCOCOA_PREFERENCES_H

#include "native.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Read and write an explicit application domain for the current user,
 * without a host-specific override. Domain and key are nonempty UTF-8 strings.
 * The returned string is owned. NULL denotes a missing or non-string value,
 * or invalid input. An empty string remains a stored value. */
libcocoa_ref libcocoa_preferences_copy_string(const char *domain, const char *key);
/* Sets a UTF-8 string or removes the entry when value is NULL. Returns true
 * when the domain synchronizes successfully. Invalid input leaves it untouched. */
bool libcocoa_preferences_set_string(const char *domain, const char *key, const char *value);

#ifdef __cplusplus
}
#endif

#endif
