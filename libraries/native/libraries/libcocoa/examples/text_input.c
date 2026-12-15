#include <libcocoa/libcocoa.h>
#include <libcocoa/interface.h>
#include <stdio.h>
#include <stdlib.h>

static id input;

static void printInput(id self, SEL command, id sender) {
    (void)self;
    (void)command;
    (void)sender;
    const char* text = NSString_UTF8String(NSControl_stringValue(input));
    if (text != NULL) {
        printf("Input: %s\n", text);
        fflush(stdout);
    }
}

int main(void) {
    id pool = NSAutoreleasePool_new();
    id app = NSApplication_sharedApplication();
    NSApplication_setActivationPolicy(app, NSApplicationActivationPolicyRegular);
    id menu = NSMenu_createApplicationMenu("Text Input");
    NSApplication_setMainMenu(app, menu);
    ObjC_release(menu);
    NSApplication_finishLaunching(app);

    id label = NSTextField_labelWithString(NSString_stringWithUTF8String("Enter text"));
    input = NSTextField_textFieldWithString(NSString_stringWithUTF8String(""));
    id row = NSStackView_create();
    if (label == nil || input == nil || row == nil) {
        fputs("Could not create the text controls or stack. macOS 10.12 or later is required.\n", stderr);
        ObjC_release(row);
        NSAutoreleasePool_drain(pool);
        return EXIT_FAILURE;
    }

    id window = NSWindow_initWithContentRect(NSWindow_alloc(), CGRectMake(300, 300, 340, 100),
        NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskResizable,
        NSBackingStoreBuffered, NO);
    NSWindow_setTitle(window, NSString_stringWithUTF8String("Text Input"));

    id button = NSButton_initWithFrame(NSButton_alloc(), CGRectZero);
    NSButton_setTitle(button, NSString_stringWithUTF8String("Print"));
    NSButton_setBezelStyle(button, NSBezelStyleRounded);
    Class targetClass = ObjC_allocateClassPair(ObjC_getClass("NSObject"), "LibcocoaTextInputTarget", 0);
    SEL action = ObjC_selRegisterName("printInput:");
    ObjC_classAddMethod(targetClass, action, (IMP)printInput, "v@:@");
    ObjC_registerClassPair(targetClass);
    id target = ((id (*)(id, SEL))objc_msgSend)((id)targetClass, ObjC_selRegisterName("new"));
    NSButton_setTarget(button, target);
    NSButton_setAction(button, action);
    NSStackView_setOrientation(row, NSUserInterfaceLayoutOrientationHorizontal);
    NSStackView_setSpacing(row, 8);
    NSStackView_addArrangedSubview(row, input);
    NSStackView_addArrangedSubview(row, button);
    libcocoa_window_layout((libcocoa_ref)window, (libcocoa_ref)label, (libcocoa_ref)row, 20, 8);
    ObjC_release(button);
    ObjC_release(row);

    NSWindow_makeKeyAndOrderFront(window, nil);
    NSApplication_activateIgnoringOtherApps(app, YES);
    NSApplication_run(app);
    ObjC_release(target);
    NSAutoreleasePool_drain(pool);
    return EXIT_SUCCESS;
}
