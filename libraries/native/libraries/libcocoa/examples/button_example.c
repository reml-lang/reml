#include <libcocoa/libcocoa.h>

static void buttonClicked(id self, SEL command, id sender) {
    (void)self;
    (void)command;
    (void)sender;

    id pool = NSAutoreleasePool_new();
    
    id alert = NSAlert_init(NSAlert_alloc());
    NSAlert_setAlertStyle(alert, NSAlertStyleWarning);
    id messageText = NSString_stringWithUTF8String("Confirmation");
    id informativeText = NSString_stringWithUTF8String("Button was clicked!");
    id okButtonTitle = NSString_stringWithUTF8String("OK");
    NSAlert_setMessageText(alert, messageText);
    NSAlert_setInformativeText(alert, informativeText);
    NSAlert_addButtonWithTitle(alert, okButtonTitle);
    NSAlert_runModal(alert);
    NSAlert_release(alert);
    
    NSAutoreleasePool_drain(pool);
}

int main(void) {
    id pool = NSAutoreleasePool_new();
    
    id app = NSApplication_sharedApplication();
    NSApplication_setActivationPolicy(app, NSApplicationActivationPolicyRegular);
    
    id mainMenu = NSMenu_createApplicationMenu("Button Example");
    NSApplication_setMainMenu(app, mainMenu);
    ObjC_release(mainMenu);
    
    NSApplication_finishLaunching(app);
    
    CGRect rect = CGRectMake(300, 300, 400, 200);
    
    id window = NSWindow_alloc();
    window = NSWindow_initWithContentRect(window, rect, 
        NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskResizable, 
        NSBackingStoreBuffered, NO);
    
    id titleString = NSString_stringWithUTF8String("libcocoa Button Example");
    NSWindow_setTitle(window, titleString);
    
    NSWindow_makeKeyAndOrderFront(window, nil);
    NSApplication_activateIgnoringOtherApps(app, YES);
    
    CGRect buttonRect = CGRectMake(150, 80, 100, 40);
    
    id button = NSButton_initWithFrame(NSButton_alloc(), buttonRect);
    
    id buttonTitle = NSString_stringWithUTF8String("Click Me");
    NSButton_setTitle(button, buttonTitle);
    NSButton_setBezelStyle(button, NSBezelStyleRounded);
    
    Class handlerClass = ObjC_allocateClassPair(ObjC_getClass("NSObject"), "MyButtonHandler", 0);
    SEL action = ObjC_selRegisterName("buttonClicked:");
    ObjC_classAddMethod(handlerClass, action, (IMP)buttonClicked, "v@:@");
    ObjC_registerClassPair(handlerClass);
    id handler = ((id (*)(id, SEL))objc_msgSend)((id)handlerClass, ObjC_selRegisterName("new"));
    NSButton_setTarget(button, handler);
    NSButton_setAction(button, action);
    
    id contentView = NSWindow_contentView(window);
    NSView_addSubview(contentView, button);
    ObjC_release(button);
    
    NSApplication_run(app);

    ObjC_release(handler);
    NSAutoreleasePool_drain(pool);
    return 0;
}
