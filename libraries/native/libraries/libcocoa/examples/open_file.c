#include <libcocoa/libcocoa.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char** argv) {
    id pool = NSAutoreleasePool_new();
    id app = NSApplication_sharedApplication();
    NSApplication_setActivationPolicy(app, NSApplicationActivationPolicyRegular);
    NSApplication_finishLaunching(app);
    NSApplication_activateIgnoringOtherApps(app, YES);

    id panel = NSOpenPanel_openPanel();
    if (panel == nil) {
        fputs("Could not create the open panel.\n", stderr);
        NSAutoreleasePool_drain(pool);
        return EXIT_FAILURE;
    }
    NSOpenPanel_setCanChooseFiles(panel, YES);
    NSOpenPanel_setCanChooseDirectories(panel, NO);
    NSOpenPanel_setAllowsMultipleSelection(panel, NO);
    if (argc > 1) {
        id path = NSString_stringWithUTF8String(argv[1]);
        if (path != nil) {
            NSSavePanel_setDirectoryURL(panel, NSURL_fileURLWithPath(path));
        }
    }

    int status = EXIT_SUCCESS;
    NSModalResponse response = NSSavePanel_runModal(panel);
    if (response == NSModalResponseOK) {
        char path[PATH_MAX];
        if (NSURL_getFileSystemRepresentation(NSSavePanel_URL(panel), path, sizeof path)) {
            printf("Selected: %s\n", path);
        } else {
            fputs("Could not read the selected path.\n", stderr);
            status = EXIT_FAILURE;
        }
    } else if (response == NSModalResponseCancel) {
        puts("Cancelled.");
    } else {
        fprintf(stderr, "Unexpected modal response: %ld\n", response);
        status = EXIT_FAILURE;
    }
    NSAutoreleasePool_drain(pool);
    return status;
}
