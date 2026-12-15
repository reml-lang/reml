#include "libcocoa/pasteboard.h"
#include "libcocoa/common/types.h"

/* AppKit owns the string constant, which also guarantees a framework reference. */
extern id const NSPasteboardTypeFileURL;
extern id const NSPasteboardTypeString;
extern id const NSPasteboardURLReadingFileURLsOnlyKey;

static libcocoa_ref object_get(libcocoa_ref object, const char *name)
{
    return (libcocoa_ref)((id (*)(id, SEL))objc_msgSend)((id)object, sel_registerName(name));
}

libcocoa_ref libcocoa_pasteboard_general(void)
{
    return object_get((libcocoa_ref)objc_getClass("NSPasteboard"), "generalPasteboard");
}

libcocoa_ref libcocoa_pasteboard_unique(void)
{
    return object_get((libcocoa_ref)objc_getClass("NSPasteboard"), "pasteboardWithUniqueName");
}

void libcocoa_pasteboard_release_globally(libcocoa_ref board)
{
    ((void (*)(id, SEL))objc_msgSend)((id)board, sel_registerName("releaseGlobally"));
}

int64_t libcocoa_pasteboard_change_count(libcocoa_ref board)
{
    return ((NSInteger (*)(id, SEL))objc_msgSend)((id)board, sel_registerName("changeCount"));
}

libcocoa_ref libcocoa_pasteboard_types(libcocoa_ref board_or_item) { return object_get(board_or_item, "types"); }
libcocoa_ref libcocoa_pasteboard_items(libcocoa_ref board) { return object_get(board, "pasteboardItems"); }
libcocoa_ref libcocoa_pasteboard_file_url_type(void) { return (libcocoa_ref)NSPasteboardTypeFileURL; }

libcocoa_ref libcocoa_pasteboard_item(void)
{
    return object_get(object_get((libcocoa_ref)objc_getClass("NSPasteboardItem"), "new"), "autorelease");
}

libcocoa_ref libcocoa_pasteboard_item_data(libcocoa_ref item, libcocoa_ref type)
{
    return (libcocoa_ref)((id (*)(id, SEL, id))objc_msgSend)(
        (id)item, sel_registerName("dataForType:"), (id)type);
}

void libcocoa_pasteboard_clear(libcocoa_ref board)
{
    (void)((NSInteger (*)(id, SEL))objc_msgSend)((id)board, sel_registerName("clearContents"));
}

bool libcocoa_pasteboard_write(libcocoa_ref board, libcocoa_ref items)
{
    return ((BOOL (*)(id, SEL, id))objc_msgSend)((id)board, sel_registerName("writeObjects:"), (id)items);
}

bool libcocoa_pasteboard_set_string(libcocoa_ref board_or_item, libcocoa_ref string, libcocoa_ref type)
{
    return ((BOOL (*)(id, SEL, id, id))objc_msgSend)(
        (id)board_or_item, sel_registerName("setString:forType:"), (id)string, (id)type);
}

bool libcocoa_pasteboard_item_set_data(libcocoa_ref item, libcocoa_ref data, libcocoa_ref type)
{
    return ((BOOL (*)(id, SEL, id, id))objc_msgSend)(
        (id)item, sel_registerName("setData:forType:"), (id)data, (id)type);
}

libcocoa_ref libcocoa_pasteboard_read_text(libcocoa_ref board)
{
    return (libcocoa_ref)((id (*)(id, SEL, id))objc_msgSend)(
        (id)board, sel_registerName("stringForType:"), NSPasteboardTypeString);
}

bool libcocoa_pasteboard_write_text(libcocoa_ref board, const char *text)
{
    if (board == NULL || text == NULL) {
        return false;
    }
    libcocoa_ref string = libcocoa_string_from_utf8(text);
    if (string == NULL) {
        return false;
    }
    libcocoa_ref item = libcocoa_pasteboard_item();
    if (!libcocoa_pasteboard_set_string(item, string, (libcocoa_ref)NSPasteboardTypeString)) {
        return false;
    }
    libcocoa_ref items = libcocoa_array_create(&item, 1);
    if (items == NULL) {
        return false;
    }
    libcocoa_pasteboard_clear(board);
    return libcocoa_pasteboard_write(board, items);
}

libcocoa_ref libcocoa_pasteboard_read_file_urls(libcocoa_ref board)
{
    if (!board) {
        return NULL;
    }
    const libcocoa_ref url_class = libcocoa_class_named("NSURL");
    libcocoa_ref classes = libcocoa_array_create(&url_class, 1);
    id options = ((id (*)(Class, SEL, id, id))objc_msgSend)(
        objc_getClass("NSDictionary"), sel_registerName("dictionaryWithObject:forKey:"),
        (id)kCFBooleanTrue, NSPasteboardURLReadingFileURLsOnlyKey);
    return (libcocoa_ref)((id (*)(id, SEL, id, id))objc_msgSend)(
        (id)board, sel_registerName("readObjectsForClasses:options:"), (id)classes, options);
}

static bool is_kind_of(libcocoa_ref object, Class cls)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)((id)object, sel_registerName("isKindOfClass:"), cls);
}

bool libcocoa_pasteboard_write_file_urls(libcocoa_ref board, libcocoa_ref urls)
{
    if (!board || !is_kind_of(urls, objc_getClass("NSArray"))) {
        return false;
    }
    size_t count = libcocoa_array_count(urls);
    if (count == 0) {
        return false;
    }
    Class url_class = objc_getClass("NSURL");
    for (size_t index = 0; index < count; ++index) {
        libcocoa_ref url = libcocoa_array_at(urls, index);
        if (!is_kind_of(url, url_class) || !libcocoa_url_is_file(url)) {
            return false;
        }
    }
    libcocoa_pasteboard_clear(board);
    return libcocoa_pasteboard_write(board, urls);
}
