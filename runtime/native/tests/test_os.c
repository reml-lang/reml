#include "../include/reml_os.h"
#include "../include/reml_platform.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef REML_PLATFORM_WINDOWS
#include <windows.h>
#else
#include <unistd.h>
#endif

#ifndef REML_PLATFORM_WINDOWS
/* Size the POSIX temporary path buffer from the actual template rather than the libc tmpnam limit. */
static const char test_temp_path_pattern[] = "/tmp/reml_os_test_XXXXXX";
#endif

static const char* test_make_temp_path(char* buffer, size_t buffer_size) {
#ifdef REML_PLATFORM_WINDOWS
    return buffer_size >= MAX_PATH && GetTempFileNameA(".", "rml", 0, buffer) != 0
        ? buffer : NULL;
#else
    const char* pattern = test_temp_path_pattern;
    size_t pattern_len = strlen(pattern);
    if (pattern_len + 1 > buffer_size) {
        return NULL;
    }
    memcpy(buffer, pattern, pattern_len + 1);
    int fd = mkstemp(buffer);
    if (fd == -1) {
        return NULL;
    }
    close(fd);
    return buffer;
#endif
}

static void test_file_roundtrip(void) {
#ifdef REML_PLATFORM_WINDOWS
    char path_buffer[MAX_PATH];
#else
    char path_buffer[sizeof(test_temp_path_pattern)];
#endif
    const char* path = test_make_temp_path(path_buffer, sizeof(path_buffer));
    assert(path != NULL);

    reml_os_file_t file;
    reml_os_result_t result =
        reml_os_file_open_write(path, /*truncate=*/1, &file);
    assert(result == REML_OS_SUCCESS);

    const char* payload = "runtime_os_test_payload";
    result =
        reml_os_file_write_all(&file, payload, strlen(payload));
    assert(result == REML_OS_SUCCESS);
    reml_os_file_close(&file);

    result = reml_os_file_open_read(path, &file);
    assert(result == REML_OS_SUCCESS);

    char read_buffer[64];
    size_t bytes_read = 0;
    result = reml_os_file_read(&file, read_buffer,
                               sizeof(read_buffer) - 1, &bytes_read);
    assert(result == REML_OS_SUCCESS);
    read_buffer[bytes_read] = '\0';
    assert(strcmp(read_buffer, payload) == 0);

    reml_os_file_close(&file);
    remove(path);
}

static void test_error_message(void) {
    reml_os_file_t file;
    reml_os_result_t result = reml_os_file_open_read(
        "this_file_should_not_exist.reml", &file);
    assert(result != REML_OS_SUCCESS);

    char message[128];
    size_t length = reml_os_last_error_message(message, sizeof(message));
    assert(length > 0);
    reml_os_clear_last_error();
}

static void test_standard_handles(void) {
    reml_os_file_t stdout_file = reml_os_stdout();
    reml_os_file_t stderr_file = reml_os_stderr();

#ifdef REML_PLATFORM_WINDOWS
    assert(stdout_file.handle != NULL);
    assert(stdout_file.handle != INVALID_HANDLE_VALUE);
    assert(stderr_file.handle != NULL);
    assert(stderr_file.handle != INVALID_HANDLE_VALUE);
#else
    assert(stdout_file.fd >= 0);
    assert(stderr_file.fd >= 0);
#endif
}

int main(void) {
    printf("==================================================\n");
    printf("OS Abstraction Test Suite\n");
    printf("==================================================\n\n");

    test_file_roundtrip();
    test_error_message();
    test_standard_handles();

    printf("\nAll tests passed.\n");
    return 0;
}
