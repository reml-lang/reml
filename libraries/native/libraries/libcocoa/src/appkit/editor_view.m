#import "libcocoa/appkit/text_input_client.h"
#include "libcocoa/editor_view.h"

@interface LibcocoaEditorView : NSView {
@public
    libcocoa_editor_view_callbacks callbacks;
    void *context;
    __weak LibcocoaTextInputClient *input;
}
- (void)geometryChanged:(NSNotification *)notification;
- (void)invalidate;
@end

@interface LibcocoaUndoAction : NSObject {
@public
    void (*restore)(void *);
    void (*dispose)(void *);
    void *context;
}
@end

@implementation LibcocoaUndoAction
- (void)dealloc { dispose(context); }
@end

@implementation LibcocoaEditorView
- (BOOL)isFlipped { return YES; }
- (BOOL)acceptsFirstResponder { return context != NULL; }
- (NSTextInputContext *)inputContext { return input.textInputContext; }

- (void)layout
{
    [super layout];
    if (context) {
        const NSSize size = self.enclosingScrollView.contentSize;
        const double width = fmax(1, size.width);
        const double height = fmax(size.height, callbacks.resize(context, width));
        if (NSWidth(self.frame) != width || NSHeight(self.frame) != height) {
            [self setFrameSize:NSMakeSize(width, height)];
        }
    }
}

- (void)drawRect:(NSRect)rect
{
    [self layoutSubtreeIfNeeded];
    if (context) callbacks.draw(context, (libcocoa_text_rect){NSMinX(rect), NSMinY(rect), NSWidth(rect), NSHeight(rect)});
}

- (BOOL)changeFocus:(BOOL)gained accepted:(BOOL)accepted
{
    self.needsDisplay = YES;
    return accepted && (!context || callbacks.focus(context, gained));
}

- (BOOL)becomeFirstResponder { return [self changeFocus:YES accepted:[super becomeFirstResponder]]; }
- (BOOL)resignFirstResponder { return [self changeFocus:NO accepted:[super resignFirstResponder]]; }

- (void)windowFocusChanged:(NSNotification *)notification
{
    (void)notification;
    if (context && self.window.firstResponder == self) callbacks.focus(context, self.window.isKeyWindow);
    self.needsDisplay = YES;
}

- (void)geometryChanged:(NSNotification *)notification
{
    (void)notification;
    if (context) callbacks.geometry_changed(context);
}

- (void)viewDidMoveToWindow
{
    [super viewDidMoveToWindow];
    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    [center removeObserver:self];
    NSWindow *window = self.window;
    if (!context || !window) return;
    NSClipView *clip = self.enclosingScrollView.contentView;
    if (clip) {
        clip.postsBoundsChangedNotifications = YES;
        [center addObserver:self selector:@selector(geometryChanged:) name:NSViewBoundsDidChangeNotification object:clip];
    }
    for (NSNotificationName name in @[NSWindowDidMoveNotification, NSWindowDidResizeNotification,
                                      NSWindowDidChangeBackingPropertiesNotification]) {
        [center addObserver:self selector:@selector(geometryChanged:) name:name object:window];
    }
    for (NSNotificationName name in @[NSWindowDidBecomeKeyNotification, NSWindowDidResignKeyNotification]) {
        [center addObserver:self selector:@selector(windowFocusChanged:) name:name object:window];
    }
}

- (void)keyDown:(NSEvent *)event
{
    if (![input handleEvent:event]) [super keyDown:event];
}

- (void)mouseDown:(NSEvent *)event
{
    if (!context || ![self.window makeFirstResponder:self] || [input handleEvent:event]) return;
    const NSPoint point = [self convertPoint:event.locationInWindow fromView:nil];
    callbacks.click(context, point.x, point.y, (event.modifierFlags & NSEventModifierFlagShift) != 0);
}

- (void)dispatchCommand:(libcocoa_edit_command)command
{
    if (context) callbacks.command(context, command);
}

- (void)moveLeft:(id)sender { (void)sender; [self dispatchCommand:LIBCOCOA_EDIT_LEFT]; }
- (void)moveRight:(id)sender { (void)sender; [self dispatchCommand:LIBCOCOA_EDIT_RIGHT]; }
- (void)moveLeftAndModifySelection:(id)sender { (void)sender; [self dispatchCommand:LIBCOCOA_EDIT_EXTEND_LEFT]; }
- (void)moveRightAndModifySelection:(id)sender { (void)sender; [self dispatchCommand:LIBCOCOA_EDIT_EXTEND_RIGHT]; }
- (void)selectAll:(id)sender { (void)sender; [self dispatchCommand:LIBCOCOA_EDIT_SELECT_ALL]; }
- (void)cancelOperation:(id)sender { (void)sender; [self dispatchCommand:LIBCOCOA_EDIT_CANCEL]; }
- (void)insertNewline:(id)sender { (void)sender; [self dispatchCommand:LIBCOCOA_EDIT_NEWLINE]; }
- (void)deleteBackward:(id)sender { (void)sender; [self dispatchCommand:LIBCOCOA_EDIT_DELETE_BACKWARD]; }
- (void)insertTab:(id)sender { (void)sender; [self.window selectNextKeyView:self]; }
- (void)insertBacktab:(id)sender { (void)sender; [self.window selectPreviousKeyView:self]; }

- (void)invalidate
{
    context = NULL;
    input = nil;
    [NSNotificationCenter.defaultCenter removeObserver:self];
    [self.undoManager removeAllActionsWithTarget:self];
}
@end

libcocoa_ref libcocoa_editor_scroll_create(double width, double height, const libcocoa_editor_view_callbacks *callbacks,
                                          void *context, libcocoa_ref *view)
{
    if (!view) return NULL;
    *view = NULL;
    if (!callbacks || !context || !callbacks->resize || !callbacks->draw || !callbacks->focus ||
        !callbacks->geometry_changed || !callbacks->click || !callbacks->command) return NULL;
    NSScrollView *scroll = [[NSScrollView alloc] initWithFrame:NSMakeRect(0, 0, width, height)];
    scroll.hasVerticalScroller = YES;
    scroll.autohidesScrollers = YES;
    scroll.borderType = NSBezelBorder;
    LibcocoaEditorView *editor = [[LibcocoaEditorView alloc] initWithFrame:scroll.contentView.bounds];
    if (!scroll || !editor) return NULL;
    editor->callbacks = *callbacks;
    editor->context = context;
    scroll.documentView = editor;
    *view = (__bridge libcocoa_ref)editor;
    return (__bridge_retained libcocoa_ref)scroll;
}

void libcocoa_editor_view_input(libcocoa_ref view, libcocoa_ref input)
{
    ((__bridge LibcocoaEditorView *)view)->input = (__bridge LibcocoaTextInputClient *)input;
}

void libcocoa_editor_view_invalidate(libcocoa_ref view) { [(__bridge LibcocoaEditorView *)view invalidate]; }

void libcocoa_editor_view_update(libcocoa_ref view, bool layout_changed)
{
    NSView *native = (__bridge NSView *)view;
    if (layout_changed) native.needsLayout = YES;
    native.needsDisplay = YES;
}

void libcocoa_editor_view_layout(libcocoa_ref view) { [(__bridge NSView *)view layoutSubtreeIfNeeded]; }

bool libcocoa_editor_view_focused(libcocoa_ref view, bool require_key_window)
{
    NSView *native = (__bridge NSView *)view;
    NSWindow *window = native.window;
    return window && window.firstResponder == native && (!require_key_window || window.isKeyWindow);
}

void libcocoa_editor_view_set_identifier(libcocoa_ref view, const char *identifier)
{
    ((__bridge NSView *)view).identifier = @(identifier);
}

void libcocoa_editor_view_next_focus(libcocoa_ref view, libcocoa_ref next)
{
    ((__bridge NSView *)view).nextKeyView = (__bridge NSView *)next;
}

void libcocoa_editor_scroll_to(libcocoa_ref ref, double x, double y)
{
    NSScrollView *scroll = (__bridge NSScrollView *)ref;
    [scroll.contentView scrollToPoint:NSMakePoint(x, y)];
    [scroll reflectScrolledClipView:scroll.contentView];
}

bool libcocoa_editor_view_rect_in_root(libcocoa_ref view, libcocoa_ref root, libcocoa_text_rect local,
                                       libcocoa_text_rect *out)
{
    NSView *editor = (__bridge NSView *)view;
    NSView *container = (__bridge NSView *)root;
    if (!libcocoa_view_contains(root, view)) return false;
    [editor layoutSubtreeIfNeeded];
    const NSRect box = NSMakeRect(local.x, local.y, local.width, local.height);
    if (!NSIntersectsRect(box, editor.visibleRect)) return false;
    const NSRect rect = [container convertRect:box fromView:editor];
    const NSRect bounds = container.bounds;
    const double y = container.isFlipped ? NSMinY(rect) - NSMinY(bounds) : NSMaxY(bounds) - NSMaxY(rect);
    *out = (libcocoa_text_rect){NSMinX(rect) - NSMinX(bounds), y, NSWidth(rect), NSHeight(rect)};
    return true;
}

bool libcocoa_editor_view_point_from_root(libcocoa_ref view, libcocoa_ref root, double x, double y,
                                          double *local_x, double *local_y)
{
    NSView *editor = (__bridge NSView *)view;
    NSView *container = (__bridge NSView *)root;
    if (!libcocoa_view_contains(root, view)) return false;
    [editor layoutSubtreeIfNeeded];
    const NSRect bounds = container.bounds;
    const double native_y = container.isFlipped ? NSMinY(bounds) + y : NSMaxY(bounds) - y;
    const NSPoint point = [editor convertPoint:NSMakePoint(NSMinX(bounds) + x, native_y) fromView:container];
    *local_x = point.x;
    *local_y = point.y;
    return true;
}

void libcocoa_editor_view_register_undo(libcocoa_ref ref, void (*restore)(void *), void (*dispose)(void *), void *context)
{
    LibcocoaEditorView *editor = (__bridge LibcocoaEditorView *)ref;
    LibcocoaUndoAction *action = [LibcocoaUndoAction new];
    action->restore = restore;
    action->dispose = dispose;
    action->context = context;
    [editor.undoManager registerUndoWithTarget:editor handler:^(LibcocoaEditorView *target) {
        if (target->context) action->restore(action->context);
    }];
}

bool libcocoa_editor_view_can_undo(libcocoa_ref view) { return ((__bridge NSView *)view).undoManager.canUndo; }
void libcocoa_editor_view_undo(libcocoa_ref view) { [((__bridge NSView *)view).undoManager undo]; }
