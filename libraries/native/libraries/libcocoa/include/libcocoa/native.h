#ifndef LIBCOCOA_NATIVE_H
#define LIBCOCOA_NATIVE_H

#include <stdbool.h>
#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct libcocoa_object *libcocoa_ref;

libcocoa_ref libcocoa_retain(libcocoa_ref object);
void libcocoa_release(libcocoa_ref object);
libcocoa_ref libcocoa_pool_create(void);
void libcocoa_pool_drain(libcocoa_ref pool);
bool libcocoa_is_main_thread(void);
/* Services the calling thread's default run loop until a source is handled
 * or the timeout in seconds expires. */
void libcocoa_run_loop_step(double timeout);
/* Borrowed class reference, or NULL when the named class is unavailable. */
libcocoa_ref libcocoa_class_named(const char *name);

/* Collection elements, strings and bytes are borrowed from their owner.
 * New strings, arrays and data below are autoreleased. */
size_t libcocoa_array_count(libcocoa_ref array);
libcocoa_ref libcocoa_array_at(libcocoa_ref array, size_t index);
bool libcocoa_array_contains(libcocoa_ref array, libcocoa_ref object);
libcocoa_ref libcocoa_array_create(const libcocoa_ref *objects, size_t count);
libcocoa_ref libcocoa_string_from_utf8(const char *string);
libcocoa_ref libcocoa_string_from_bytes(const void *bytes, size_t size);
const char *libcocoa_string_utf8(libcocoa_ref string);
bool libcocoa_string_equal(libcocoa_ref left, libcocoa_ref right);
bool libcocoa_string_equal_ignoring_case(libcocoa_ref left, libcocoa_ref right);
bool libcocoa_string_has_prefix(libcocoa_ref string, libcocoa_ref prefix);
libcocoa_ref libcocoa_string_remove_percent_encoding(libcocoa_ref string);
libcocoa_ref libcocoa_string_utf8_data(libcocoa_ref string);
libcocoa_ref libcocoa_data_create(const void *bytes, size_t size);
const void *libcocoa_data_bytes(libcocoa_ref data, size_t *size);

/* URL components and paths use Foundation's URL representation. */
libcocoa_ref libcocoa_url_from_string(libcocoa_ref string);
libcocoa_ref libcocoa_url_from_path(libcocoa_ref path);
libcocoa_ref libcocoa_url_components(libcocoa_ref string);
bool libcocoa_url_is_file(libcocoa_ref url);
bool libcocoa_url_is_file_reference(libcocoa_ref url);
libcocoa_ref libcocoa_url_file_reference(libcocoa_ref url);
libcocoa_ref libcocoa_url_path(libcocoa_ref url);
libcocoa_ref libcocoa_url_absolute_string(libcocoa_ref url);
libcocoa_ref libcocoa_url_components_string(libcocoa_ref components);
libcocoa_ref libcocoa_url_components_host(libcocoa_ref components);
libcocoa_ref libcocoa_url_components_encoded_path(libcocoa_ref components);
bool libcocoa_url_components_has_user_info(libcocoa_ref components);
bool libcocoa_url_components_has_port(libcocoa_ref components);
bool libcocoa_url_components_has_query_or_fragment(libcocoa_ref components);

#ifdef __cplusplus
}
#endif

#endif
