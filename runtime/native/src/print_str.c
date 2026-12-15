/**
 * @file print_str.c
 * @brief String output utilities.
 *
 * Writes Str values to stdout and stderr.
 */

#include "../include/reml_runtime.h"
#include "../include/reml_os.h"

void* reml_print_str(reml_string_t value) {
    reml_os_file_t stdout_file = reml_os_stdout();
    if (value.data != NULL && value.length > 0) {
        reml_os_file_write_all(&stdout_file, value.data, (size_t)value.length);
    }
    return NULL;
}

/**
 * @brief Writes a string to standard output followed by a newline.
 *
 * @param value String to print.
 * @return Always NULL, representing unit in Phase 1.
 *
 * @note Prints only a newline if `value.data == NULL` or `value.length <= 0`.
 */
void* reml_println_str(reml_string_t value) {
    reml_os_file_t stdout_file = reml_os_stdout();
    if (value.data != NULL && value.length > 0) {
        reml_os_file_write_all(&stdout_file, value.data, (size_t)value.length);
    }
    const char newline = '\n';
    reml_os_file_write_all(&stdout_file, &newline, 1);
    return NULL;
}

void* reml_eprintln_str(reml_string_t value) {
    reml_os_file_t stderr_file = reml_os_stderr();
    if (value.data != NULL && value.length > 0) {
        reml_os_file_write_all(&stderr_file, value.data, (size_t)value.length);
    }
    const char newline = '\n';
    reml_os_file_write_all(&stderr_file, &newline, 1);
    return NULL;
}
