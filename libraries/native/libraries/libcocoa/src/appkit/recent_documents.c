#include "libcocoa/recent_documents.h"
#include "libcocoa/common/types.h"

static id shared_controller(void)
{
    return ((id (*)(Class, SEL))objc_msgSend)(
        objc_getClass("NSDocumentController"), sel_registerName("sharedDocumentController"));
}

bool libcocoa_recent_documents_note_file(libcocoa_ref file_url)
{
    if (!((BOOL (*)(id, SEL, Class))objc_msgSend)((id)file_url,
        sel_registerName("isKindOfClass:"), objc_getClass("NSURL")) || !libcocoa_url_is_file(file_url)) {
        return false;
    }
    id controller = shared_controller();
    if (!controller) {
        return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)(
        controller, sel_registerName("noteNewRecentDocumentURL:"), (id)file_url);
    return true;
}

libcocoa_ref libcocoa_recent_documents_copy(void)
{
    id urls = ((id (*)(id, SEL))objc_msgSend)(shared_controller(), sel_registerName("recentDocumentURLs"));
    return (libcocoa_ref)((id (*)(id, SEL))objc_msgSend)(urls, sel_registerName("copy"));
}
