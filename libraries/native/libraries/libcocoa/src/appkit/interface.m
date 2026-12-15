#import <AppKit/AppKit.h>
#import <objc/runtime.h>

#include "libcocoa/interface.h"
#include "libcocoa/input_view.h"
#include "libcocoa/appkit/stack_view.h"
#include "libcocoa/views.h"

@interface LibcocoaAction : NSObject <NSMenuItemValidation> {
@public
    libcocoa_callback invoke;
    libcocoa_enabled_callback enabled;
    void *context;
}
- (void)invoke:(id)sender;
@end

@implementation LibcocoaAction
- (void)invoke:(id)sender { (void)sender; invoke(context); }
- (BOOL)validateMenuItem:(NSMenuItem *)item { (void)item; return !enabled || enabled(context); }
@end

static LibcocoaAction *action_for(id owner, libcocoa_callback invoke, libcocoa_enabled_callback enabled,
                                 void *context)
{
    static char action_key;
    LibcocoaAction *action = [LibcocoaAction new];
    action->invoke = invoke;
    action->enabled = enabled;
    action->context = context;
    objc_setAssociatedObject(owner, &action_key, action, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    return action;
}

@interface LibcocoaApplicationDelegate : NSObject <NSApplicationDelegate> {
@public
    libcocoa_application_callbacks callbacks;
    libcocoa_termination_request termination_request;
    void *termination_context;
    BOOL termination_deciding;
    BOOL termination_pending;
}
@end

@implementation LibcocoaApplicationDelegate
- (void)applicationDidFinishLaunching:(NSNotification *)notification
{
    (void)notification;
    callbacks.start(callbacks.context);
    libcocoa_application_activate();
}
- (BOOL)applicationShouldTerminateAfterLastWindowClosed:(NSApplication *)sender
{
    (void)sender;
    return callbacks.quit_after_last_window;
}
- (NSApplicationTerminateReply)applicationShouldTerminate:(NSApplication *)sender
{
    (void)sender;
    if (termination_pending) return NSTerminateLater;
    if (termination_deciding) return NSTerminateCancel;
    if (!termination_request) return NSTerminateNow;

    termination_deciding = YES;
    libcocoa_termination_decision decision = termination_request(termination_context);
    termination_deciding = NO;
    switch (decision) {
        case LIBCOCOA_TERMINATE_NOW: return NSTerminateNow;
        case LIBCOCOA_TERMINATE_LATER:
            termination_pending = YES;
            return NSTerminateLater;
        default: return NSTerminateCancel;
    }
}
- (void)applicationWillTerminate:(NSNotification *)notification
{
    (void)notification;
    if (callbacks.shutdown) callbacks.shutdown(callbacks.context);
}
@end

void libcocoa_application_activate(void)
{
    if (@available(macOS 14.0, *)) [NSApp activate];
    else [NSRunningApplication.currentApplication activateWithOptions:0];
}

void libcocoa_application_terminate(void *unused)
{
    (void)unused;
    [NSApp terminate:nil];
}

static LibcocoaApplicationDelegate *current_application_delegate(void)
{
    if (!NSThread.isMainThread) return nil;
    id delegate = NSApp.delegate;
    return [delegate isKindOfClass:LibcocoaApplicationDelegate.class] ? delegate : nil;
}

bool libcocoa_application_set_termination_callback(libcocoa_termination_request request, void *context)
{
    LibcocoaApplicationDelegate *delegate = current_application_delegate();
    if (!delegate || delegate->termination_deciding || delegate->termination_pending) return false;
    delegate->termination_request = request;
    delegate->termination_context = request ? context : NULL;
    return true;
}

bool libcocoa_application_reply_to_termination(bool allow)
{
    LibcocoaApplicationDelegate *delegate = current_application_delegate();
    if (!delegate || !delegate->termination_pending) return false;
    delegate->termination_pending = NO;
    [NSApp replyToApplicationShouldTerminate:allow];
    return true;
}

static NSMenu *application_menu(const char *title)
{
    if (!NSApp.mainMenu) NSApp.mainMenu = [NSMenu new];
    NSString *label = title ? @(title) : @"";
    for (NSMenuItem *item in NSApp.mainMenu.itemArray) {
        if ([item.title isEqualToString:label]) return item.submenu;
    }
    NSMenuItem *item = [[NSMenuItem alloc] initWithTitle:label action:NULL keyEquivalent:@""];
    item.submenu = [[NSMenu alloc] initWithTitle:label];
    [NSApp.mainMenu addItem:item];
    return item.submenu;
}

void libcocoa_menu_command(const char *menu, const char *title, const char *key,
                           libcocoa_callback invoke, libcocoa_enabled_callback enabled, void *context)
{
    NSMenuItem *item = [application_menu(menu) addItemWithTitle:@(title) action:@selector(invoke:)
                                                  keyEquivalent:key ? @(key) : @""];
    item.target = action_for(item, invoke, enabled, context);
}

void libcocoa_menu_command_modified(const char *menu, const char *title, const char *key, unsigned modifiers,
                                    libcocoa_callback invoke, libcocoa_enabled_callback enabled, void *context)
{
    libcocoa_menu_command(menu, title, key, invoke, enabled, context);
    NSMenuItem *item = application_menu(menu).itemArray.lastObject;
    NSEventModifierFlags flags = NSEventModifierFlagCommand;
    if (modifiers & LIBCOCOA_MODIFIER_SHIFT) flags |= NSEventModifierFlagShift;
    if (modifiers & LIBCOCOA_MODIFIER_CONTROL) flags |= NSEventModifierFlagControl;
    if (modifiers & LIBCOCOA_MODIFIER_OPTION) flags |= NSEventModifierFlagOption;
    item.keyEquivalentModifierMask = flags;
}

void libcocoa_menu_application_command(const char *title, const char *key, libcocoa_callback invoke,
                                       libcocoa_enabled_callback enabled, void *context)
{
    NSMenu *menu = application_menu(NULL);
    NSInteger index = menu.numberOfItems ? menu.numberOfItems - 1 : 0;
    if (index > 0 && [menu itemAtIndex:index - 1].separatorItem) {
        --index;
    } else if (menu.numberOfItems) {
        [menu insertItem:NSMenuItem.separatorItem atIndex:index];
    }
    NSMenuItem *item = [menu insertItemWithTitle:@(title) action:@selector(invoke:)
                                   keyEquivalent:key ? @(key) : @"" atIndex:index];
    item.target = action_for(item, invoke, enabled, context);
}

void libcocoa_menu_responder_action(const char *menu, const char *title, const char *key,
                                    const char *selector)
{
    [application_menu(menu) addItemWithTitle:@(title) action:sel_registerName(selector)
                               keyEquivalent:key ? @(key) : @""];
}

void libcocoa_menu_separator(const char *menu)
{
    NSMenu *target = application_menu(menu);
    if (!target.numberOfItems || target.itemArray.lastObject.separatorItem) return;
    [target addItem:NSMenuItem.separatorItem];
}

void libcocoa_menu_install_window_list(void) { NSApp.windowsMenu = application_menu("Window"); }

void libcocoa_application_run(const libcocoa_application_callbacks *callbacks)
{
    @autoreleasepool {
        NSApplication *app = NSApplication.sharedApplication;
        [app setActivationPolicy:NSApplicationActivationPolicyRegular];
        libcocoa_menu_command(NULL, callbacks->quit_title, "q",
                              callbacks->quit ? callbacks->quit : libcocoa_application_terminate,
                              NULL, callbacks->context);
        __attribute__((objc_precise_lifetime)) LibcocoaApplicationDelegate *delegate =
            [LibcocoaApplicationDelegate new];
        delegate->callbacks = *callbacks;
        app.delegate = delegate;
        [app run];
        if (app.delegate == delegate) app.delegate = nil;
    }
}

libcocoa_ref libcocoa_timer_start(double interval, libcocoa_callback tick, void *context)
{
    NSTimer *timer = [NSTimer scheduledTimerWithTimeInterval:interval repeats:YES block:^(NSTimer *current) {
        (void)current;
        tick(context);
    }];
    return (__bridge_retained libcocoa_ref)timer;
}

void libcocoa_timer_stop(libcocoa_ref timer)
{
    NSTimer *native = (__bridge_transfer NSTimer *)timer;
    [native invalidate];
}

libcocoa_ref libcocoa_control_label(const char *value)
{
    NSTextField *label = [NSTextField labelWithString:@(value)];
    label.lineBreakMode = NSLineBreakByTruncatingTail;
    return (__bridge_retained libcocoa_ref)label;
}

libcocoa_ref libcocoa_control_entry(const char *placeholder, double width)
{
    NSTextField *entry = [NSTextField textFieldWithString:@""];
    entry.placeholderString = @(placeholder);
    if (width > 0) [entry.widthAnchor constraintEqualToConstant:width].active = YES;
    return (__bridge_retained libcocoa_ref)entry;
}

libcocoa_ref libcocoa_control_button(const char *title, libcocoa_callback invoke, void *context)
{
    NSButton *button = [NSButton buttonWithTitle:@(title) target:nil action:@selector(invoke:)];
    button.target = action_for(button, invoke, NULL, context);
    return (__bridge_retained libcocoa_ref)button;
}

bool libcocoa_view_place(libcocoa_ref ref, double x, double y, double width, double height)
{
    NSView *view = (__bridge NSView *)ref;
    NSView *parent = view.superview;
    if (!parent || !isfinite(x) || !isfinite(y) || !isfinite(width) || !isfinite(height) ||
        width < 0 || height < 0) return false;
    const BOOL flipped = parent.isFlipped;
    view.autoresizingMask = NSViewMaxXMargin | (flipped ? NSViewMaxYMargin : NSViewMinYMargin);
    view.frame = NSMakeRect(x, flipped ? y : NSHeight(parent.bounds) - y - height, width, height);
    return true;
}

void libcocoa_control_text(libcocoa_ref control, const char *value)
{
    ((__bridge NSTextField *)control).stringValue = @(value);
}

libcocoa_ref libcocoa_text_log(const char *label, double font_size, double inset, libcocoa_ref *editor)
{
    NSScrollView *scroll = NSTextView.scrollableTextView;
    NSTextView *view = (NSTextView *)scroll.documentView;
    view.editable = NO;
    view.richText = NO;
    view.font = [NSFont userFixedPitchFontOfSize:font_size];
    view.textContainerInset = NSMakeSize(inset, inset);
    if (label) view.accessibilityLabel = @(label);
    *editor = (__bridge libcocoa_ref)view;
    return (__bridge_retained libcocoa_ref)scroll;
}

void libcocoa_text_log_write(libcocoa_ref editor, const char *value, bool append)
{
    NSTextView *view = (__bridge NSTextView *)editor;
    NSString *text = @(value);
    if (append) {
        NSRange end = NSMakeRange(view.string.length, 0);
        [view replaceCharactersInRange:end withString:text];
        [view scrollRangeToVisible:NSMakeRange(view.string.length, 0)];
    } else {
        view.string = text;
    }
}

libcocoa_ref libcocoa_stack_create(bool vertical, double spacing, const libcocoa_ref *items, size_t count)
{
    NSMutableArray<NSView *> *views = [NSMutableArray arrayWithCapacity:count];
    for (size_t i = 0; i < count; ++i) {
        [views addObject:(__bridge NSView *)items[i]];
    }
    NSStackView *stack = [NSStackView stackViewWithViews:views];
    NSStackView_setOrientation(stack, vertical ? NSUserInterfaceLayoutOrientationVertical
                                                : NSUserInterfaceLayoutOrientationHorizontal);
    if (vertical) stack.alignment = NSLayoutAttributeLeading;
    NSStackView_setSpacing(stack, spacing);
    return (__bridge_retained libcocoa_ref)stack;
}

void libcocoa_stack_fill_equally(libcocoa_ref ref, double margin)
{
    NSStackView *stack = (__bridge NSStackView *)ref;
    stack.alignment = stack.orientation == NSUserInterfaceLayoutOrientationVertical ? NSLayoutAttributeWidth : NSLayoutAttributeHeight;
    stack.distribution = NSStackViewDistributionFillEqually;
    stack.edgeInsets = NSEdgeInsetsMake(margin, margin, margin, margin);
}

void libcocoa_window_layout(libcocoa_ref window, libcocoa_ref top, libcocoa_ref fill, double margin, double spacing)
{
    NSView *content = ((__bridge NSWindow *)window).contentView;
    NSView *header = (__bridge NSView *)top;
    NSView *body = (__bridge NSView *)fill;
    header.translatesAutoresizingMaskIntoConstraints = NO;
    [content addSubview:header];
    [NSLayoutConstraint activateConstraints:@[
        [header.topAnchor constraintEqualToAnchor:content.topAnchor constant:margin],
        [header.leadingAnchor constraintEqualToAnchor:content.leadingAnchor constant:margin],
        [header.trailingAnchor constraintLessThanOrEqualToAnchor:content.trailingAnchor constant:-margin],
    ]];
    if (body) {
        body.translatesAutoresizingMaskIntoConstraints = NO;
        [content addSubview:body];
        [NSLayoutConstraint activateConstraints:@[
            [body.topAnchor constraintEqualToAnchor:header.bottomAnchor constant:spacing],
            [body.leadingAnchor constraintEqualToAnchor:content.leadingAnchor constant:margin],
            [body.trailingAnchor constraintEqualToAnchor:content.trailingAnchor constant:-margin],
            [body.bottomAnchor constraintEqualToAnchor:content.bottomAnchor constant:-margin],
        ]];
    } else {
        [header.bottomAnchor constraintLessThanOrEqualToAnchor:content.bottomAnchor constant:-margin].active = YES;
    }
}

void libcocoa_view_attach_fill(libcocoa_ref view, libcocoa_ref parent)
{
    NSView *child = (__bridge NSView *)view;
    NSView *host = (__bridge NSView *)parent;
    if (!child || !host) return;
    child.frame = host.bounds;
    child.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
    [host addSubview:child];
}

void libcocoa_window_minimum(libcocoa_ref window, double width, double height)
{
    ((__bridge NSWindow *)window).contentMinSize = NSMakeSize(width, height);
}

void libcocoa_window_center(libcocoa_ref window) { [(__bridge NSWindow *)window center]; }

void libcocoa_window_place(libcocoa_ref window, libcocoa_ref relative, double x, double y)
{
    const NSRect frame = ((__bridge NSWindow *)relative).frame;
    [(__bridge NSWindow *)window setFrameTopLeftPoint:NSMakePoint(NSMaxX(frame) + x, NSMaxY(frame) + y)];
}

void libcocoa_window_place_from_left(libcocoa_ref window, libcocoa_ref relative, double x, double y)
{
    const NSRect frame = ((__bridge NSWindow *)relative).frame;
    [(__bridge NSWindow *)window setFrameTopLeftPoint:NSMakePoint(NSMinX(frame) + x, NSMaxY(frame) + y)];
}

bool libcocoa_window_focus_view(libcocoa_ref window, libcocoa_ref view)
{
    return [(__bridge NSWindow *)window makeFirstResponder:(__bridge NSResponder *)view];
}

libcocoa_ref libcocoa_window_responder(libcocoa_ref window, libcocoa_ref field)
{
    NSResponder *first = ((__bridge NSWindow *)window).firstResponder;
    NSTextField *entry = (__bridge NSTextField *)field;
    return (__bridge libcocoa_ref)(first == entry.currentEditor ? entry : first);
}

void libcocoa_window_confirm(libcocoa_ref window, const char *title, const char *detail,
                             const char *cancel, const char *confirm,
                             libcocoa_confirm_callback completed, void *context)
{
    NSAlert *alert = [NSAlert new];
    alert.messageText = @(title);
    alert.informativeText = @(detail);
    [alert addButtonWithTitle:@(cancel)].keyEquivalent = @"\r";
    [alert addButtonWithTitle:@(confirm)].keyEquivalent = @"";
    [alert beginSheetModalForWindow:(__bridge NSWindow *)window completionHandler:^(NSModalResponse response) {
        completed(context, response == NSAlertSecondButtonReturn);
    }];
}

bool libcocoa_window_confirm_save(libcocoa_ref window, const char *title, const char *detail,
                                  const char *const buttons[3], libcocoa_save_decision_callback completed,
                                  void *context)
{
    NSWindow *parent = (__bridge NSWindow *)window;
    if (![parent isKindOfClass:NSWindow.class] || !parent.visible || parent.attachedSheet ||
        !title || !detail || !buttons || !completed) {
        return false;
    }
    NSString *message = [NSString stringWithUTF8String:title];
    NSString *information = [NSString stringWithUTF8String:detail];
    if (!message || !information) {
        return false;
    }
    NSAlert *alert = [NSAlert new];
    alert.messageText = message;
    alert.informativeText = information;
    for (size_t index = 0; index < 3; ++index) {
        NSString *label = buttons[index] ? [NSString stringWithUTF8String:buttons[index]] : nil;
        if (!label.length) {
            return false;
        }
        [alert addButtonWithTitle:label].keyEquivalent = index == 0 ? @"\r" : index == 2 ? @"\033" : @"";
    }
    [alert beginSheetModalForWindow:parent completionHandler:^(NSModalResponse response) {
        libcocoa_save_decision decision = LIBCOCOA_SAVE_CANCEL;
        if (response == NSAlertFirstButtonReturn) {
            decision = LIBCOCOA_SAVE_WRITE;
        } else if (response == NSAlertSecondButtonReturn) {
            decision = LIBCOCOA_SAVE_DISCARD;
        }
        completed(context, decision);
    }];
    return true;
}
