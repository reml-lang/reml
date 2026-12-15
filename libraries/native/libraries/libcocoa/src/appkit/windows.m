#import <QuartzCore/QuartzCore.h>
#import <AppKit/AppKit.h>

#include "libcocoa/windows.h"

@interface LibcocoaBorderlessPalette : NSWindow
@end

@implementation LibcocoaBorderlessPalette
- (BOOL)canBecomeKeyWindow { return YES; }
- (BOOL)canBecomeMainWindow { return NO; }
@end

@interface LibcocoaWindowDelegate : NSObject <NSWindowDelegate> {
@public
    libcocoa_close_request close_request;
    libcocoa_window_callback callback;
    void *context;
}
@end

@implementation LibcocoaWindowDelegate
- (BOOL)windowShouldClose:(NSWindow *)window
{
    (void)window;
    return context ? close_request(context) : NO;
}
- (void)notify:(libcocoa_window_event)event
{
    if (context) callback(context, event);
}
- (void)windowDidResize:(NSNotification *)note { (void)note; [self notify:LIBCOCOA_WINDOW_METRICS]; }
- (void)windowDidChangeBackingProperties:(NSNotification *)note
{
    (void)note;
    [self notify:LIBCOCOA_WINDOW_METRICS];
}
- (void)windowDidBecomeKey:(NSNotification *)note
{
    (void)note;
    [self notify:LIBCOCOA_WINDOW_FOCUS_GAINED];
}
- (void)windowDidResignKey:(NSNotification *)note
{
    (void)note;
    [self notify:LIBCOCOA_WINDOW_FOCUS_LOST];
}
- (void)windowDidMiniaturize:(NSNotification *)note
{
    (void)note;
    [self notify:LIBCOCOA_WINDOW_MINIMIZED];
}
- (void)windowDidDeminiaturize:(NSNotification *)note
{
    (void)note;
    [self notify:LIBCOCOA_WINDOW_RESTORED];
}
@end

bool libcocoa_application_initialize(void) { return NSApplication.sharedApplication != nil; }
bool libcocoa_application_ready(void) { return NSApp != nil; }

libcocoa_ref libcocoa_window_create(libcocoa_window_kind kind, double width, double height, const char *title)
{
    NSString *name = [NSString stringWithUTF8String:title];
    if (!name) {
        return NULL;
    }
    const NSRect bounds = NSMakeRect(0, 0, width, height);
    const NSWindowStyleMask style = NSWindowStyleMaskTitled | NSWindowStyleMaskClosable |
                                   NSWindowStyleMaskResizable;
    NSWindow *window;
    switch (kind) {
        case LIBCOCOA_WINDOW_BORDERLESS_PALETTE:
            window = [[LibcocoaBorderlessPalette alloc] initWithContentRect:bounds
                styleMask:NSWindowStyleMaskBorderless backing:NSBackingStoreBuffered defer:NO];
            window.level = NSFloatingWindowLevel;
            window.hasShadow = NO;
            window.colorSpace = NSColorSpace.sRGBColorSpace;
            break;
        case LIBCOCOA_WINDOW_PALETTE: {
            NSPanel *panel = [[NSPanel alloc] initWithContentRect:bounds styleMask:style
                backing:NSBackingStoreBuffered defer:NO];
            panel.floatingPanel = NO;
            panel.hidesOnDeactivate = NO;
            window = panel;
            break;
        }
        default:
            window = [[NSWindow alloc] initWithContentRect:bounds
                styleMask:style | NSWindowStyleMaskMiniaturizable backing:NSBackingStoreBuffered defer:NO];
            break;
    }
    if (kind != LIBCOCOA_WINDOW_STANDARD) {
        window.collectionBehavior = NSWindowCollectionBehaviorFullScreenAuxiliary;
        window.excludedFromWindowsMenu = YES;
    }
    window.releasedWhenClosed = NO;
    window.restorable = NO;
    window.tabbingMode = NSWindowTabbingModeDisallowed;
    window.title = name;
    return (__bridge_retained libcocoa_ref)window;
}

libcocoa_ref libcocoa_window_delegate(libcocoa_ref window, libcocoa_close_request close_request,
                                     libcocoa_window_callback callback, void *context)
{
    NSWindow *native = (__bridge NSWindow *)window;
    if (native.delegate) {
        return NULL;
    }
    LibcocoaWindowDelegate *delegate = [LibcocoaWindowDelegate new];
    if (!delegate) {
        return NULL;
    }
    delegate->close_request = close_request;
    delegate->callback = callback;
    delegate->context = context;
    native.delegate = delegate;
    return (__bridge_retained libcocoa_ref)delegate;
}

void libcocoa_window_clear_delegate(libcocoa_ref window, libcocoa_ref delegate)
{
    NSWindow *native = (__bridge NSWindow *)window;
    LibcocoaWindowDelegate *token = (__bridge LibcocoaWindowDelegate *)delegate;
    if (token) token->context = NULL;
    if (native.delegate == (__bridge id)delegate) {
        native.delegate = nil;
    }
    libcocoa_release(delegate);
}

libcocoa_ref libcocoa_window_observe(libcocoa_ref window, libcocoa_window_callback callback, void *context)
{
    NSArray<NSNotificationName> *names = @[NSWindowDidResizeNotification,
        NSWindowDidChangeBackingPropertiesNotification, NSWindowDidBecomeKeyNotification,
        NSWindowDidResignKeyNotification, NSWindowDidMiniaturizeNotification,
        NSWindowDidDeminiaturizeNotification, NSWindowWillCloseNotification];
    const libcocoa_window_event events[] = {LIBCOCOA_WINDOW_METRICS, LIBCOCOA_WINDOW_METRICS,
        LIBCOCOA_WINDOW_FOCUS_GAINED, LIBCOCOA_WINDOW_FOCUS_LOST,
        LIBCOCOA_WINDOW_MINIMIZED, LIBCOCOA_WINDOW_RESTORED, LIBCOCOA_WINDOW_WILL_CLOSE};
    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    NSMutableArray *tokens = [NSMutableArray arrayWithCapacity:names.count];
    for (NSUInteger i = 0; i < names.count; ++i) {
        const libcocoa_window_event event = events[i];
        id token = [center addObserverForName:names[i] object:(__bridge id)window queue:nil
            usingBlock:^(NSNotification *notification) {
                (void)notification;
                callback(context, event);
            }];
        [tokens addObject:token];
    }
    return (__bridge_retained libcocoa_ref)tokens;
}

void libcocoa_window_unobserve(libcocoa_ref observers)
{
    NSArray *tokens = (__bridge_transfer NSArray *)observers;
    for (id token in tokens) {
        [NSNotificationCenter.defaultCenter removeObserver:token];
    }
}

bool libcocoa_window_minimized(libcocoa_ref window) { return ((__bridge NSWindow *)window).miniaturized; }

void libcocoa_window_set_minimized(libcocoa_ref window, bool minimized)
{
    NSWindow *native = (__bridge NSWindow *)window;
    if (minimized) [native miniaturize:nil];
    else [native deminiaturize:nil];
}

bool libcocoa_window_zoomed(libcocoa_ref window)
{
    id native = (__bridge id)window;
    return [native isKindOfClass:NSWindow.class] && [native isZoomed];
}

bool libcocoa_window_set_zoomed(libcocoa_ref window, bool zoomed)
{
    NSWindow *native = (__bridge NSWindow *)window;
    if (![native isKindOfClass:NSWindow.class] || !native.visible || native.miniaturized ||
        native.attachedSheet || !(native.styleMask & NSWindowStyleMaskResizable) ||
        (native.styleMask & NSWindowStyleMaskFullScreen)) {
        return false;
    }
    if (native.zoomed != zoomed) [native zoom:nil];
    return native.zoomed == zoomed;
}

bool libcocoa_window_visible(libcocoa_ref window) { return ((__bridge NSWindow *)window).visible; }
bool libcocoa_window_is_key(libcocoa_ref window) { return ((__bridge NSWindow *)window).isKeyWindow; }

bool libcocoa_window_attachable(libcocoa_ref window)
{
    NSWindow *native = (__bridge NSWindow *)window;
    return !native.visible && !native.parentWindow && !native.releasedWhenClosed;
}

void libcocoa_window_set_opacity(libcocoa_ref window, double opacity)
{
    ((__bridge NSWindow *)window).alphaValue = opacity;
}

void libcocoa_window_present(libcocoa_ref window, libcocoa_ref parent, bool shown)
{
    NSWindow *native = (__bridge NSWindow *)window;
    if (shown) {
        NSWindow *owner = (__bridge NSWindow *)parent;
        if (owner && native.parentWindow != owner) {
            [owner addChildWindow:native ordered:NSWindowAbove];
        }
        [native orderFront:nil];
    } else {
        [native.parentWindow removeChildWindow:native];
        [native orderOut:nil];
    }
}

void libcocoa_window_detach(libcocoa_ref window)
{
    NSWindow *native = (__bridge NSWindow *)window;
    [native.parentWindow removeChildWindow:native];
}

void libcocoa_window_request_close(libcocoa_ref window) { [(__bridge NSWindow *)window performClose:nil]; }
void libcocoa_window_close(libcocoa_ref window) { [(__bridge NSWindow *)window close]; }
void libcocoa_window_focus(libcocoa_ref window) { [(__bridge NSWindow *)window makeKeyAndOrderFront:nil]; }

void libcocoa_window_offset(libcocoa_ref window, double x, double y)
{
    NSWindow *native = (__bridge NSWindow *)window;
    const NSPoint origin = native.frame.origin;
    [native setFrameOrigin:NSMakePoint(origin.x + x, origin.y + y)];
}

long libcocoa_window_set_floating_level(libcocoa_ref window, long offset)
{
    NSWindow *native = (__bridge NSWindow *)window;
    native.level = NSFloatingWindowLevel + offset;
    return native.level;
}

void libcocoa_window_size(libcocoa_ref window, double width, double height)
{
    [(__bridge NSWindow *)window setContentSize:NSMakeSize(width, height)];
}

void libcocoa_window_content_origin(libcocoa_ref window, double x, double y)
{
    NSWindow *native = (__bridge NSWindow *)window;
    NSRect content = [native contentRectForFrameRect:native.frame];
    content.origin = NSMakePoint(x, y);
    [native setFrameOrigin:[native frameRectForContentRect:content].origin];
}

libcocoa_window_metrics libcocoa_window_get_metrics(libcocoa_ref window)
{
    NSWindow *native = (__bridge NSWindow *)window;
    NSView *view = native.contentView;
    const NSRect bounds = view.bounds;
    const NSRect pixels = [view convertRectToBacking:bounds];
    return (libcocoa_window_metrics){NSWidth(bounds), NSHeight(bounds), NSWidth(pixels),
                                    NSHeight(pixels), native.backingScaleFactor};
}

libcocoa_ref libcocoa_window_parent(libcocoa_ref window)
{
    return (__bridge libcocoa_ref)((__bridge NSWindow *)window).parentWindow;
}

libcocoa_ref libcocoa_window_content(libcocoa_ref window)
{
    return (__bridge libcocoa_ref)((__bridge NSWindow *)window).contentView;
}

bool libcocoa_window_flush_display(libcocoa_ref ref)
{
    id window = (__bridge id)ref;
    if (!NSThread.isMainThread || ![window isKindOfClass:NSWindow.class]) return false;
    [(NSWindow *)window displayIfNeeded];
    [CATransaction flush];
    return true;
}

bool libcocoa_window_send_event(libcocoa_ref ref, libcocoa_ref event)
{
    id window = (__bridge id)ref;
    id native = (__bridge id)event;
    if (!NSThread.isMainThread || ![window isKindOfClass:NSWindow.class] ||
        ![native isKindOfClass:NSEvent.class]) return false;
    [(NSWindow *)window sendEvent:native];
    return true;
}

libcocoa_ref libcocoa_mouse_button_event(libcocoa_ref ref, double x, double y, bool down)
{
    id window = (__bridge id)ref;
    if (!NSThread.isMainThread || ![window isKindOfClass:NSWindow.class]) return NULL;
    NSView *content = ((NSWindow *)window).contentView;
    const NSPoint local = NSMakePoint(x, content.isFlipped ? y : NSHeight(content.bounds) - y);
    return (__bridge_retained libcocoa_ref)[NSEvent
        mouseEventWithType:down ? NSEventTypeLeftMouseDown : NSEventTypeLeftMouseUp
                  location:[content convertPoint:local toView:nil] modifierFlags:0 timestamp:0
              windowNumber:((NSWindow *)window).windowNumber context:nil eventNumber:0 clickCount:1 pressure:down];
}
