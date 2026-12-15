/**
 * @file print_i64.c
 * @brief Debug output for integers.
 *
 * Simple output for Phase 1 verification and testing.
 * The standard library supplies full I/O from Phase 2 onward.
 */

#include "../include/reml_runtime.h"
#include "../include/reml_os.h"
#include <stdio.h>
#include <string.h>

/**
 * @brief Prints an i64 to standard output followed by a newline.
 *
 * @param value Integer to print.
 *
 * @note Returns without printing if formatting fails.
 */
void print_i64(int64_t value) {
    char buffer[64];
    int length = snprintf(buffer, sizeof(buffer), "%lld\n", (long long)value);
    if (length <= 0) {
        return;
    }

    reml_os_file_t stdout_file = reml_os_stdout();
    reml_os_file_write_all(&stdout_file, buffer, (size_t)length);
}
