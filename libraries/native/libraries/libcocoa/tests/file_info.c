#include <libcocoa/file_info.h>

#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

int main(void)
{
    char path[] = "/tmp/libcocoa-file-info.XXXXXX";
    int fd = mkstemp(path);
    CHECK(fd >= 0);
    libcocoa_ref pool = libcocoa_pool_create();
    libcocoa_ref file = libcocoa_url_from_path(libcocoa_string_from_utf8(path));
    libcocoa_file_info info;
    CHECK(libcocoa_file_read_info(file, &info));
    CHECK(info.kind == LIBCOCOA_FILE_REGULAR && info.size_bytes == 0);
    CHECK(write(fd, "hello", 5) == 5 && close(fd) == 0);
    CHECK(libcocoa_file_read_info(file, &info));
    CHECK(info.kind == LIBCOCOA_FILE_REGULAR && info.size_bytes == 5);
    CHECK(unlink(path) == 0);
    CHECK(!libcocoa_file_read_info(file, &info));
    CHECK(info.kind == LIBCOCOA_FILE_REGULAR && info.size_bytes == 5);
    CHECK(!libcocoa_file_read_info(libcocoa_url_from_string(libcocoa_string_from_utf8("https://example.invalid/")), &info));
    libcocoa_ref folder = libcocoa_url_from_path(libcocoa_string_from_utf8("/private/tmp"));
    CHECK(libcocoa_file_read_info(folder, &info));
    CHECK(info.kind == LIBCOCOA_FILE_DIRECTORY && info.size_bytes == 0);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
