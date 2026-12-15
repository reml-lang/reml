#import <AppKit/AppKit.h>
#import <QuartzCore/CAMetalLayer.h>
#import <QuartzCore/CATransaction.h>
#import "gpusurface_macos.h"

/* 入力ビューのイベントを遮らない描画専用の子ビュー。 */
@interface GPPresentationView : NSView
@end
@implementation GPPresentationView
- (NSView *)hitTest:(NSPoint)point { return nil; }
@end

gp_metal_view *gp_metal_attach(void *native_parent)
{
    NSView *parent = (NSView *)native_parent;
    if (!parent || ![NSThread isMainThread]) return NULL;
    GPPresentationView *view = [[GPPresentationView alloc] initWithFrame:parent.bounds];
    view.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
    view.layer = [CAMetalLayer layer];
    view.wantsLayer = YES;
    [parent addSubview:view];
    return (gp_metal_view *)view;
}

void *gp_metal_layer(gp_metal_view *opaque, double scale, uint32_t width, uint32_t height)
{
    NSView *view = (NSView *)opaque;
    [view.superview layoutSubtreeIfNeeded];
    CAMetalLayer *layer = (CAMetalLayer *)view.layer;
    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    view.frame = view.superview.bounds;
    layer.contentsScale = scale;
    layer.drawableSize = CGSizeMake(width, height);
    [CATransaction commit];
    [CATransaction flush];
    return layer;
}

void gp_metal_release(gp_metal_view *opaque)
{
    NSView *view = (NSView *)opaque;
    [view removeFromSuperview];
    [view release];
}
