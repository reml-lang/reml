#include <libcocoa/libcocoa.h>
#include <libcocoa/text_editor.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

static libcocoa_ref current_text(libcocoa_ref editor)
{
    return (libcocoa_ref)((id (*)(id, SEL))objc_msgSend)((id)editor, sel_registerName("string"));
}

int main(void)
{
    char path[] = "/tmp/libcocoa-text-file.XXXXXX";
    char malformed[] = "/tmp/libcocoa-text-invalid.XXXXXX";
    const char contents[] = "日本語\nSecond line 😀\n";
    int fd = mkstemp(path);
    CHECK(fd >= 0 && write(fd, contents, sizeof(contents) - 1) == (ssize_t)sizeof(contents) - 1 && close(fd) == 0);
    fd = mkstemp(malformed);
    CHECK(fd >= 0 && write(fd, "\xff", 1) == 1 && close(fd) == 0);

    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(NSApplication_sharedApplication());
    libcocoa_ref editor;
    libcocoa_ref scroll = libcocoa_text_editor_create(&editor);
    CHECK(scroll && editor);
    libcocoa_ref file = libcocoa_url_from_path(libcocoa_string_from_utf8(path));
    libcocoa_ref invalid = libcocoa_url_from_path(libcocoa_string_from_utf8(malformed));
    libcocoa_ref web = libcocoa_url_from_string(libcocoa_string_from_utf8("https://example.invalid/"));
    CHECK(libcocoa_text_editor_import_utf8_file(editor, file));
    CHECK(unlink(path) == 0);
    CHECK(!libcocoa_text_editor_import_utf8_file(editor, file));
    CHECK(!libcocoa_text_editor_import_utf8_file(editor, invalid));
    CHECK(!libcocoa_text_editor_import_utf8_file(editor, web));
    CHECK(unlink(malformed) == 0);
    CHECK(libcocoa_string_equal(current_text(editor), libcocoa_string_from_utf8(contents)));
    CHECK(!libcocoa_text_editor_save_utf8_file(editor, web));
    CHECK(libcocoa_text_editor_save_utf8_file(editor, file));
    FILE *saved = fopen(path, "rb");
    CHECK(saved);
    char bytes[sizeof(contents)];
    CHECK(fread(bytes, 1, sizeof(bytes), saved) == sizeof(contents) - 1);
    CHECK(feof(saved) && fclose(saved) == 0 && memcmp(bytes, contents, sizeof(contents) - 1) == 0);
    CHECK(unlink(path) == 0);
    char folder[] = "/tmp/libcocoa-text-folder.XXXXXX";
    CHECK(mkdtemp(folder));
    CHECK(!libcocoa_text_editor_save_utf8_file(editor, libcocoa_url_from_path(libcocoa_string_from_utf8(folder))));
    CHECK(rmdir(folder) == 0);
    libcocoa_release(scroll);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
