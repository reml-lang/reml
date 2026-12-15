#include <libcocoa/libcocoa.h>

#include <stdio.h>
#include <stdlib.h>

static void applicationDidFinishLaunching(id app, void* context) {
    (void)context;
    puts("Application finished launching.");
    NSApplication_setDidFinishLaunchingCallback(app, NULL, NULL);
}

static void windowWillClose(id window, void* context) {
    (void)context;
    puts("Window will close.");
    NSWindow_setWillCloseCallback(window, NULL, NULL);
}

int main(void) {
    id pool = NSAutoreleasePool_new();
    
    id app = NSApplication_sharedApplication();
    NSApplication_setActivationPolicy(app, NSApplicationActivationPolicyRegular);
    
    id mainMenu = NSMenu_createApplicationMenu("Minimal Window");
    NSApplication_setMainMenu(app, mainMenu);
    ObjC_release(mainMenu);

    if (!NSApplication_setDidFinishLaunchingCallback(app, applicationDidFinishLaunching, NULL)) {
        fputs("Could not register the launch callback.\n", stderr);
        NSAutoreleasePool_drain(pool);
        return EXIT_FAILURE;
    }
    NSApplication_finishLaunching(app);
    
    CGRect rect = CGRectMake(300, 300, 400, 200);
    
    id window = NSWindow_alloc();
    window = NSWindow_initWithContentRect(window, rect, 
        NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskResizable, 
        NSBackingStoreBuffered, NO);

    if (!NSWindow_setWillCloseCallback(window, windowWillClose, NULL)) {
        fputs("Could not register the window close callback.\n", stderr);
        NSWindow_close(window);
        NSApplication_setDidFinishLaunchingCallback(app, NULL, NULL);
        NSAutoreleasePool_drain(pool);
        return EXIT_FAILURE;
    }

    id titleString = NSString_stringWithUTF8String("Minimal Window Test");
    NSWindow_setTitle(window, titleString);
    
    NSWindow_makeKeyAndOrderFront(window, nil);
    NSApplication_activateIgnoringOtherApps(app, YES);
    
    NSApplication_run(app);

    NSApplication_setDidFinishLaunchingCallback(app, NULL, NULL);
    NSAutoreleasePool_drain(pool);
    return EXIT_SUCCESS;
}
