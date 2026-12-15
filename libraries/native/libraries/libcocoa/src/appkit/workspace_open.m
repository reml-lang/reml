#import <AppKit/AppKit.h>
#import <dispatch/dispatch.h>

#include "libcocoa/workspace.h"

bool libcocoa_workspace_open_urls_in_app(libcocoa_ref urls, libcocoa_ref app_url,
                                         libcocoa_workspace_open_callback callback, void *context)
{
    if (@available(macOS 10.15, *)) {
        NSArray *source = (__bridge NSArray *)urls;
        NSURL *application = (__bridge NSURL *)app_url;
        if (!callback || ![source isKindOfClass:NSArray.class] || source.count == 0 ||
            ![application isKindOfClass:NSURL.class] || !application.isFileURL) {
            return false;
        }
        NSArray<NSURL *> *locations = [source copy];
        for (id location in locations) {
            if (![location isKindOfClass:NSURL.class] || ![location scheme]) {
                return false;
            }
        }

        NSWorkspaceOpenConfiguration *configuration = NSWorkspaceOpenConfiguration.configuration;
        configuration.promptsUserIfNeeded = NO;
        configuration.allowsRunningApplicationSubstitution = NO;
        [NSWorkspace.sharedWorkspace openURLs:locations withApplicationAtURL:application
            configuration:configuration completionHandler:^(NSRunningApplication *app, NSError *error) {
                dispatch_async(dispatch_get_main_queue(), ^{
                    callback(context, (__bridge libcocoa_ref)app, error.localizedDescription.UTF8String);
                });
            }];
        return true;
    }
    return false;
}
