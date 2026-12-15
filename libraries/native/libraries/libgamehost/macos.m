#import "gamehost.h"
#import <AppKit/AppKit.h>
#import <GameController/GameController.h>
#import <QuartzCore/QuartzCore.h>

enum { CAPACITY = 256 };
@interface RemlGameHost : NSObject {
    gh_event _events[CAPACITY];
    unsigned _head, _count;
    uint32_t _device;
    NSMapTable<GCControllerButtonInput *, id> *_handlers;
}
@property(nonatomic, weak) NSWindow *window;
@property(nonatomic) gh_notify notify;
@property(nonatomic) void *data;
@property(nonatomic, strong) CADisplayLink *link API_AVAILABLE(macos(14.0));
@property(nonatomic) BOOL ready;
@property(nonatomic) BOOL active;
- (void)attach:(GCController *)pad;
- (void)shutdown;
- (BOOL)next:(gh_event *)out;
@end

@implementation RemlGameHost {
    NSMapTable<GCController *, NSNumber *> *_ids;
}
- (instancetype)init {
    self = [super init];
    if (self) {
        _ids = [NSMapTable strongToStrongObjectsMapTable];
        _handlers = [NSMapTable strongToStrongObjectsMapTable];
        _active = YES;
    }
    return self;
}
- (void)tick:(id)sender {
    (void)sender;
    if (!self.ready && self.active) {
        self.ready = YES;
        self.notify(self.data);
    }
}
- (void)enqueue:(gh_event)event {
    if (!_active) return;
    if (_count == CAPACITY) {
        _head = 0;
        _count = 1;
        _events[0] = (gh_event){.kind = GH_LOST};
    }
    _events[(_head + _count++) % CAPACITY] = event;
    if (_count == 1) self.notify(self.data);
}
- (BOOL)next:(gh_event *)out {
    if (!_count) return NO;
    *out = _events[_head];
    _head = (_head + 1) % CAPACITY;
    --_count;
    return YES;
}
- (void)attach:(GCController *)pad {
    GCExtendedGamepad *p = pad.extendedGamepad;
    if (!p || [_ids objectForKey:pad] || _device == UINT32_MAX) return;
    uint32_t device = ++_device;
    [_ids setObject:@(device) forKey:pad];
    __weak RemlGameHost *owner = self;
    __weak GCController *source = pad;
    NSArray *buttons = @[p.buttonA, p.buttonB, p.dpad.left, p.dpad.right, p.dpad.up, p.dpad.down];
    uint16_t index = 0;
    for (GCControllerButtonInput *button in buttons) {
        uint16_t code = ++index;
        if (button.pressedChangedHandler) continue;
        GCControllerButtonValueChangedHandler handler = ^(GCControllerButtonInput *b, float value, BOOL down) {
            (void)b;
            (void)value;
            dispatch_async(dispatch_get_main_queue(), ^{
                RemlGameHost *host = owner;
                GCController *controller = source;
                if (host && controller && [host->_ids objectForKey:controller].unsignedIntValue == device)
                    [host enqueue:(gh_event){device, code, GH_BUTTON, down}];
            });
        };
        button.pressedChangedHandler = handler;
        [_handlers setObject:handler forKey:button];
    }
}
- (void)detach:(GCController *)pad {
    NSNumber *number = [_ids objectForKey:pad];
    if (!number) return;
    [_ids removeObjectForKey:pad];
    GCExtendedGamepad *p = pad.extendedGamepad;
    if (p) {
        for (GCControllerButtonInput *button in @[p.buttonA,p.buttonB,p.dpad.left,p.dpad.right,p.dpad.up,p.dpad.down]) {
            if (button.pressedChangedHandler == [_handlers objectForKey:button])
                button.pressedChangedHandler = nil;
            [_handlers removeObjectForKey:button];
        }
    }
    [self enqueue:(gh_event){.device = number.unsignedIntValue, .kind = GH_DISCONNECT}];
}
- (void)connected:(NSNotification *)note { [self attach:note.object]; }
- (void)disconnected:(NSNotification *)note { [self detach:note.object]; }
- (void)shutdown {
    _active = NO;
    [[NSNotificationCenter defaultCenter] removeObserver:self];
    if (@available(macOS 14.0, *)) [self.link invalidate];
    for (GCController *pad in _ids.keyEnumerator.allObjects) [self detach:pad];
}
@end

static RemlGameHost *session(gh_session *s) { return (__bridge RemlGameHost *)s; }
gh_session *gh_open(void *window, gh_notify notify, void *data) {
    if (!window || !notify || !NSThread.isMainThread) return NULL;
    if (@available(macOS 14.0, *)) {
        RemlGameHost *host = [RemlGameHost new];
        host.window = (__bridge NSWindow *)window;
        host.notify = notify;
        host.data = data;
        host.link = [host.window displayLinkWithTarget:host selector:@selector(tick:)];
        if (!host.link) return NULL;
        [host.link addToRunLoop:NSRunLoop.mainRunLoop forMode:NSRunLoopCommonModes];
        NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
        [center addObserver:host selector:@selector(connected:) name:GCControllerDidConnectNotification object:nil];
        [center addObserver:host selector:@selector(disconnected:) name:GCControllerDidDisconnectNotification object:nil];
        for (GCController *pad in GCController.controllers) [host attach:pad];
        return (__bridge_retained void *)host;
    }
    return NULL;
}
void gh_release(gh_session *s) {
    RemlGameHost *host = (__bridge_transfer RemlGameHost *)s;
    [host shutdown];
}
void gh_pause(gh_session *s, bool paused) {
    if (@available(macOS 14.0, *)) session(s).link.paused = paused;
    if (paused) session(s).ready = NO;
}
bool gh_ready(gh_session *s) {
    BOOL ready = session(s).ready;
    session(s).ready = NO;
    return ready;
}
bool gh_fullscreen(gh_session *s) {
    return (session(s).window.styleMask & NSWindowStyleMaskFullScreen) != 0;
}
bool gh_next(gh_session *s, gh_event *out) { return [session(s) next:out]; }

gh_sound *gh_sound_create(const uint8_t *bytes, size_t count) {
    if (!bytes || !count || !NSThread.isMainThread) return NULL;
    NSData *data = [NSData dataWithBytes:bytes length:count];
    return (__bridge_retained void *)[[NSSound alloc] initWithData:data];
}
bool gh_sound_play(gh_sound *s) { return [(__bridge NSSound *)s play]; }
bool gh_sound_pause(gh_sound *s) { return [(__bridge NSSound *)s pause]; }
bool gh_sound_resume(gh_sound *s) { return [(__bridge NSSound *)s resume]; }
void gh_sound_release(gh_sound *s) { [(__bridge_transfer NSSound *)s stop]; }
