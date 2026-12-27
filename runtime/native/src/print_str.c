/**
 * @file print_str.c
 * @brief String output utilities.
 *
 * Writes Str values to stdout and stderr.
 */

#include <errno.h>

#include "../include/reml_runtime.h"
#include "../include/reml_os.h"

/* 標準出力への書き込みに失敗したことを、プロセスの終了まで覚えておく。 */
static volatile int reml_stdout_failed = 0;

void reml_stdio_record_failure(int reader_closed) {
    static const char message[] = "reml: 標準出力への書き込みに失敗しました\n";
    int first = !reml_stdout_failed;
    reml_stdout_failed = 1;
    /* 読み手が閉じた場合（`| head` など）は、知らせるまでもない。 */
    if (first && !reader_closed) {
        reml_os_file_t stderr_file = reml_os_stderr();
        reml_os_file_write_all(&stderr_file, message, sizeof(message) - 1);
    }
}

int32_t reml_stdio_exit_status(int32_t status) {
    return status == 0 && reml_stdout_failed ? 1 : status;
}

static void reml_write_stdout(const char* bytes, size_t length) {
    reml_os_file_t stdout_file = reml_os_stdout();
    if (reml_os_file_write_all(&stdout_file, bytes, length) != REML_OS_SUCCESS) {
#if defined(_WIN32)
        reml_stdio_record_failure(0);
#else
        reml_stdio_record_failure(errno == EPIPE);
#endif
    }
}

void* reml_print_str(reml_string_t value) {
    if (value.data != NULL && value.length > 0) {
        reml_write_stdout(value.data, (size_t)value.length);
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
    if (value.data != NULL && value.length > 0) {
        reml_write_stdout(value.data, (size_t)value.length);
    }
    reml_write_stdout("\n", 1);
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
