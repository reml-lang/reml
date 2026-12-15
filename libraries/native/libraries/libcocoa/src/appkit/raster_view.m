#import <AppKit/AppKit.h>

#include "libcocoa/raster_view.h"

@interface LibcocoaRasterView : NSView {
@public
    libcocoa_raster_callbacks callbacks;
    void *callbackContext;
    uint32_t background;
}
- (void)geometryChanged;
@end

@implementation LibcocoaRasterView
- (BOOL)isFlipped { return YES; }
- (BOOL)isOpaque { return YES; }
- (NSView *)hitTest:(NSPoint)point { (void)point; return nil; }

- (void)geometryChanged
{
    if (!callbackContext || !self.superview) return;
    NSRect bounds = self.bounds;
    const double scale = self.window ? self.window.backingScaleFactor : 1;
    callbacks.geometry(callbackContext, NSWidth(bounds), NSHeight(bounds), scale);
}

- (void)setFrameSize:(NSSize)size
{
    [super setFrameSize:size];
    [self geometryChanged];
}

- (void)viewDidMoveToWindow
{
    [super viewDidMoveToWindow];
    [self geometryChanged];
}

- (void)viewDidChangeBackingProperties
{
    [super viewDidChangeBackingProperties];
    [self geometryChanged];
}

- (void)drawRect:(NSRect)rect
{
    rect = NSIntersectionRect(rect, self.bounds);
    if (NSIsEmptyRect(rect)) return;
    libcocoa_drawing_ref drawing = libcocoa_drawing_current();
    if (!drawing) return;
    const libcocoa_drawing_rect dirty = {NSMinX(rect), NSMinY(rect), NSWidth(rect), NSHeight(rect)};
    libcocoa_drawing_begin(drawing, dirty, background, 1);
    libcocoa_drawing_rectangle(drawing, dirty, false);
    libcocoa_drawing_end(drawing);
    if (callbackContext) callbacks.draw(callbackContext, drawing, dirty);
}

@end

libcocoa_ref libcocoa_raster_view_create(uint32_t background_rgb, const libcocoa_raster_callbacks *callbacks,
                                        void *context)
{
    if (!NSThread.isMainThread || !context || !callbacks || !callbacks->geometry || !callbacks->draw) return NULL;
    LibcocoaRasterView *view = [[LibcocoaRasterView alloc] initWithFrame:NSZeroRect];
    if (!view) return NULL;
    view->background = background_rgb | UINT32_C(0xff000000);
    view->callbacks = *callbacks;
    view->callbackContext = context;
    view.clipsToBounds = YES;
    view.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
    return (__bridge_retained libcocoa_ref)view;
}

bool libcocoa_raster_view_attach(libcocoa_ref ref, libcocoa_ref host)
{
    LibcocoaRasterView *view = (__bridge LibcocoaRasterView *)ref;
    id parent = (__bridge id)host;
    if (!view || !view->callbackContext || view.superview || ![parent isKindOfClass:NSView.class]) return false;
    view.frame = [parent bounds];
    [parent addSubview:view positioned:NSWindowBelow relativeTo:nil];
    [view geometryChanged];
    view.needsDisplay = YES;
    return true;
}

void libcocoa_raster_view_detach(libcocoa_ref ref)
{
    LibcocoaRasterView *view = (__bridge LibcocoaRasterView *)ref;
    if (!view) return;
    view->callbackContext = NULL;
    [view removeFromSuperview];
}

void libcocoa_raster_view_invalidate(libcocoa_ref ref, libcocoa_drawing_rect dirty)
{
    [(__bridge NSView *)ref setNeedsDisplayInRect:NSMakeRect(dirty.x, dirty.y, dirty.width, dirty.height)];
}
