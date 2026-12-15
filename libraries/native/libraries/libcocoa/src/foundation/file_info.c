#include "libcocoa/file_info.h"
#include "libcocoa/common/types.h"

static bool read_properties(CFDictionaryRef properties, libcocoa_file_info *info)
{
    CFBooleanRef regular = CFDictionaryGetValue(properties, kCFURLIsRegularFileKey);
    CFBooleanRef directory = CFDictionaryGetValue(properties, kCFURLIsDirectoryKey);
    if (!regular || CFGetTypeID(regular) != CFBooleanGetTypeID() ||
        !directory || CFGetTypeID(directory) != CFBooleanGetTypeID()) {
        return false;
    }
    libcocoa_file_info value = {LIBCOCOA_FILE_OTHER, 0};
    if (CFBooleanGetValue(regular)) {
        CFNumberRef size = CFDictionaryGetValue(properties, kCFURLFileSizeKey);
        int64_t bytes;
        if (!size || CFGetTypeID(size) != CFNumberGetTypeID() ||
            !CFNumberGetValue(size, kCFNumberSInt64Type, &bytes) || bytes < 0) {
            return false;
        }
        value = (libcocoa_file_info){LIBCOCOA_FILE_REGULAR, (uint64_t)bytes};
    } else if (CFBooleanGetValue(directory)) {
        value.kind = LIBCOCOA_FILE_DIRECTORY;
    }
    *info = value;
    return true;
}

bool libcocoa_file_read_info(libcocoa_ref file_url, libcocoa_file_info *info)
{
    if (!info || !((BOOL (*)(id, SEL, Class))objc_msgSend)((id)file_url,
        sel_registerName("isKindOfClass:"), objc_getClass("NSURL")) || !libcocoa_url_is_file(file_url)) {
        return false;
    }

    /* A separate URL avoids reusing or clearing the caller's resource cache. */
    CFStringRef absolute = (CFStringRef)libcocoa_url_absolute_string(file_url);
    CFURLRef url = absolute ? CFURLCreateWithString(kCFAllocatorDefault, absolute, NULL) : NULL;
    if (!url) {
        return false;
    }
    const void *keys[] = {kCFURLIsRegularFileKey, kCFURLIsDirectoryKey, kCFURLFileSizeKey};
    CFArrayRef requested = CFArrayCreate(kCFAllocatorDefault, keys, 3, &kCFTypeArrayCallBacks);
    CFDictionaryRef properties = requested ? CFURLCopyResourcePropertiesForKeys(url, requested, NULL) : NULL;
    if (requested) {
        CFRelease(requested);
    }
    CFRelease(url);
    if (!properties) {
        return false;
    }
    bool succeeded = read_properties(properties, info);
    CFRelease(properties);
    return succeeded;
}
