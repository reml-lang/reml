#import "libcocoa/appkit/text_input_client.h"
#include "libcocoa/text_input.h"

static libcocoa_text_range from_native(NSRange range)
{
    return (libcocoa_text_range){range.location, range.length};
}

static NSRange to_native(libcocoa_text_range range)
{
    return NSMakeRange(range.location, range.length);
}

static NSData *utf8_data(id value)
{
    if ([value isKindOfClass:NSAttributedString.class]) {
        value = [(NSAttributedString *)value string];
    }
    return [value isKindOfClass:NSString.class] ?
        [(NSString *)value dataUsingEncoding:NSUTF8StringEncoding allowLossyConversion:NO] : nil;
}

bool libcocoa_view_contains(libcocoa_ref root, libcocoa_ref view)
{
    NSView *root_view = (__bridge NSView *)root;
    NSView *child = (__bridge NSView *)view;
    return root_view && child && (root_view == child || [child isDescendantOf:root_view]);
}

@interface LibcocoaTextInputClient ()
- (instancetype)initWithRoot:(NSView *)root view:(NSView *)view
                   callbacks:(const libcocoa_text_client *)client context:(void *)context;
- (void)detach;
@end

@implementation LibcocoaTextInputClient {
    __weak NSView *_root;
    __weak NSView *_view;
    NSTextInputContext *_textInputContext;
    libcocoa_text_client _client;
    void *_context;
}

- (instancetype)initWithRoot:(NSView *)root view:(NSView *)view
                   callbacks:(const libcocoa_text_client *)client context:(void *)context
{
    self = [super init];
    if (self) {
        _root = root;
        _view = view;
        _client = *client;
        _context = context;
        _textInputContext = [[NSTextInputContext alloc] initWithClient:self];
        if (!_textInputContext) {
            return nil;
        }
    }
    return self;
}

- (NSTextInputContext *)textInputContext { return _textInputContext; }

- (BOOL)active
{
    if (!NSThread.isMainThread || !_context) {
        return NO;
    }
    NSView *view = _view;
    NSView *root = _root;
    NSWindow *window = view.window;
    return window && window == root.window && (view == root || [view isDescendantOf:root]) &&
           window.isKeyWindow && window.firstResponder == view && _client.active(_context);
}

- (void)detach
{
    _context = NULL;
    [_textInputContext discardMarkedText];
    _textInputContext = nil;
}

- (BOOL)handleEvent:(NSEvent *)event
{
    return event && [self active] && (!event.window || event.window == _view.window) &&
           [_textInputContext handleEvent:event];
}

- (BOOL)hasMarkedText { return [self active] && _client.has_mark(_context); }

- (NSRange)markedRange
{
    return [self active] ? to_native(_client.marked_range(_context)) : NSMakeRange(NSNotFound, 0);
}

- (NSRange)selectedRange
{
    return [self active] ? to_native(_client.selected_range(_context)) : NSMakeRange(NSNotFound, 0);
}

- (void)setMarkedText:(id)value selectedRange:(NSRange)selected replacementRange:(NSRange)replacement
{
    NSData *data = [self active] ? utf8_data(value) : nil;
    if (data) {
        _client.set_mark(_context, data.bytes, data.length, from_native(selected), from_native(replacement));
    }
}

- (void)insertText:(id)value replacementRange:(NSRange)replacement
{
    NSData *data = [self active] ? utf8_data(value) : nil;
    if (data) {
        _client.insert(_context, data.bytes, data.length, from_native(replacement));
    }
}

- (void)unmarkText
{
    if ([self active]) {
        _client.unmark(_context);
    }
}

- (NSArray<NSAttributedStringKey> *)validAttributesForMarkedText { return @[]; }

- (NSAttributedString *)attributedSubstringForProposedRange:(NSRange)range actualRange:(NSRangePointer)actual
{
    libcocoa_text_range covered = {LIBCOCOA_TEXT_NOT_FOUND, 0};
    NSString *string = [self active] ?
        (__bridge NSString *)_client.substring(_context, from_native(range), &covered) : nil;
    if (actual) {
        *actual = to_native(covered);
    }
    return string ? [[NSAttributedString alloc] initWithString:string] : nil;
}

- (NSRect)firstRectForCharacterRange:(NSRange)range actualRange:(NSRangePointer)actual
{
    if (actual) {
        *actual = NSMakeRange(NSNotFound, 0);
    }
    libcocoa_text_range covered;
    libcocoa_text_rect rect;
    if (![self active] || !_client.rect(_context, from_native(range), &covered, &rect)) {
        return NSZeroRect;
    }
    NSView *root = _root;
    if (actual) {
        *actual = to_native(covered);
    }
    const NSRect bounds = root.bounds;
    const double y = root.isFlipped ? NSMinY(bounds) + rect.y : NSMaxY(bounds) - rect.y - rect.height;
    const NSRect local = NSMakeRect(NSMinX(bounds) + rect.x, y, rect.width, rect.height);
    return [root.window convertRectToScreen:[root convertRect:local toView:nil]];
}

- (NSUInteger)characterIndexForPoint:(NSPoint)point
{
    if (![self active]) {
        return NSNotFound;
    }
    NSView *root = _root;
    const NSPoint local = [root convertPoint:[root.window convertPointFromScreen:point] fromView:nil];
    const NSRect bounds = root.bounds;
    const double x = local.x - NSMinX(bounds);
    const double y = root.isFlipped ? local.y - NSMinY(bounds) : NSMaxY(bounds) - local.y;
    return _client.index(_context, x, y);
}

- (NSInteger)windowLevel { return [self active] ? _view.window.level : NSNormalWindowLevel; }

- (void)doCommandBySelector:(SEL)selector
{
    if (selector && [self active]) {
        [_view tryToPerform:selector with:nil];
    }
}
@end

libcocoa_ref libcocoa_text_input_create(libcocoa_ref client_class, libcocoa_ref root, libcocoa_ref view,
                                       const libcocoa_text_client *client, void *context)
{
    Class native = client_class ? (__bridge Class)client_class : LibcocoaTextInputClient.class;
    if (![native isSubclassOfClass:LibcocoaTextInputClient.class]) {
        return NULL;
    }
    LibcocoaTextInputClient *instance = [native alloc];
    return (__bridge_retained libcocoa_ref)[instance initWithRoot:(__bridge NSView *)root
        view:(__bridge NSView *)view callbacks:client context:context];
}

void libcocoa_text_input_detach(libcocoa_ref input)
{
    [(__bridge LibcocoaTextInputClient *)input detach];
}

void libcocoa_text_input_discard(libcocoa_ref input)
{
    [((__bridge LibcocoaTextInputClient *)input).textInputContext discardMarkedText];
}

void libcocoa_text_input_layout_changed(libcocoa_ref input)
{
    [((__bridge LibcocoaTextInputClient *)input).textInputContext invalidateCharacterCoordinates];
}

bool libcocoa_text_input_attached(libcocoa_ref input)
{
    return ((__bridge LibcocoaTextInputClient *)input).textInputContext != nil;
}

bool libcocoa_text_input_current(libcocoa_ref input)
{
    NSTextInputContext *context = ((__bridge LibcocoaTextInputClient *)input).textInputContext;
    return context && NSTextInputContext.currentInputContext == context;
}

bool libcocoa_text_input_has_mark(libcocoa_ref input) { return ((__bridge LibcocoaTextInputClient *)input).hasMarkedText; }

libcocoa_text_range libcocoa_text_input_marked_range(libcocoa_ref input)
{
    return from_native(((__bridge LibcocoaTextInputClient *)input).markedRange);
}

libcocoa_text_range libcocoa_text_input_selected_range(libcocoa_ref input)
{
    return from_native(((__bridge LibcocoaTextInputClient *)input).selectedRange);
}

void libcocoa_text_input_mark(libcocoa_ref input, libcocoa_ref string, bool attributed,
                              libcocoa_text_range selection, libcocoa_text_range replacement)
{
    NSString *text = (__bridge NSString *)string;
    id value = attributed && text ? [[NSAttributedString alloc] initWithString:text] : text;
    [(__bridge LibcocoaTextInputClient *)input setMarkedText:value selectedRange:to_native(selection)
                                                        replacementRange:to_native(replacement)];
}

void libcocoa_text_input_insert(libcocoa_ref input, libcocoa_ref string, libcocoa_text_range replacement)
{
    [(__bridge LibcocoaTextInputClient *)input insertText:(__bridge NSString *)string replacementRange:to_native(replacement)];
}

void libcocoa_text_input_unmark(libcocoa_ref input) { [(__bridge LibcocoaTextInputClient *)input unmarkText]; }
void libcocoa_text_input_cancel(libcocoa_ref input) { [(__bridge LibcocoaTextInputClient *)input doCommandBySelector:@selector(cancelOperation:)]; }

libcocoa_ref libcocoa_text_input_copy_substring(libcocoa_ref input, libcocoa_text_range requested, libcocoa_text_range *actual)
{
    NSRange covered = NSMakeRange(NSNotFound, 0);
    NSAttributedString *result = [(__bridge LibcocoaTextInputClient *)input
        attributedSubstringForProposedRange:to_native(requested) actualRange:&covered];
    if (actual) *actual = from_native(covered);
    return (__bridge_retained libcocoa_ref)result.string;
}

libcocoa_ref libcocoa_text_input_copy_source(libcocoa_ref input)
{
    return (__bridge_retained libcocoa_ref)((__bridge LibcocoaTextInputClient *)input).textInputContext.selectedKeyboardInputSource;
}

libcocoa_text_rect libcocoa_text_input_screen_rect(libcocoa_ref input, libcocoa_text_range range, libcocoa_text_range *actual)
{
    NSRange covered = NSMakeRange(NSNotFound, 0);
    const NSRect rect = [(__bridge LibcocoaTextInputClient *)input firstRectForCharacterRange:to_native(range) actualRange:&covered];
    if (actual) *actual = from_native(covered);
    return (libcocoa_text_rect){NSMinX(rect), NSMinY(rect), NSWidth(rect), NSHeight(rect)};
}

size_t libcocoa_text_input_screen_index(libcocoa_ref input, double x, double y)
{
    return [(__bridge LibcocoaTextInputClient *)input characterIndexForPoint:NSMakePoint(x, y)];
}

long libcocoa_text_input_window_level(libcocoa_ref input) { return ((__bridge LibcocoaTextInputClient *)input).windowLevel; }

libcocoa_ref libcocoa_key_event(libcocoa_ref window, const char *characters, uint16_t key_code, bool down,
                                bool repeat)
{
    NSString *text = @(characters);
    return (__bridge_retained libcocoa_ref)[NSEvent keyEventWithType:down ? NSEventTypeKeyDown : NSEventTypeKeyUp
        location:NSZeroPoint modifierFlags:0 timestamp:0
        windowNumber:((__bridge NSWindow *)window).windowNumber context:nil
        characters:text charactersIgnoringModifiers:text isARepeat:repeat keyCode:key_code];
}

libcocoa_ref libcocoa_key_down_event(libcocoa_ref window, const char *characters, uint16_t key_code)
{
    return libcocoa_key_event(window, characters, key_code, true, false);
}

bool libcocoa_text_input_handle_event(libcocoa_ref input, libcocoa_ref event)
{
    return [(__bridge LibcocoaTextInputClient *)input handleEvent:(__bridge NSEvent *)event];
}
