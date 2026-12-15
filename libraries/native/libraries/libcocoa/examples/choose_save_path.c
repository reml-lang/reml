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

    id panel = NSSavePanel_savePanel();
    id directory = argc > 1 ? NSString_stringWithUTF8String(argv[1]) : nil;
    id name = NSString_stringWithUTF8String(argc > 2 ? argv[2] : "libcocoa-example.txt");
    if (panel == nil || name == nil || (argc > 1 && directory == nil)) {
        fputs("Could not prepare a save panel with the requested directory and name.\n", stderr);
        NSAutoreleasePool_drain(pool);
        return EXIT_FAILURE;
    }
    if (directory != nil) {
        NSSavePanel_setDirectoryURL(panel, NSURL_fileURLWithPath(directory));
    }
    NSSavePanel_setNameFieldStringValue(panel, name);

    NSModalResponse response = NSSavePanel_runModal(panel);
    int status = EXIT_SUCCESS;
    if (response == NSModalResponseOK) {
        char path[PATH_MAX];
        if (NSURL_getFileSystemRepresentation(NSSavePanel_URL(panel), path, sizeof path)) {
            printf("Save destination: %s\n", path);
        } else {
            fputs("Could not read the selected destination.\n", stderr);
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
