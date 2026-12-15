#include <libcocoa/libcocoa.h>
#include <libcocoa/panels.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

static BOOL getFlag(id panel, const char* selector) {
    return ((BOOL (*)(id, SEL))objc_msgSend)(panel, ObjC_selRegisterName(selector));
}

int main(void) {
    id pool = NSAutoreleasePool_new();
    CHECK(NSApplication_sharedApplication() != nil);

    const char expected[] = "/libcocoa/example file.txt";
    char path[sizeof expected];
    id url = NSURL_fileURLWithPath(NSString_stringWithUTF8String(expected));
    CHECK(url != nil);
    CHECK(NSURL_getFileSystemRepresentation(url, path, sizeof path));
    CHECK(strcmp(path, expected) == 0);
    char small[sizeof expected - 1] = "sentinel";
    CHECK(!NSURL_getFileSystemRepresentation(url, small, sizeof small));
    CHECK(strcmp(small, "sentinel") == 0);
    CHECK(!NSURL_getFileSystemRepresentation(url, path, 0));
    CHECK(!NSURL_getFileSystemRepresentation(url, NULL, sizeof path));
    CHECK(!NSURL_getFileSystemRepresentation(nil, path, sizeof path));

    id panel = NSOpenPanel_openPanel();
    CHECK(panel != nil);
    NSOpenPanel_setCanChooseFiles(panel, NO);
    NSOpenPanel_setCanChooseDirectories(panel, YES);
    NSOpenPanel_setAllowsMultipleSelection(panel, YES);
    CHECK(!getFlag(panel, "canChooseFiles"));
    CHECK(getFlag(panel, "canChooseDirectories"));
    CHECK(getFlag(panel, "allowsMultipleSelection"));
    NSOpenPanel_setCanChooseFiles(panel, YES);
    NSOpenPanel_setCanChooseDirectories(panel, NO);
    NSOpenPanel_setAllowsMultipleSelection(panel, NO);
    CHECK(getFlag(panel, "canChooseFiles"));
    CHECK(!getFlag(panel, "canChooseDirectories"));
    CHECK(!getFlag(panel, "allowsMultipleSelection"));

    CHECK(!libcocoa_file_panel_set_open_selection(NULL, LIBCOCOA_OPEN_PANEL_DIRECTORIES));
    CHECK(libcocoa_file_panel_set_open_selection((libcocoa_ref)panel, LIBCOCOA_OPEN_PANEL_DIRECTORIES));
    CHECK(!getFlag(panel, "canChooseFiles") && getFlag(panel, "canChooseDirectories"));
    CHECK(!libcocoa_file_panel_set_open_selection((libcocoa_ref)panel, (libcocoa_open_panel_selection)99));
    CHECK(!getFlag(panel, "canChooseFiles") && getFlag(panel, "canChooseDirectories"));
    CHECK(libcocoa_file_panel_set_open_selection((libcocoa_ref)panel, LIBCOCOA_OPEN_PANEL_FILES_AND_DIRECTORIES));
    CHECK(getFlag(panel, "canChooseFiles") && getFlag(panel, "canChooseDirectories"));
    CHECK(libcocoa_file_panel_set_open_selection((libcocoa_ref)panel, LIBCOCOA_OPEN_PANEL_FILES));
    CHECK(getFlag(panel, "canChooseFiles") && !getFlag(panel, "canChooseDirectories"));

    CHECK(!libcocoa_file_panel_set_shows_hidden_files(NULL, true));
    CHECK(!libcocoa_file_panel_set_shows_hidden_files((libcocoa_ref)url, true));
    CHECK(libcocoa_file_panel_set_shows_hidden_files((libcocoa_ref)panel, true));
    CHECK(getFlag(panel, "showsHiddenFiles"));
    CHECK(libcocoa_file_panel_set_shows_hidden_files((libcocoa_ref)panel, false));
    CHECK(!getFlag(panel, "showsHiddenFiles"));
    libcocoa_ref save = libcocoa_file_panel(false, false);
    CHECK(save && !libcocoa_file_panel_set_open_selection(save, LIBCOCOA_OPEN_PANEL_DIRECTORIES));
    CHECK(save && libcocoa_file_panel_set_shows_hidden_files(save, true));
    CHECK(getFlag((id)save, "showsHiddenFiles"));
    CHECK(libcocoa_file_panel_set_shows_hidden_files(save, false));
    CHECK(!getFlag((id)save, "showsHiddenFiles"));
    libcocoa_release(save);

    NSAutoreleasePool_drain(pool);
    return EXIT_SUCCESS;
}
