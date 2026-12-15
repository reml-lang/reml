#include "libcocoa/workspace.h"
#include "libcocoa/common/types.h"

static bool has_scheme(libcocoa_ref url)
{
    return url && ((id (*)(id, SEL))objc_msgSend)((id)url, sel_registerName("scheme"));
}

static id shared_workspace(void)
{
    Class cls = objc_getClass("NSWorkspace");
    return ((id (*)(Class, SEL))objc_msgSend)(cls, sel_registerName("sharedWorkspace"));
}

static bool is_kind_of(libcocoa_ref value, const char *class_name)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)(
        (id)value, sel_registerName("isKindOfClass:"), objc_getClass(class_name));
}

static bool is_file_url(libcocoa_ref url)
{
    return is_kind_of(url, "NSURL") && libcocoa_url_is_file(url);
}

bool libcocoa_workspace_open_url(libcocoa_ref url)
{
    return has_scheme(url) && ((BOOL (*)(id, SEL, id))objc_msgSend)(
        shared_workspace(), sel_registerName("openURL:"), (id)url);
}

libcocoa_ref libcocoa_workspace_default_app_url(libcocoa_ref url)
{
    if (!has_scheme(url)) {
        return NULL;
    }
    return (libcocoa_ref)((id (*)(id, SEL, id))objc_msgSend)(
        shared_workspace(), sel_registerName("URLForApplicationToOpenURL:"), (id)url);
}

libcocoa_ref libcocoa_workspace_file_icon(libcocoa_ref file_url)
{
    if (!is_file_url(file_url)) {
        return NULL;
    }
    libcocoa_ref path = libcocoa_url_path(file_url);
    if (!path) {
        return NULL;
    }
    return (libcocoa_ref)((id (*)(id, SEL, id))objc_msgSend)(
        shared_workspace(), sel_registerName("iconForFile:"), (id)path);
}

bool libcocoa_workspace_reveal_file_urls(libcocoa_ref urls)
{
    if (!is_kind_of(urls, "NSArray")) {
        return false;
    }
    size_t count = libcocoa_array_count(urls);
    if (!count) {
        return false;
    }
    for (size_t index = 0; index < count; ++index) {
        if (!is_file_url(libcocoa_array_at(urls, index))) {
            return false;
        }
    }
    id workspace = shared_workspace();
    if (!workspace) {
        return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)(
        workspace, sel_registerName("activateFileViewerSelectingURLs:"), (id)urls);
    return true;
}

bool libcocoa_workspace_trash_file_url(libcocoa_ref url)
{
    if (!is_file_url(url)) {
        return false;
    }
    id manager = ((id (*)(Class, SEL))objc_msgSend)(objc_getClass("NSFileManager"),
                                                    sel_registerName("defaultManager"));
    return manager && ((BOOL (*)(id, SEL, id, id *, id *))objc_msgSend)(
        manager, sel_registerName("trashItemAtURL:resultingItemURL:error:"), (id)url, NULL, NULL);
}
