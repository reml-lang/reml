#include <libcocoa/libcocoa.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

static int hasName(id panel, const char* expected) {
    const char* name = NSString_UTF8String(NSSavePanel_nameFieldStringValue(panel));
    return name != NULL && strcmp(name, expected) == 0;
}

int main(void) {
    id pool = NSAutoreleasePool_new();
    CHECK(NSApplication_sharedApplication() != nil);
    id first = NSSavePanel_savePanel();
    id second = NSSavePanel_savePanel();
    CHECK(first != nil && second != nil && first != second);

    id namePool = NSAutoreleasePool_new();
    NSSavePanel_setNameFieldStringValue(first, NSString_stringWithUTF8String("保存先 example.txt"));
    NSSavePanel_setNameFieldStringValue(second, NSString_stringWithUTF8String("other.txt"));
    NSAutoreleasePool_drain(namePool);
    CHECK(hasName(first, "保存先 example.txt"));
    CHECK(hasName(second, "other.txt"));
    NSSavePanel_setNameFieldStringValue(first, NSString_stringWithUTF8String(""));
    CHECK(hasName(first, ""));
    CHECK(hasName(second, "other.txt"));

    NSAutoreleasePool_drain(pool);
    return EXIT_SUCCESS;
}
