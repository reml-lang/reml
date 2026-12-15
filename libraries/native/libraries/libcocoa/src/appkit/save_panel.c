#include "libcocoa/appkit/save_panel.h"
#include "libcocoa/panels.h"

bool libcocoa_file_panel_set_shows_hidden_files(libcocoa_ref panel, bool shows_hidden_files)
{
    id native = (id)panel;
    SEL set = sel_registerName("setShowsHiddenFiles:");
    if (!((BOOL (*)(id, SEL, Class))objc_msgSend)(native, sel_registerName("isKindOfClass:"),
            objc_getClass("NSSavePanel")) || !class_getInstanceMethod(object_getClass(native), set)) {
        return false;
    }
    ((void (*)(id, SEL, BOOL))objc_msgSend)(native, set, shows_hidden_files);
    return true;
}

id NSSavePanel_savePanel(void) {
    return ((id (*)(id, SEL))objc_msgSend)((id)objc_getClass("NSSavePanel"), sel_registerName("savePanel"));
}

void NSSavePanel_setNameFieldStringValue(id panel, id name) {
    ((void (*)(id, SEL, id))objc_msgSend)(panel, sel_registerName("setNameFieldStringValue:"), name);
}

id NSSavePanel_nameFieldStringValue(id panel) {
    return ((id (*)(id, SEL))objc_msgSend)(panel, sel_registerName("nameFieldStringValue"));
}

void NSSavePanel_setDirectoryURL(id panel, id url) {
    ((void (*)(id, SEL, id))objc_msgSend)(panel, sel_registerName("setDirectoryURL:"), url);
}

NSModalResponse NSSavePanel_runModal(id panel) {
    return ((NSModalResponse (*)(id, SEL))objc_msgSend)(panel, sel_registerName("runModal"));
}

id NSSavePanel_URL(id panel) {
    return ((id (*)(id, SEL))objc_msgSend)(panel, sel_registerName("URL"));
}
