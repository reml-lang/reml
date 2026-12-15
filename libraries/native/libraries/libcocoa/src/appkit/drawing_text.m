#import <AppKit/AppKit.h>

#include "libcocoa/drawing.h"

libcocoa_drawing_ref libcocoa_drawing_current(void)
{
    return (libcocoa_drawing_ref)NSGraphicsContext.currentContext.CGContext;
}

void libcocoa_drawing_text(libcocoa_drawing_rect rect, const char *text, const char *font_family,
                           double size, uint32_t argb, bool centered)
{
    NSString *label = [NSString stringWithUTF8String:text];
    NSFont *font = font_family ? [NSFont fontWithName:[NSString stringWithUTF8String:font_family]
                                                size:size] : nil;
    if (!font) font = [NSFont systemFontOfSize:size];
    NSColor *color = [NSColor colorWithSRGBRed:((argb >> 16) & 255) / 255.0
                                        green:((argb >> 8) & 255) / 255.0
                                         blue:(argb & 255) / 255.0 alpha:(argb >> 24) / 255.0];
    NSMutableParagraphStyle *style = [NSMutableParagraphStyle new];
    style.alignment = centered ? NSTextAlignmentCenter : NSTextAlignmentLeft;
    style.lineBreakMode = NSLineBreakByTruncatingTail;
    NSDictionary *attributes = @{NSFontAttributeName:font, NSForegroundColorAttributeName:color,
                                 NSParagraphStyleAttributeName:style};
    const CGFloat height = [label sizeWithAttributes:attributes].height;
    NSRect line = NSMakeRect(rect.x, rect.y + (rect.height - height) / 2, rect.width, height);
    [label drawInRect:line withAttributes:attributes];
}
