#import <AppKit/AppKit.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#import <objc/runtime.h>

#include "libcocoa/panels.h"

@interface LibcocoaWeakObject : NSObject
@property(nonatomic, weak) id object;
@end

@implementation LibcocoaWeakObject
@end

@interface LibcocoaPanelCallback : NSObject {
@public
    libcocoa_panel_callback respond;
    libcocoa_callback dispose;
    void *context;
}
@end

@implementation LibcocoaPanelCallback
- (void)dealloc
{
    dispose(context);
}
@end

libcocoa_ref libcocoa_weak_create(libcocoa_ref object)
{
    LibcocoaWeakObject *weak = [LibcocoaWeakObject new];
    weak.object = (__bridge id)object;
    return (__bridge_retained libcocoa_ref)weak;
}

libcocoa_ref libcocoa_weak_lock(libcocoa_ref weak)
{
    return (__bridge_retained libcocoa_ref)((__bridge LibcocoaWeakObject *)weak).object;
}

libcocoa_ref libcocoa_window_observe_close(libcocoa_ref window, libcocoa_callback callback, void *context)
{
    id observer = [NSNotificationCenter.defaultCenter
        addObserverForName:NSWindowWillCloseNotification object:(__bridge id)window queue:nil
        usingBlock:^(NSNotification *notification) {
            (void)notification;
            callback(context);
        }];
    return (__bridge_retained libcocoa_ref)observer;
}

void libcocoa_window_remove_observer(libcocoa_ref observer)
{
    if (observer) {
        id token = (__bridge_transfer id)observer;
        [NSNotificationCenter.defaultCenter removeObserver:token];
    }
}

bool libcocoa_window_is_visible_parent(libcocoa_ref window)
{
    NSWindow *native = (__bridge NSWindow *)window;
    return NSApp && [native isKindOfClass:NSWindow.class] && native.visible && !native.miniaturized;
}

bool libcocoa_window_has_sheet(libcocoa_ref window)
{
    return ((__bridge NSWindow *)window).attachedSheet != nil;
}

void *libcocoa_associated_context(libcocoa_ref object, const void *key)
{
    NSValue *value = objc_getAssociatedObject((__bridge id)object, key);
    return value.pointerValue;
}

void libcocoa_set_associated_context(libcocoa_ref object, const void *key, void *context)
{
    if (object) {
        NSValue *value = context ? [NSValue valueWithPointer:context] : nil;
        objc_setAssociatedObject((__bridge id)object, key, value, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    }
}

void libcocoa_enqueue_main(libcocoa_callback callback, void *context)
{
    dispatch_async_f(dispatch_get_main_queue(), context, callback);
}

API_AVAILABLE(macos(11.0))
static libcocoa_ref file_types(const char *const *extensions, size_t count)
{
    NSMutableCharacterSet *invalid = [NSCharacterSet.whitespaceAndNewlineCharacterSet mutableCopy];
    [invalid formUnionWithCharacterSet:NSCharacterSet.controlCharacterSet];
    [invalid addCharactersInString:@"./\\:*?[]"];
    NSMutableArray<UTType *> *types = [NSMutableArray array];
    for (size_t i = 0; i < count; ++i) {
        if (!extensions[i]) {
            return NULL;
        }
        NSString *suffix = [NSString stringWithUTF8String:extensions[i]];
        if ([suffix hasPrefix:@"."]) {
            suffix = [suffix substringFromIndex:1];
        }
        if (suffix.length == 0 || [suffix rangeOfCharacterFromSet:invalid].location != NSNotFound) {
            return NULL;
        }
        UTType *type = [UTType typeWithFilenameExtension:suffix.lowercaseString];
        if (!type) {
            return NULL;
        }
        if (![types containsObject:type]) {
            [types addObject:type];
        }
    }
    return (__bridge_retained libcocoa_ref)types;
}

libcocoa_ref libcocoa_file_types(const char *const *extensions, size_t count)
{
    if (@available(macOS 11.0, *)) {
        return file_types(extensions, count);
    }
    return NULL;
}

libcocoa_ref libcocoa_directory_url(libcocoa_ref path)
{
    return (__bridge_retained libcocoa_ref)[NSURL fileURLWithPath:(__bridge NSString *)path isDirectory:YES];
}

const char *libcocoa_url_native_path(libcocoa_ref url)
{
    NSURL *native = (__bridge NSURL *)url;
    return [native isKindOfClass:NSURL.class] && native.isFileURL ? native.fileSystemRepresentation : NULL;
}

libcocoa_ref libcocoa_file_panel(bool open_panel, bool multiple)
{
    NSSavePanel *panel;
    if (open_panel) {
        NSOpenPanel *open = NSOpenPanel.openPanel;
        open.canChooseFiles = YES;
        open.canChooseDirectories = NO;
        open.allowsMultipleSelection = multiple;
        panel = open;
    } else {
        panel = NSSavePanel.savePanel;
    }
    return (__bridge_retained libcocoa_ref)panel;
}

void libcocoa_file_panel_choose_directories(libcocoa_ref panel)
{
    NSOpenPanel *open_panel = (__bridge NSOpenPanel *)panel;
    if (![open_panel isKindOfClass:[NSOpenPanel class]]) return;
    [open_panel setCanChooseDirectories:YES];
    [open_panel setCanChooseFiles:NO];
}

void libcocoa_file_panel_configure(libcocoa_ref panel, libcocoa_ref title, libcocoa_ref directory,
                                   libcocoa_ref filename, libcocoa_ref types)
{
    NSSavePanel *native = (__bridge NSSavePanel *)panel;
    if (title) {
        native.title = (__bridge NSString *)title;
        native.message = (__bridge NSString *)title;
    }
    if (directory) {
        native.directoryURL = (__bridge NSURL *)directory;
    }
    if (filename) {
        native.nameFieldStringValue = (__bridge NSString *)filename;
    }
    if (@available(macOS 11.0, *)) {
        native.allowedContentTypes = (__bridge NSArray<UTType *> *)types;
    }
    native.allowsOtherFileTypes = NO;
}

libcocoa_ref libcocoa_file_panel_urls(libcocoa_ref panel, bool open)
{
    if (open) {
        return (__bridge_retained libcocoa_ref)[((__bridge NSOpenPanel *)panel).URLs copy];
    }
    NSURL *url = ((__bridge NSSavePanel *)panel).URL;
    NSArray *urls = url ? @[url] : @[];
    return (__bridge_retained libcocoa_ref)urls;
}

void libcocoa_file_panel_cancel(libcocoa_ref panel)
{
    [(__bridge NSSavePanel *)panel cancel:nil];
}

bool libcocoa_file_panel_begin(libcocoa_ref panel, libcocoa_ref parent,
                               libcocoa_panel_callback callback, libcocoa_callback dispose,
                               void *context)
{
    LibcocoaPanelCallback *handler = [LibcocoaPanelCallback new];
    if (!handler) {
        return false;
    }
    handler->respond = callback;
    handler->dispose = dispose;
    handler->context = context;
    [(__bridge NSSavePanel *)panel beginSheetModalForWindow:(__bridge NSWindow *)parent
                                        completionHandler:^(NSModalResponse response) {
        handler->respond(handler->context, response);
    }];
    return true;
}

long libcocoa_alert_choose(const char *message, const char *detail,
                           const char *const *buttons, size_t count)
{
    if (!NSThread.isMainThread || !message || !buttons || !count || count > 3) return -1;
    @autoreleasepool {
        NSAlert *alert = [[NSAlert alloc] init];
        alert.messageText = @(message) ?: @"";
        if (detail) alert.informativeText = @(detail) ?: @"";
        for (size_t i = 0; i < count; ++i) [alert addButtonWithTitle:@(buttons[i]) ?: @""];
        const NSModalResponse response = [alert runModal];
        return response >= NSAlertFirstButtonReturn ? (long)(response - NSAlertFirstButtonReturn) : -1;
    }
}
