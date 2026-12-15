#import "libcocoa/appkit/text_input_client.h"
#include "libcocoa/input_view.h"

#include <math.h>

static unsigned input_modifiers(NSEventModifierFlags flags)
{
    unsigned result = 0;
    if (flags & NSEventModifierFlagShift) result |= LIBCOCOA_MODIFIER_SHIFT;
    if (flags & NSEventModifierFlagControl) result |= LIBCOCOA_MODIFIER_CONTROL;
    if (flags & NSEventModifierFlagOption) result |= LIBCOCOA_MODIFIER_OPTION;
    if (flags & NSEventModifierFlagCommand) result |= LIBCOCOA_MODIFIER_COMMAND;
    return result;
}

@interface LibcocoaInputView : NSView {
@public
    libcocoa_input_view_callbacks callbacks;
    libcocoa_key_release keyRelease;
    void *context;
    __weak LibcocoaTextInputClient *input;
    BOOL focused;
    NSData *areas; /* libcocoa_cursor_area values, or nil. */
    /* Zero while the system repeats keys. */
    NSTimeInterval repeatDelay, repeatInterval;
    BOOL keyFirst;     /* Keys are offered before the text input. */
    NSEvent *held;     /* The key being repeated. */
    NSTimer *repeater;
    BOOL repeating;    /* A repeated press is being delivered. */
}
- (void)updateFocus:(BOOL)responder;
- (void)stopRepeating;
@end

/* The right button, which the system also reports for a control-click. */
static BOOL secondary_event(NSEvent *event)
{
    return event.type == NSEventTypeRightMouseDown || event.type == NSEventTypeRightMouseDragged ||
           event.type == NSEventTypeRightMouseUp;
}

@implementation LibcocoaInputView
- (BOOL)isFlipped { return YES; }
- (BOOL)acceptsFirstResponder { return context != NULL; }
- (BOOL)acceptsFirstMouse:(NSEvent *)event { (void)event; return YES; }
- (NSTextInputContext *)inputContext { return input.textInputContext; }

- (void)updateFocus:(BOOL)responder
{
    const BOOL next = context && responder && self.window.isKeyWindow;
    if (next == focused) return;
    focused = next;
    if (!next) [self stopRepeating]; /* The release may go elsewhere. */
    if (context && callbacks.focus) callbacks.focus(context, next);
}

- (BOOL)becomeFirstResponder
{
    const BOOL accepted = [super becomeFirstResponder];
    if (accepted) [self updateFocus:YES];
    return accepted;
}

- (BOOL)resignFirstResponder
{
    const BOOL accepted = [super resignFirstResponder];
    if (accepted) {
        [self stopRepeating];
        [self updateFocus:NO];
    }
    return accepted;
}

- (void)windowKeyChanged:(NSNotification *)notification
{
    (void)notification;
    [self updateFocus:self.window.firstResponder == self];
}

- (void)viewDidMoveToWindow
{
    [super viewDidMoveToWindow];
    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    [center removeObserver:self];
    if (!context || !self.window) {
        [self stopRepeating];
        return;
    }
    /* A menu takes the release of a held key. */
    [center addObserver:self selector:@selector(menuOpened:) name:NSMenuDidBeginTrackingNotification object:nil];
    for (NSNotificationName name in @[NSWindowDidBecomeKeyNotification, NSWindowDidResignKeyNotification]) {
        [center addObserver:self selector:@selector(windowKeyChanged:) name:name object:self.window];
    }
}

- (BOOL)offerKey:(NSEvent *)event
{
    if (!context || !callbacks.key) return NO;
    NSString *characters = event.charactersIgnoringModifiers ?: @"";
    const libcocoa_input_key key = {event.keyCode, input_modifiers(event.modifierFlags),
                                    characters.UTF8String ?: "", event.isARepeat || repeating};
    return callbacks.key(context, &key);
}

- (BOOL)performKeyEquivalent:(NSEvent *)event
{
    if (self.window.firstResponder == self && event.type == NSEventTypeKeyDown && [self offerKey:event]) return YES;
    return [super performKeyEquivalent:event];
}

- (void)dispatchKey:(NSEvent *)event
{
    if (keyFirst && [self offerKey:event]) return;
    if (input && [input handleEvent:event]) return;
    if (keyFirst || ![self offerKey:event]) [super keyDown:event];
}

- (void)keyDown:(NSEvent *)event
{
    /* The release of a key held with Command is not reported, so those are left
     * to the system. */
    const BOOL ours = repeatDelay > 0 && !(event.modifierFlags & NSEventModifierFlagCommand);
    if (ours && event.isARepeat) return;
    [self stopRepeating];
    if (ours) {
        held = event;
        [self scheduleRepeat:repeatDelay];
    }
    [self dispatchKey:event];
}

- (void)scheduleRepeat:(NSTimeInterval)delay
{
    __weak LibcocoaInputView *view = self;
    repeater = [NSTimer scheduledTimerWithTimeInterval:delay repeats:NO block:^(NSTimer *timer) {
        (void)timer;
        [view repeatHeldKey];
    }];
}

- (void)repeatHeldKey
{
    if (!context || !held) return;
    /* A new press rather than a repeat, so that holding a letter does not open
     * the accent menu. */
    NSEvent *press = [NSEvent keyEventWithType:NSEventTypeKeyDown location:held.locationInWindow
        modifierFlags:held.modifierFlags timestamp:NSProcessInfo.processInfo.systemUptime
        windowNumber:held.windowNumber context:nil characters:held.characters
        charactersIgnoringModifiers:held.charactersIgnoringModifiers isARepeat:NO keyCode:held.keyCode];
    /* Scheduled first, as delivering the key may stop the repetition. */
    [self scheduleRepeat:repeatInterval];
    if (!press) return;
    repeating = YES;
    [self dispatchKey:press];
    repeating = NO;
}

- (void)stopRepeating
{
    [repeater invalidate];
    repeater = nil;
    held = nil;
}

- (void)keyUp:(NSEvent *)event
{
    if (held && event.keyCode == held.keyCode) [self stopRepeating];
    /* 解放を IME に再入力しない。文字列はコールバック中だけ有効。 */
    if (context && keyRelease) {
        NSString *characters = event.charactersIgnoringModifiers ?: @"";
        const libcocoa_input_key key = {event.keyCode, input_modifiers(event.modifierFlags),
                                        characters.UTF8String ?: "", false};
        keyRelease(context, &key);
        return;
    }
    [super keyUp:event];
}

- (void)flagsChanged:(NSEvent *)event
{
    [self stopRepeating];
    [super flagsChanged:event];
}

- (void)menuOpened:(NSNotification *)notification
{
    (void)notification;
    [self stopRepeating];
}

/* Key binding actions arrive here from the text input client. */
- (BOOL)tryToPerform:(SEL)action with:(id)object
{
    if (action && context && callbacks.command && callbacks.command(context, sel_getName(action))) return YES;
    return [super tryToPerform:action with:object];
}

/* Standard Edit menu items reach the first responder directly. */
- (void)perform:(const char *)name { if (context && callbacks.command) callbacks.command(context, name); }
- (void)selectAll:(id)sender { (void)sender; [self perform:"selectAll:"]; }
- (void)cut:(id)sender { (void)sender; [self perform:"cut:"]; }
- (void)copy:(id)sender { (void)sender; [self perform:"copy:"]; }
- (void)paste:(id)sender { (void)sender; [self perform:"paste:"]; }
- (void)undo:(id)sender { (void)sender; [self perform:"undo:"]; }
- (void)redo:(id)sender { (void)sender; [self perform:"redo:"]; }

- (void)pointer:(libcocoa_input_pointer_kind)kind event:(NSEvent *)event
{
    if (!context || !callbacks.pointer) return;
    const NSPoint point = [self convertPoint:event.locationInWindow fromView:nil];
    const libcocoa_input_pointer pointer = {kind, point.x, point.y, input_modifiers(event.modifierFlags),
        (int)event.clickCount,
        secondary_event(event) ? LIBCOCOA_INPUT_BUTTON_SECONDARY
        : event.buttonNumber == 2 ? LIBCOCOA_INPUT_BUTTON_MIDDLE : LIBCOCOA_INPUT_BUTTON_PRIMARY};
    callbacks.pointer(context, &pointer);
}

- (void)mouseDown:(NSEvent *)event
{
    if (!context) return;
    [self stopRepeating];
    [self.window makeFirstResponder:self];
    /* A control-click is a right click on a Mac. */
    if (event.modifierFlags & NSEventModifierFlagControl) {
        const NSPoint point = [self convertPoint:event.locationInWindow fromView:nil];
        if (callbacks.pointer) {
            const libcocoa_input_pointer pointer = {LIBCOCOA_INPUT_POINTER_DOWN, point.x, point.y,
                input_modifiers(event.modifierFlags & ~NSEventModifierFlagControl), 1,
                LIBCOCOA_INPUT_BUTTON_SECONDARY};
            callbacks.pointer(context, &pointer);
        }
        return;
    }
    if (input && [input handleEvent:event]) return;
    [self pointer:LIBCOCOA_INPUT_POINTER_DOWN event:event];
}

- (void)mouseDragged:(NSEvent *)event
{
    if (input && [input handleEvent:event]) return;
    [self pointer:LIBCOCOA_INPUT_POINTER_DRAG event:event];
}

- (void)mouseUp:(NSEvent *)event
{
    if (input && [input handleEvent:event]) return;
    [self pointer:LIBCOCOA_INPUT_POINTER_UP event:event];
}

/* The input method has no use for the middle button. */
- (void)otherMouseDown:(NSEvent *)event
{
    if (event.buttonNumber != 2) {
        [super otherMouseDown:event];
        return;
    }
    if (!context) return;
    [self stopRepeating];
    [self.window makeFirstResponder:self];
    [self pointer:LIBCOCOA_INPUT_POINTER_DOWN event:event];
}

- (void)otherMouseDragged:(NSEvent *)event
{
    if (event.buttonNumber != 2) [super otherMouseDragged:event];
    else [self pointer:LIBCOCOA_INPUT_POINTER_DRAG event:event];
}

- (void)otherMouseUp:(NSEvent *)event
{
    if (event.buttonNumber != 2) [super otherMouseUp:event];
    else [self pointer:LIBCOCOA_INPUT_POINTER_UP event:event];
}

/* The secondary button goes to the host, which may show its own menu. */
- (void)rightMouseDown:(NSEvent *)event
{
    if (!context) return;
    [self stopRepeating];
    [self.window makeFirstResponder:self];
    [self pointer:LIBCOCOA_INPUT_POINTER_DOWN event:event];
}

- (void)rightMouseDragged:(NSEvent *)event { [self pointer:LIBCOCOA_INPUT_POINTER_DRAG event:event]; }
- (void)rightMouseUp:(NSEvent *)event { [self pointer:LIBCOCOA_INPUT_POINTER_UP event:event]; }

- (void)scrollWheel:(NSEvent *)event
{
    if (!context || !callbacks.scroll) {
        [super scrollWheel:event];
        return;
    }
    const NSPoint point = [self convertPoint:event.locationInWindow fromView:nil];
    const libcocoa_input_scroll scroll = {point.x, point.y, event.scrollingDeltaX, event.scrollingDeltaY,
                                          event.hasPreciseScrollingDeltas, input_modifiers(event.modifierFlags)};
    callbacks.scroll(context, &scroll);
}

static NSCursor *native_cursor(libcocoa_cursor cursor)
{
    switch (cursor) {
    case LIBCOCOA_CURSOR_TEXT: return NSCursor.IBeamCursor;
    case LIBCOCOA_CURSOR_POINTING_HAND: return NSCursor.pointingHandCursor;
    case LIBCOCOA_CURSOR_RESIZE_LEFT_RIGHT: return NSCursor.resizeLeftRightCursor;
    case LIBCOCOA_CURSOR_RESIZE_UP_DOWN: return NSCursor.resizeUpDownCursor;
    default: return NSCursor.arrowCursor;
    }
}

static NSRect area_rect(const libcocoa_cursor_area *area)
{
    return NSMakeRect(area->x, area->y, area->width, area->height);
}

/* Cursor rects must not overlap, so adds what the later areas leave visible. */
- (void)addCursor:(NSCursor *)cursor rect:(NSRect)rect below:(const libcocoa_cursor_area *)above
            count:(size_t)count
{
    if (NSIsEmptyRect(rect)) return;
    while (count && !NSIntersectsRect(rect, area_rect(above))) {
        ++above;
        --count;
    }
    if (!count) {
        [self addCursorRect:rect cursor:cursor];
        return;
    }
    const NSRect cover = NSIntersectionRect(rect, area_rect(above));
    const NSRect pieces[] = {
        NSMakeRect(NSMinX(rect), NSMinY(rect), NSWidth(rect), NSMinY(cover) - NSMinY(rect)),
        NSMakeRect(NSMinX(rect), NSMaxY(cover), NSWidth(rect), NSMaxY(rect) - NSMaxY(cover)),
        NSMakeRect(NSMinX(rect), NSMinY(cover), NSMinX(cover) - NSMinX(rect), NSHeight(cover)),
        NSMakeRect(NSMaxX(cover), NSMinY(cover), NSMaxX(rect) - NSMaxX(cover), NSHeight(cover)),
    };
    for (size_t i = 0; i < 4; ++i) {
        [self addCursor:cursor rect:pieces[i] below:above + 1 count:count - 1];
    }
}

- (void)resetCursorRects
{
    if (!areas) {
        [self addCursorRect:self.bounds cursor:NSCursor.IBeamCursor];
        return;
    }
    const libcocoa_cursor_area *list = areas.bytes;
    const size_t count = areas.length / sizeof(*list);
    /* The arrow lies under every area. */
    [self addCursor:NSCursor.arrowCursor rect:self.bounds below:list count:count];
    for (size_t i = 0; i < count; ++i) {
        [self addCursor:native_cursor(list[i].cursor)
                   rect:NSIntersectionRect(area_rect(&list[i]), self.bounds)
                  below:list + i + 1
                  count:count - i - 1];
    }
}
@end

bool libcocoa_input_view_set_key_repeat(libcocoa_ref ref, double delay, double interval)
{
    LibcocoaInputView *view = (__bridge LibcocoaInputView *)ref;
    const bool own = delay > 0 && interval > 0;
    if (!view || !isfinite(delay) || !isfinite(interval) || (!own && (delay != 0 || interval != 0))) {
        return false;
    }
    [view stopRepeating];
    view->repeatDelay = delay;
    view->repeatInterval = interval;
    return true;
}

bool libcocoa_input_view_set_key_release(libcocoa_ref ref, libcocoa_key_release release)
{
    LibcocoaInputView *view = (__bridge LibcocoaInputView *)ref;
    if (!view) return false;
    view->keyRelease = release;
    return true;
}

bool libcocoa_input_view_set_key_priority(libcocoa_ref ref, bool first)
{
    LibcocoaInputView *view = (__bridge LibcocoaInputView *)ref;
    if (!view) return false;
    view->keyFirst = first;
    return true;
}

bool libcocoa_input_view_set_cursor_areas(libcocoa_ref ref, const libcocoa_cursor_area *areas, size_t count)
{
    LibcocoaInputView *view = (__bridge LibcocoaInputView *)ref;
    if (!view || (count && !areas) || count > SIZE_MAX / sizeof(*areas)) return false;
    for (size_t i = 0; i < count; ++i) {
        const libcocoa_cursor_area *area = &areas[i];
        if (!isfinite(area->x) || !isfinite(area->y) || !isfinite(area->width) || !isfinite(area->height) ||
            area->width < 0 || area->height < 0 || (unsigned)area->cursor > LIBCOCOA_CURSOR_RESIZE_UP_DOWN) {
            return false;
        }
    }
    view->areas = count ? [NSData dataWithBytes:areas length:count * sizeof(*areas)] : nil;
    [view.window invalidateCursorRectsForView:view];
    return true;
}

libcocoa_cursor libcocoa_input_view_cursor_at(libcocoa_ref ref, double x, double y)
{
    LibcocoaInputView *view = (__bridge LibcocoaInputView *)ref;
    if (!view || !view->areas) return LIBCOCOA_CURSOR_TEXT;
    const libcocoa_cursor_area *list = view->areas.bytes;
    for (size_t i = view->areas.length / sizeof(*list); i > 0; --i) {
        if (NSPointInRect(NSMakePoint(x, y), area_rect(&list[i - 1]))) return list[i - 1].cursor;
    }
    return LIBCOCOA_CURSOR_ARROW;
}

libcocoa_ref libcocoa_input_view_create(const libcocoa_input_view_callbacks *callbacks, void *context)
{
    if (!NSThread.isMainThread || !callbacks || !context) return NULL;
    LibcocoaInputView *view = [[LibcocoaInputView alloc] initWithFrame:NSZeroRect];
    if (!view) return NULL;
    view->callbacks = *callbacks;
    view->context = context;
    view.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
    return (__bridge_retained libcocoa_ref)view;
}

bool libcocoa_input_view_attach(libcocoa_ref ref, libcocoa_ref host)
{
    LibcocoaInputView *view = (__bridge LibcocoaInputView *)ref;
    id parent = (__bridge id)host;
    if (!view || !view->context || view.superview || ![parent isKindOfClass:NSView.class]) return false;
    view.frame = [parent bounds];
    [parent addSubview:view positioned:NSWindowAbove relativeTo:nil];
    return true;
}

void libcocoa_input_view_set_text_input(libcocoa_ref view, libcocoa_ref input)
{
    ((__bridge LibcocoaInputView *)view)->input = (__bridge LibcocoaTextInputClient *)input;
}

bool libcocoa_input_view_take_focus(libcocoa_ref ref)
{
    LibcocoaInputView *view = (__bridge LibcocoaInputView *)ref;
    return view.window && [view.window makeFirstResponder:view];
}

void libcocoa_input_view_invalidate(libcocoa_ref ref)
{
    LibcocoaInputView *view = (__bridge LibcocoaInputView *)ref;
    if (!view) return;
    [view stopRepeating];
    view->context = NULL;
    view->input = nil;
    [NSNotificationCenter.defaultCenter removeObserver:view];
    [view removeFromSuperview];
}

libcocoa_ref libcocoa_pointer_event(libcocoa_ref ref, double x, double y, libcocoa_input_pointer_kind kind,
                                    libcocoa_input_button button, unsigned modifiers)
{
    id window = (__bridge id)ref;
    if (!NSThread.isMainThread || ![window isKindOfClass:NSWindow.class]) return NULL;
    static const NSEventType types[3][3] = {
        {NSEventTypeLeftMouseDown, NSEventTypeLeftMouseDragged, NSEventTypeLeftMouseUp},
        {NSEventTypeOtherMouseDown, NSEventTypeOtherMouseDragged, NSEventTypeOtherMouseUp},
        {NSEventTypeRightMouseDown, NSEventTypeRightMouseDragged, NSEventTypeRightMouseUp}};
    NSEventModifierFlags flags = 0;
    if (modifiers & LIBCOCOA_MODIFIER_SHIFT) flags |= NSEventModifierFlagShift;
    if (modifiers & LIBCOCOA_MODIFIER_CONTROL) flags |= NSEventModifierFlagControl;
    if (modifiers & LIBCOCOA_MODIFIER_OPTION) flags |= NSEventModifierFlagOption;
    if (modifiers & LIBCOCOA_MODIFIER_COMMAND) flags |= NSEventModifierFlagCommand;
    NSView *content = ((NSWindow *)window).contentView;
    const NSPoint local = NSMakePoint(x, content.isFlipped ? y : NSHeight(content.bounds) - y);
    NSEvent *event = [NSEvent mouseEventWithType:types[button == LIBCOCOA_INPUT_BUTTON_MIDDLE ? 1 : button == LIBCOCOA_INPUT_BUTTON_SECONDARY ? 2 : 0][kind]
                                        location:[content convertPoint:local toView:nil] modifierFlags:flags
                                       timestamp:0 windowNumber:((NSWindow *)window).windowNumber context:nil
                                     eventNumber:0 clickCount:1 pressure:kind != LIBCOCOA_INPUT_POINTER_UP];
    if (button == LIBCOCOA_INPUT_BUTTON_MIDDLE) {
        /* The factory above cannot name a button. */
        CGEventRef native = CGEventCreateCopy(event.CGEvent);
        if (!native) return NULL;
        CGEventSetIntegerValueField(native, kCGMouseEventButtonNumber, 2);
        event = [NSEvent eventWithCGEvent:native];
        CFRelease(native);
    }
    return (__bridge_retained libcocoa_ref)event;
}
