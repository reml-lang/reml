#include "libcocoa/appkit/open_panel.h"
#include "libcocoa/panels.h"

bool libcocoa_file_panel_set_open_selection(libcocoa_ref panel, libcocoa_open_panel_selection selection)
{
    id native = (id)panel;
    if (selection < LIBCOCOA_OPEN_PANEL_FILES || selection > LIBCOCOA_OPEN_PANEL_FILES_AND_DIRECTORIES ||
        !((BOOL (*)(id, SEL, Class))objc_msgSend)(native, sel_registerName("isKindOfClass:"),
            objc_getClass("NSOpenPanel"))) {
        return false;
    }
    if (selection != LIBCOCOA_OPEN_PANEL_FILES) NSOpenPanel_setCanChooseDirectories(native, YES);
    NSOpenPanel_setCanChooseFiles(native, selection != LIBCOCOA_OPEN_PANEL_DIRECTORIES);
    if (selection == LIBCOCOA_OPEN_PANEL_FILES) NSOpenPanel_setCanChooseDirectories(native, NO);
    return true;
}

id NSOpenPanel_openPanel(void) {
    return ((id (*)(id, SEL))objc_msgSend)((id)objc_getClass("NSOpenPanel"), sel_registerName("openPanel"));
}

void NSOpenPanel_setCanChooseFiles(id panel, BOOL allowed) {
    ((void (*)(id, SEL, BOOL))objc_msgSend)(panel, sel_registerName("setCanChooseFiles:"), allowed);
}

void NSOpenPanel_setCanChooseDirectories(id panel, BOOL allowed) {
    ((void (*)(id, SEL, BOOL))objc_msgSend)(panel, sel_registerName("setCanChooseDirectories:"), allowed);
}

void NSOpenPanel_setAllowsMultipleSelection(id panel, BOOL allowed) {
    ((void (*)(id, SEL, BOOL))objc_msgSend)(panel, sel_registerName("setAllowsMultipleSelection:"), allowed);
}
