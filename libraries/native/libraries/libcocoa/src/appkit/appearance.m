#import <AppKit/AppKit.h>

#include "libcocoa/appearance.h"

static char observation;

static bool dark_now(void)
{
    if (@available(macOS 10.14, *)) {
        NSAppearanceName name = [NSApp.effectiveAppearance
            bestMatchFromAppearancesWithNames:@[NSAppearanceNameAqua, NSAppearanceNameDarkAqua]];
        return [name isEqualToString:NSAppearanceNameDarkAqua];
    }
    return false;
}

@interface LibcocoaAppearanceObserver : NSObject {
@public
    void (*changed)(void *context, bool dark);
    void *context;
    bool dark;
}
@end

@implementation LibcocoaAppearanceObserver
- (void)observeValueForKeyPath:(NSString *)path ofObject:(id)object change:(NSDictionary *)change
                       context:(void *)which
{
    if (which != &observation) {
        [super observeValueForKeyPath:path ofObject:object change:change context:which];
        return;
    }
    const bool next = dark_now();
    if (next == dark) return;
    dark = next;
    if (changed) changed(context, next);
}
@end

static LibcocoaAppearanceObserver *observer;

bool libcocoa_application_set_appearance(libcocoa_window_appearance appearance)
{
    if (!NSThread.isMainThread || !NSApp) return false;
    if (@available(macOS 10.14, *)) {
        switch (appearance) {
        case LIBCOCOA_APPEARANCE_SYSTEM: NSApp.appearance = nil; return true;
        case LIBCOCOA_APPEARANCE_LIGHT:
            NSApp.appearance = [NSAppearance appearanceNamed:NSAppearanceNameAqua];
            return true;
        case LIBCOCOA_APPEARANCE_DARK:
            NSApp.appearance = [NSAppearance appearanceNamed:NSAppearanceNameDarkAqua];
            return true;
        }
    }
    return false;
}

bool libcocoa_application_is_dark(void) { return NSThread.isMainThread && NSApp && dark_now(); }

bool libcocoa_application_observe_appearance(void (*changed)(void *context, bool dark), void *context)
{
    if (!NSThread.isMainThread || !NSApp) return false;
    if (@available(macOS 10.14, *)) {
        if (observer) {
            [NSApp removeObserver:observer forKeyPath:@"effectiveAppearance" context:&observation];
            observer = nil;
        }
        if (!changed) return true;
        observer = [LibcocoaAppearanceObserver new];
        observer->changed = changed;
        observer->context = context;
        observer->dark = dark_now();
        [NSApp addObserver:observer forKeyPath:@"effectiveAppearance" options:0 context:&observation];
        return true;
    }
    return false;
}
