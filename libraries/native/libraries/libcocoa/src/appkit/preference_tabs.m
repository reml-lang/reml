#import <AppKit/AppKit.h>
#import <objc/runtime.h>

#include "libcocoa/preference_tabs.h"

#include <math.h>

static const CGFloat MARGIN = 20;
static char tabs_key;

@interface LibcocoaPreferenceTabs : NSObject <NSToolbarDelegate> {
@public
    __weak NSWindow *window;
    NSArray<NSString *> *titles, *symbols, *identifiers;
    NSArray<NSView *> *views;
    NSView *content;
    NSUInteger selected;
    CGFloat width;
}
- (void)select:(NSToolbarItem *)item;
- (void)show:(NSUInteger)index animate:(BOOL)animate;
@end

@implementation LibcocoaPreferenceTabs

- (NSArray<NSToolbarItemIdentifier> *)toolbarAllowedItemIdentifiers:(NSToolbar *)toolbar
{
    (void)toolbar;
    return identifiers;
}

- (NSArray<NSToolbarItemIdentifier> *)toolbarDefaultItemIdentifiers:(NSToolbar *)toolbar
{
    (void)toolbar;
    return identifiers;
}

- (NSArray<NSToolbarItemIdentifier> *)toolbarSelectableItemIdentifiers:(NSToolbar *)toolbar
{
    (void)toolbar;
    return identifiers;
}

- (NSToolbarItem *)toolbar:(NSToolbar *)toolbar itemForItemIdentifier:(NSToolbarItemIdentifier)identifier
    willBeInsertedIntoToolbar:(BOOL)flag
{
    (void)toolbar;
    (void)flag;
    const NSUInteger index = [identifiers indexOfObject:identifier];
    if (index == NSNotFound) return nil;
    NSToolbarItem *item = [[NSToolbarItem alloc] initWithItemIdentifier:identifier];
    item.label = titles[index];
    if (@available(macOS 11.0, *)) {
        if (symbols[index].length) {
            item.image = [NSImage imageWithSystemSymbolName:symbols[index] accessibilityDescription:titles[index]];
        }
    }
    item.target = self;
    item.action = @selector(select:);
    return item;
}

- (void)select:(NSToolbarItem *)item
{
    const NSUInteger index = [identifiers indexOfObject:item.itemIdentifier];
    if (index != NSNotFound && index != selected) [self show:index animate:window.visible];
}

- (void)show:(NSUInteger)index animate:(BOOL)animate
{
    NSWindow *owner = window;
    if (!owner) return;
    for (NSView *view in content.subviews.copy) [view removeFromSuperview];
    selected = index;
    owner.toolbar.selectedItemIdentifier = identifiers[index];
    owner.title = titles[index];

    NSView *pane = views[index];
    pane.translatesAutoresizingMaskIntoConstraints = NO;
    const CGFloat height = ceil(pane.fittingSize.height) + 2 * MARGIN;
    /* Resize around the old pane being gone, keeping the top edge in place. */
    const CGFloat change = height - owner.contentView.frame.size.height;
    NSRect frame = owner.frame;
    frame.size.height += change;
    frame.origin.y -= change;
    frame.size.width += width - owner.contentView.frame.size.width;
    [owner setFrame:frame display:YES animate:animate];

    [content addSubview:pane];
    [NSLayoutConstraint activateConstraints:@[
        [pane.topAnchor constraintEqualToAnchor:content.topAnchor constant:MARGIN],
        [pane.centerXAnchor constraintEqualToAnchor:content.centerXAnchor],
        [pane.leadingAnchor constraintGreaterThanOrEqualToAnchor:content.leadingAnchor constant:MARGIN],
    ]];
}

@end

static LibcocoaPreferenceTabs *tabs_of(libcocoa_ref window)
{
    NSWindow *native = (__bridge NSWindow *)window;
    return [native isKindOfClass:NSWindow.class] ? objc_getAssociatedObject(native, &tabs_key) : nil;
}

bool libcocoa_window_set_preference_tabs(libcocoa_ref window, const libcocoa_preference_pane *panes,
                                         size_t count, double width)
{
    NSWindow *native = (__bridge NSWindow *)window;
    if (!NSThread.isMainThread || ![native isKindOfClass:NSWindow.class] || native.toolbar || !panes || !count ||
        !isfinite(width) || width <= 2 * MARGIN) {
        return false;
    }
    if (@available(macOS 11.0, *)) {
        NSMutableArray<NSString *> *titles = [NSMutableArray array], *symbols = [NSMutableArray array],
                                   *identifiers = [NSMutableArray array];
        NSMutableArray<NSView *> *views = [NSMutableArray array];
        for (size_t i = 0; i < count; ++i) {
            NSString *title = panes[i].title ? [NSString stringWithUTF8String:panes[i].title] : nil;
            NSString *symbol = panes[i].symbol ? [NSString stringWithUTF8String:panes[i].symbol] : @"";
            NSView *view = (__bridge NSView *)panes[i].view;
            if (!title || !symbol || ![view isKindOfClass:NSView.class] || view.superview || view.window ||
                [views containsObject:view]) {
                return false;
            }
            [titles addObject:title];
            [symbols addObject:symbol];
            [views addObject:view];
            [identifiers addObject:[NSString stringWithFormat:@"libcocoa.pane.%zu", i]];
        }
        LibcocoaPreferenceTabs *tabs = [LibcocoaPreferenceTabs new];
        tabs->window = native;
        tabs->titles = titles;
        tabs->symbols = symbols;
        tabs->identifiers = identifiers;
        tabs->views = views;
        tabs->width = width;
        tabs->content = [[NSView alloc] initWithFrame:native.contentView.frame];
        objc_setAssociatedObject(native, &tabs_key, tabs, OBJC_ASSOCIATION_RETAIN_NONATOMIC);

        native.styleMask &= ~(NSWindowStyleMaskResizable | NSWindowStyleMaskMiniaturizable);
        native.contentView = tabs->content;
        NSToolbar *toolbar = [[NSToolbar alloc] initWithIdentifier:@"libcocoa.preferences"];
        toolbar.delegate = tabs;
        toolbar.allowsUserCustomization = NO;
        toolbar.displayMode = NSToolbarDisplayModeIconAndLabel;
        native.toolbar = toolbar;
        native.toolbarStyle = NSWindowToolbarStylePreference;
        [tabs show:0 animate:NO];
        return true;
    }
    return false;
}

bool libcocoa_window_select_preference_tab(libcocoa_ref window, size_t index)
{
    LibcocoaPreferenceTabs *tabs = tabs_of(window);
    if (!tabs || index >= tabs->views.count) return false;
    if (index != tabs->selected) [tabs show:index animate:NO];
    return true;
}

long libcocoa_window_preference_tab(libcocoa_ref window)
{
    LibcocoaPreferenceTabs *tabs = tabs_of(window);
    return tabs ? (long)tabs->selected : -1;
}
