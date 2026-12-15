#include "libcocoa/foundation/url.h"

#include <string.h>

id NSURL_fileURLWithPath(id path) {
    return ((id (*)(id, SEL, id))objc_msgSend)((id)objc_getClass("NSURL"), sel_registerName("fileURLWithPath:"), path);
}

BOOL NSURL_getFileSystemRepresentation(id url, char* buffer, NSUInteger capacity) {
    if (buffer == NULL || capacity == 0) {
        return NO;
    }
    SEL convert = sel_registerName("fileSystemRepresentation");
    SEL responds = sel_registerName("respondsToSelector:");
    if (!((BOOL (*)(id, SEL, SEL))objc_msgSend)(url, responds, convert) ||
        !((BOOL (*)(id, SEL))objc_msgSend)(url, sel_registerName("isFileURL"))) {
        return NO;
    }
    const char* path = ((const char* (*)(id, SEL))objc_msgSend)(url, convert);
    if (path == NULL) {
        return NO;
    }
    size_t length = strlen(path);
    if (length >= capacity) {
        return NO;
    }
    memcpy(buffer, path, length + 1);
    return YES;
}
