#include <libcocoa/libcocoa.h>
#include <libcocoa/secure_entry.h>

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(NSApplication_sharedApplication());
    CHECK(!libcocoa_secure_entry_create("Invalid", NAN));
    CHECK(!libcocoa_secure_entry_create("\xff", 100));
    libcocoa_ref field = libcocoa_secure_entry_create("確認", 150);
    CHECK(field);
    libcocoa_ref empty = libcocoa_string_from_utf8("");
    CHECK(libcocoa_string_equal(libcocoa_secure_entry_value(field), empty));
    libcocoa_ref fixture = libcocoa_string_from_utf8("試験入力");
    NSControl_setStringValue((id)field, (id)fixture);
    CHECK(libcocoa_string_equal(libcocoa_secure_entry_value(field), fixture));
    char prompt[] = "予備コード";
    CHECK(libcocoa_secure_entry_set_placeholder(field, prompt));
    memset(prompt, 'x', sizeof(prompt) - 1);
    CHECK(!libcocoa_secure_entry_set_placeholder(field, "\xff"));
    id actual = ((id (*)(id, SEL))objc_msgSend)((id)field, sel_registerName("placeholderString"));
    CHECK(actual && strcmp(NSString_UTF8String(actual), "予備コード") == 0);
    CHECK(libcocoa_string_equal(libcocoa_secure_entry_value(field), fixture));
    CHECK(libcocoa_secure_entry_set_placeholder(field, NULL));
    CHECK(!((id (*)(id, SEL))objc_msgSend)((id)field, sel_registerName("placeholderString")));
    CHECK(libcocoa_secure_entry_clear(field));
    CHECK(libcocoa_string_equal(libcocoa_secure_entry_value(field), empty));
    libcocoa_release(field);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
