#include <libcocoa/libcocoa.h>

#include <stdio.h>
#include <stdlib.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

typedef struct {
    id sender;
    unsigned calls;
    BOOL removed;
    id observer;
} CallbackRecord;

static const char launchNotification[] = "NSApplicationDidFinishLaunchingNotification";
static const char terminateNotification[] = "NSApplicationWillTerminateNotification";
static CallbackRecord delegateTermination;

static void recordCallback(id sender, void* context) {
    CallbackRecord* record = context;
    record->sender = sender;
    ++record->calls;
}

static void recordLaunchAndRemove(id app, void* context) {
    CallbackRecord* record = context;
    recordCallback(app, context);
    record->removed = NSApplication_setDidFinishLaunchingCallback(app, NULL, NULL);
}

static void recordTerminationAndRemove(id app, void* context) {
    CallbackRecord* record = context;
    recordCallback(app, context);
    NSApplication_removeWillTerminateObserver(record->observer);
    record->observer = nil;
}

static void recordDelegateTermination(id self, SEL command, id notification) {
    (void)self;
    (void)command;
    id app = ((id (*)(id, SEL))objc_msgSend)(notification, ObjC_selRegisterName("object"));
    recordCallback(app, &delegateTermination);
}

static void postApplicationNotification(const char* notification, id sender) {
    Class notificationCenter = ObjC_getClass("NSNotificationCenter");
    id center = ((id (*)(id, SEL))objc_msgSend)((id)notificationCenter, ObjC_selRegisterName("defaultCenter"));
    id name = NSString_stringWithUTF8String(notification);
    SEL post = ObjC_selRegisterName("postNotificationName:object:");
    ((void (*)(id, SEL, id, id))objc_msgSend)(center, post, name, sender);
}

static int testTerminationObservers(id app, id delegate) {
    CHECK(NSApplication_addWillTerminateObserver(nil, recordCallback, NULL) == nil);
    CHECK(NSApplication_addWillTerminateObserver(app, NULL, NULL) == nil);
    NSApplication_removeWillTerminateObserver(nil);

    CallbackRecord persistent = {0};
    CallbackRecord oneShot = {0};
    CallbackRecord removed = {0};
    id registrationPool = NSAutoreleasePool_new();
    id observer = NSApplication_addWillTerminateObserver(app, recordCallback, &persistent);
    oneShot.observer = NSApplication_addWillTerminateObserver(app, recordTerminationAndRemove, &oneShot);
    id removedObserver = NSApplication_addWillTerminateObserver(app, recordCallback, &removed);
    CHECK(observer != nil && oneShot.observer != nil && removedObserver != nil);
    NSAutoreleasePool_drain(registrationPool);
    NSApplication_removeWillTerminateObserver(removedObserver);

    postApplicationNotification(launchNotification, app);
    postApplicationNotification(terminateNotification, delegate);
    CHECK(persistent.calls == 0 && oneShot.calls == 0 && removed.calls == 0);

    postApplicationNotification(terminateNotification, app);
    CHECK(persistent.calls == 1 && persistent.sender == app);
    CHECK(oneShot.calls == 1 && oneShot.sender == app && oneShot.observer == nil);
    CHECK(removed.calls == 0);
    CHECK(delegateTermination.calls == 1 && delegateTermination.sender == app);

    postApplicationNotification(terminateNotification, app);
    CHECK(persistent.calls == 2 && oneShot.calls == 1);
    NSApplication_removeWillTerminateObserver(observer);
    postApplicationNotification(terminateNotification, app);
    CHECK(persistent.calls == 2 && oneShot.calls == 1 && removed.calls == 0);
    CHECK(delegateTermination.calls == 3);
    CHECK(((id (*)(id, SEL))objc_msgSend)(app, ObjC_selRegisterName("delegate")) == delegate);
    return EXIT_SUCCESS;
}

static id createWindow(void) {
    id window = NSWindow_initWithContentRect(NSWindow_alloc(), CGRectMake(0, 0, 200, 120),
        NSWindowStyleMaskTitled | NSWindowStyleMaskClosable, NSBackingStoreBuffered, NO);
    ((void (*)(id, SEL, BOOL))objc_msgSend)(window, ObjC_selRegisterName("setReleasedWhenClosed:"), NO);
    return window;
}

int main(void) {
    id pool = NSAutoreleasePool_new();
    CHECK(pool != nil);
    id app = NSApplication_sharedApplication();
    CHECK(app != nil);
    CHECK(!NSApplication_setDidFinishLaunchingCallback(nil, recordCallback, NULL));
    CHECK(!NSWindow_setWillCloseCallback(nil, recordCallback, NULL));

    CallbackRecord launch = {0};
    id registrationPool = NSAutoreleasePool_new();
    CHECK(NSApplication_setDidFinishLaunchingCallback(app, recordCallback, &launch));
    NSAutoreleasePool_drain(registrationPool);
    postApplicationNotification(terminateNotification, app);
    CHECK(launch.calls == 0);
    postApplicationNotification(launchNotification, app);
    CHECK(launch.calls == 1 && launch.sender == app);

    CallbackRecord replacement = {0};
    CHECK(NSApplication_setDidFinishLaunchingCallback(app, recordLaunchAndRemove, &replacement));
    postApplicationNotification(launchNotification, app);
    postApplicationNotification(launchNotification, app);
    CHECK(launch.calls == 1);
    CHECK(replacement.calls == 1 && replacement.sender == app && replacement.removed);

    Class delegateClass = ObjC_allocateClassPair(ObjC_getClass("NSObject"), "LibcocoaLifecycleTestDelegate", 0);
    CHECK(delegateClass != Nil);
    CHECK(class_addMethod(delegateClass, ObjC_selRegisterName("applicationWillTerminate:"),
        (IMP)recordDelegateTermination, "v@:@"));
    ObjC_registerClassPair(delegateClass);
    id external = ((id (*)(Class, SEL))objc_msgSend)(delegateClass, ObjC_selRegisterName("new"));
    CHECK(external != nil);
    CHECK(NSApplication_setDidFinishLaunchingCallback(app, recordCallback, &launch));
    SEL setDelegate = ObjC_selRegisterName("setDelegate:");
    ((void (*)(id, SEL, id))objc_msgSend)(app, setDelegate, external);
    CHECK(!NSApplication_setDidFinishLaunchingCallback(app, recordCallback, &launch));
    CHECK(NSApplication_setDidFinishLaunchingCallback(app, NULL, NULL));
    CHECK(((id (*)(id, SEL))objc_msgSend)(app, ObjC_selRegisterName("delegate")) == external);
    postApplicationNotification(launchNotification, app);
    CHECK(launch.calls == 1);
    CHECK(testTerminationObservers(app, external) == EXIT_SUCCESS);
    ((void (*)(id, SEL, id))objc_msgSend)(app, setDelegate, nil);
    ObjC_release(external);

    id firstWindow = createWindow();
    id secondWindow = createWindow();
    CHECK(firstWindow != nil && secondWindow != nil);
    CallbackRecord firstClose = {0};
    CallbackRecord secondClose = {0};
    CHECK(NSWindow_setWillCloseCallback(firstWindow, recordCallback, &firstClose));
    CHECK(NSWindow_setWillCloseCallback(secondWindow, recordCallback, &secondClose));
    NSWindow_close(firstWindow);
    CHECK(firstClose.calls == 1 && firstClose.sender == firstWindow);
    CHECK(secondClose.calls == 0);
    CHECK(NSWindow_setWillCloseCallback(secondWindow, NULL, NULL));
    NSWindow_close(secondWindow);
    CHECK(secondClose.calls == 0);
    CHECK(NSWindow_setWillCloseCallback(firstWindow, NULL, NULL));

    ObjC_release(secondWindow);
    ObjC_release(firstWindow);
    NSAutoreleasePool_drain(pool);
    return EXIT_SUCCESS;
}
