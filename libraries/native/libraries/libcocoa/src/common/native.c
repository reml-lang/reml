#include "libcocoa/native.h"
#include "libcocoa/common/objc_utils.h"

/* NSStringEncoding uses NSUInteger. NSUTF8StringEncoding is 4. */
static const NSUInteger utf8_encoding = 4;

static libcocoa_ref object_get(libcocoa_ref object, const char *name)
{
    return (libcocoa_ref)((id (*)(id, SEL))objc_msgSend)((id)object, sel_registerName(name));
}

static libcocoa_ref class_from_string(const char *class_name, const char *selector,
                                      libcocoa_ref string)
{
    return (libcocoa_ref)((id (*)(id, SEL, id))objc_msgSend)(
        (id)objc_getClass(class_name), sel_registerName(selector), (id)string);
}

static bool bool_get(libcocoa_ref object, const char *name)
{
    return ((BOOL (*)(id, SEL))objc_msgSend)((id)object, sel_registerName(name));
}

static size_t size_get(libcocoa_ref object, const char *name)
{
    return ((NSUInteger (*)(id, SEL))objc_msgSend)((id)object, sel_registerName(name));
}

static bool compare(libcocoa_ref left, const char *name, libcocoa_ref right)
{
    return ((BOOL (*)(id, SEL, id))objc_msgSend)((id)left, sel_registerName(name), (id)right);
}

libcocoa_ref libcocoa_retain(libcocoa_ref object) { return object_get(object, "retain"); }
void libcocoa_release(libcocoa_ref object) { ObjC_release((id)object); }
libcocoa_ref libcocoa_pool_create(void) { return (libcocoa_ref)NSAutoreleasePool_new(); }
void libcocoa_pool_drain(libcocoa_ref pool) { NSAutoreleasePool_drain((id)pool); }
bool libcocoa_is_main_thread(void) { return bool_get((libcocoa_ref)objc_getClass("NSThread"), "isMainThread"); }
void libcocoa_run_loop_step(double timeout) { CFRunLoopRunInMode(kCFRunLoopDefaultMode, timeout, true); }
libcocoa_ref libcocoa_class_named(const char *name) { return (libcocoa_ref)objc_getClass(name); }

size_t libcocoa_array_count(libcocoa_ref array) { return size_get(array, "count"); }

libcocoa_ref libcocoa_array_at(libcocoa_ref array, size_t index)
{
    return (libcocoa_ref)((id (*)(id, SEL, NSUInteger))objc_msgSend)(
        (id)array, sel_registerName("objectAtIndex:"), index);
}

bool libcocoa_array_contains(libcocoa_ref array, libcocoa_ref object)
{
    return compare(array, "containsObject:", object);
}

libcocoa_ref libcocoa_array_create(const libcocoa_ref *objects, size_t count)
{
    return (libcocoa_ref)((id (*)(id, SEL, const id *, NSUInteger))objc_msgSend)(
        (id)objc_getClass("NSArray"), sel_registerName("arrayWithObjects:count:"),
        (const id *)objects, count);
}

libcocoa_ref libcocoa_string_from_utf8(const char *string)
{
    return (libcocoa_ref)NSString_stringWithUTF8String(string);
}

libcocoa_ref libcocoa_string_from_bytes(const void *bytes, size_t size)
{
    id string = (id)object_get((libcocoa_ref)objc_getClass("NSString"), "alloc");
    string = ((id (*)(id, SEL, const void *, NSUInteger, NSUInteger))objc_msgSend)(
        string, sel_registerName("initWithBytes:length:encoding:"), bytes, size, utf8_encoding);
    return object_get((libcocoa_ref)string, "autorelease");
}

const char *libcocoa_string_utf8(libcocoa_ref string) { return NSString_UTF8String((id)string); }

bool libcocoa_string_equal(libcocoa_ref left, libcocoa_ref right)
{
    return compare(left, "isEqualToString:", right);
}

bool libcocoa_string_equal_ignoring_case(libcocoa_ref left, libcocoa_ref right)
{
    return left && right && ((NSInteger (*)(id, SEL, id))objc_msgSend)(
        (id)left, sel_registerName("caseInsensitiveCompare:"), (id)right) == 0;
}

bool libcocoa_string_has_prefix(libcocoa_ref string, libcocoa_ref prefix)
{
    return compare(string, "hasPrefix:", prefix);
}

libcocoa_ref libcocoa_string_remove_percent_encoding(libcocoa_ref string)
{
    return object_get(string, "stringByRemovingPercentEncoding");
}

libcocoa_ref libcocoa_string_utf8_data(libcocoa_ref string)
{
    return (libcocoa_ref)((id (*)(id, SEL, NSUInteger))objc_msgSend)(
        (id)string, sel_registerName("dataUsingEncoding:"), utf8_encoding);
}

libcocoa_ref libcocoa_data_create(const void *bytes, size_t size)
{
    return (libcocoa_ref)((id (*)(id, SEL, const void *, NSUInteger))objc_msgSend)(
        (id)objc_getClass("NSData"), sel_registerName("dataWithBytes:length:"), bytes, size);
}

const void *libcocoa_data_bytes(libcocoa_ref data, size_t *size)
{
    *size = size_get(data, "length");
    return ((const void *(*)(id, SEL))objc_msgSend)((id)data, sel_registerName("bytes"));
}

libcocoa_ref libcocoa_url_from_string(libcocoa_ref string)
{
    return class_from_string("NSURL", "URLWithString:", string);
}

libcocoa_ref libcocoa_url_from_path(libcocoa_ref path)
{
    return class_from_string("NSURL", "fileURLWithPath:", path);
}

libcocoa_ref libcocoa_url_components(libcocoa_ref string)
{
    return class_from_string("NSURLComponents", "componentsWithString:", string);
}

bool libcocoa_url_is_file(libcocoa_ref url) { return bool_get(url, "isFileURL"); }
bool libcocoa_url_is_file_reference(libcocoa_ref url) { return bool_get(url, "isFileReferenceURL"); }
libcocoa_ref libcocoa_url_file_reference(libcocoa_ref url) { return object_get(url, "fileReferenceURL"); }
libcocoa_ref libcocoa_url_path(libcocoa_ref url) { return object_get(url, "path"); }
libcocoa_ref libcocoa_url_absolute_string(libcocoa_ref url) { return object_get(url, "absoluteString"); }
libcocoa_ref libcocoa_url_components_string(libcocoa_ref components) { return object_get(components, "string"); }
libcocoa_ref libcocoa_url_components_host(libcocoa_ref components) { return object_get(components, "host"); }

libcocoa_ref libcocoa_url_components_encoded_path(libcocoa_ref components)
{
    return object_get(components, "percentEncodedPath");
}

bool libcocoa_url_components_has_user_info(libcocoa_ref components)
{
    return object_get(components, "user") || object_get(components, "password");
}

bool libcocoa_url_components_has_port(libcocoa_ref components) { return object_get(components, "port") != NULL; }

bool libcocoa_url_components_has_query_or_fragment(libcocoa_ref components)
{
    return object_get(components, "query") || object_get(components, "fragment");
}
