#include <libcocoa/libcocoa.h>

#include <stdio.h>
#include <stdlib.h>

static void delegateWillTerminate(id self, SEL command, id notification) {
    (void)self;
    (void)command;
    (void)notification;
    puts("Application delegate received the termination notification.");
    fflush(stdout);
}

static id createApplicationDelegate(void) {
    Class cls = ObjC_allocateClassPair(ObjC_getClass("NSObject"), "LibcocoaSimpleWindowDelegate", 0);
    if (cls == Nil) {
        return nil;
    }
    if (!class_addMethod(cls, ObjC_selRegisterName("applicationWillTerminate:"), (IMP)delegateWillTerminate, "v@:@")) {
        objc_disposeClassPair(cls);
        return nil;
    }
    ObjC_registerClassPair(cls);
    return ((id (*)(Class, SEL))objc_msgSend)(cls, ObjC_selRegisterName("new"));
}

static void observeTermination(id app, void* context) {
    (void)app;
    id* observer = context;
    NSApplication_removeWillTerminateObserver(*observer);
    *observer = nil;
    puts("C observer received the termination notification.");
    fflush(stdout);
}

int main(void) {
    id pool = NSAutoreleasePool_new();
    
    id app = NSApplication_sharedApplication();
    NSApplication_setActivationPolicy(app, NSApplicationActivationPolicyRegular);
    
    id mainMenu = NSMenu_createApplicationMenu("Simple Window");
    NSApplication_setMainMenu(app, mainMenu);
    ObjC_release(mainMenu);
    
    id delegate = createApplicationDelegate();
    SEL setDelegate = ObjC_selRegisterName("setDelegate:");
    ((void (*)(id, SEL, id))objc_msgSend)(app, setDelegate, delegate);
    id observer = NSApplication_addWillTerminateObserver(app, observeTermination, &observer);
    if (delegate == nil || observer == nil) {
        fputs("Could not set up application termination callbacks.\n", stderr);
        NSApplication_removeWillTerminateObserver(observer);
        ((void (*)(id, SEL, id))objc_msgSend)(app, setDelegate, nil);
        ObjC_release(delegate);
        NSAutoreleasePool_drain(pool);
        return EXIT_FAILURE;
    }
    NSApplication_finishLaunching(app);

    CGRect rect = CGRectMake(300, 300, 400, 200);
    
    id window = NSWindow_alloc();
    window = NSWindow_initWithContentRect(window, rect, 
        NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskResizable, 
        NSBackingStoreBuffered, NO);
    
    id titleString = NSString_stringWithUTF8String("libcocoa Simple Window");
    NSWindow_setTitle(window, titleString);
    
    NSWindow_makeKeyAndOrderFront(window, nil);
    NSApplication_activateIgnoringOtherApps(app, YES);
    
    NSApplication_run(app);
    NSApplication_removeWillTerminateObserver(observer);
    ((void (*)(id, SEL, id))objc_msgSend)(app, setDelegate, nil);
    ObjC_release(delegate);
    NSAutoreleasePool_drain(pool);
    return EXIT_SUCCESS;
}
