#import <AppKit/AppKit.h>
#import <GameController/GameController.h>
#import <gamehost.h>
#include <stdio.h>

static void wake(void *data) { ++*(unsigned *)data; }
static gh_event receive(gh_session *s) {
    gh_event event = {0};
    NSDate *limit = [NSDate dateWithTimeIntervalSinceNow:1];
    while (!gh_next(s, &event) && limit.timeIntervalSinceNow > 0) {
        [NSRunLoop.mainRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.005]];
    }
    return event;
}
#define CHECK(x) do { if (!(x)) { fprintf(stderr, "ゲームパッド試験の失敗 %d行\n", __LINE__); return 1; } } while (0)
int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        NSWindow *window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0,0,120,90)
            styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
        unsigned calls = 0;
        gh_session *s = gh_open((__bridge void *)window, wake, &calls);
        CHECK(s);
        gh_pause(s, true);
        GCController *pad = [GCController controllerWithExtendedGamepad];
        NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
        [center postNotificationName:GCControllerDidConnectNotification object:pad];
        [pad.extendedGamepad.buttonA setValue:1];
        gh_event press = receive(s);
        CHECK(press.device && press.kind == GH_BUTTON && press.button == GH_CONFIRM && press.down);
        [pad.extendedGamepad.buttonA setValue:0];
        gh_event release = receive(s);
        CHECK(release.device == press.device && release.button == GH_CONFIRM && !release.down);
        [center postNotificationName:GCControllerDidDisconnectNotification object:pad];
        gh_event lost = receive(s);
        CHECK(lost.device == press.device && lost.kind == GH_DISCONNECT && calls >= 3);
        CHECK(!pad.extendedGamepad.buttonA.pressedChangedHandler);
        [center postNotificationName:GCControllerDidConnectNotification object:pad];
        [pad.extendedGamepad.buttonA setValue:1];
        gh_event again = receive(s);
        CHECK(again.device && again.device != press.device && again.down);
        gh_release(s);
        CHECK(!pad.extendedGamepad.buttonA.pressedChangedHandler);
        puts("仮想パッドの押下・解放・切断・再接続・破棄を確認");
    }
    return 0;
}
