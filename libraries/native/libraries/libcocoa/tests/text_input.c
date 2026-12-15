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

static int hasText(id control, const char* expected) {
    const char* text = NSString_UTF8String(NSControl_stringValue(control));
    return text != NULL && strcmp(text, expected) == 0;
}

int main(void) {
    id pool = NSAutoreleasePool_new();
    CHECK(NSApplication_sharedApplication() != nil);
    id label = NSTextField_labelWithString(NSString_stringWithUTF8String("ラベル"));
    id input = NSTextField_textFieldWithString(NSString_stringWithUTF8String(""));
    CHECK(label != nil && input != nil);
    CHECK(hasText(label, "ラベル"));
    CHECK(hasText(input, ""));

    SEL isEditable = ObjC_selRegisterName("isEditable");
    CHECK(!((BOOL (*)(id, SEL))objc_msgSend)(label, isEditable));
    CHECK(((BOOL (*)(id, SEL))objc_msgSend)(input, isEditable));
    CGRect frame = CGRectMake(10, 20, 130, 24);
    NSView_setFrame(input, frame);
    SEL frameSelector = ObjC_selRegisterName("frame");
#if defined(__x86_64__)
    CGRect actual = ((CGRect (*)(id, SEL))objc_msgSend_stret)(input, frameSelector);
#else
    CGRect actual = ((CGRect (*)(id, SEL))objc_msgSend)(input, frameSelector);
#endif
    CHECK(CGRectEqualToRect(actual, frame));

    id updatePool = NSAutoreleasePool_new();
    NSControl_setStringValue(input, NSString_stringWithUTF8String("かなと漢字 🍵"));
    NSAutoreleasePool_drain(updatePool);
    CHECK(hasText(input, "かなと漢字 🍵"));
    CHECK(hasText(label, "ラベル"));
    NSControl_setStringValue(input, NSString_stringWithUTF8String(""));
    CHECK(hasText(input, ""));
    CHECK(NSString_UTF8String(nil) == NULL);

    NSAutoreleasePool_drain(pool);
    return EXIT_SUCCESS;
}
