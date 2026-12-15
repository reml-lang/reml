#import <AppKit/AppKit.h>

#include "libcocoa/text_layout.h"

@interface LibcocoaTextLayout : NSObject {
@public
    NSTextStorage *storage;
    NSLayoutManager *manager;
    NSTextContainer *container;
    NSFont *font;
    double inset;
    double emptyLineHeight;
}
@end

@implementation LibcocoaTextLayout
@end

libcocoa_ref libcocoa_text_layout_create(double font_size, double inset, double empty_line_height)
{
    if (!isfinite(font_size) || font_size <= 0 || !isfinite(inset) || inset < 0 ||
        !isfinite(empty_line_height) || empty_line_height <= 0) return NULL;
    LibcocoaTextLayout *layout = [LibcocoaTextLayout new];
    layout->storage = [NSTextStorage new];
    layout->manager = [NSLayoutManager new];
    layout->container = [[NSTextContainer alloc] initWithContainerSize:NSMakeSize(1, CGFLOAT_MAX)];
    layout->container.lineFragmentPadding = 0;
    layout->font = [NSFont systemFontOfSize:font_size];
    layout->inset = inset;
    layout->emptyLineHeight = empty_line_height;
    [layout->manager addTextContainer:layout->container];
    [layout->storage addLayoutManager:layout->manager];
    return (__bridge_retained libcocoa_ref)layout;
}

static bool valid_range(NSUInteger length, libcocoa_text_range range)
{
    return range.location <= length && range.length <= length - range.location;
}

bool libcocoa_text_layout_set_text(libcocoa_ref ref, const char *bytes, size_t length,
                                  libcocoa_text_range underline)
{
    LibcocoaTextLayout *layout = (__bridge LibcocoaTextLayout *)ref;
    NSString *text = [[NSString alloc] initWithBytes:bytes length:length encoding:NSUTF8StringEncoding];
    if (!text || (underline.location != LIBCOCOA_TEXT_NOT_FOUND && !valid_range(text.length, underline))) {
        return false;
    }
    [layout->storage setAttributedString:[[NSAttributedString alloc] initWithString:text attributes:@{
        NSFontAttributeName: layout->font, NSForegroundColorAttributeName: NSColor.textColor,
    }]];
    if (underline.location != LIBCOCOA_TEXT_NOT_FOUND && underline.length) {
        [layout->storage addAttribute:NSUnderlineStyleAttributeName value:@(NSUnderlineStyleSingle)
                               range:NSMakeRange(underline.location, underline.length)];
    }
    return true;
}

double libcocoa_text_layout_resize(libcocoa_ref ref, double width)
{
    LibcocoaTextLayout *layout = (__bridge LibcocoaTextLayout *)ref;
    layout->container.containerSize = NSMakeSize(fmax(1, width - 2 * layout->inset), CGFLOAT_MAX);
    [layout->manager ensureLayoutForTextContainer:layout->container];
    return NSMaxY([layout->manager usedRectForTextContainer:layout->container]) + 2 * layout->inset;
}

static NSRect caret_at(LibcocoaTextLayout *layout, NSUInteger character)
{
    NSLayoutManager *manager = layout->manager;
    NSTextContainer *container = layout->container;
    const double inset = layout->inset;
    if (character == layout->storage.length && manager.extraLineFragmentTextContainer == container) {
        const NSRect extra = manager.extraLineFragmentUsedRect;
        return NSMakeRect(inset + extra.origin.x, inset + extra.origin.y, 1,
                          fmax(extra.size.height, layout->emptyLineHeight));
    }
    if (manager.numberOfGlyphs == 0) return NSMakeRect(inset, inset, 1, layout->emptyLineHeight);

    const bool atEnd = character == layout->storage.length;
    const NSUInteger glyph = atEnd ? manager.numberOfGlyphs - 1 : [manager glyphIndexForCharacterAtIndex:character];
    const NSRect line = [manager lineFragmentRectForGlyphAtIndex:glyph effectiveRange:NULL];
    const NSPoint location = [manager locationForGlyphAtIndex:glyph];
    const double x = atEnd ? NSMaxX([manager boundingRectForGlyphRange:NSMakeRange(glyph, 1)
                                                       inTextContainer:container]) : NSMinX(line) + location.x;
    return NSMakeRect(inset + x, inset + NSMinY(line), 1, NSHeight(line));
}

size_t libcocoa_text_layout_character(libcocoa_ref ref, double x, double y)
{
    LibcocoaTextLayout *layout = (__bridge LibcocoaTextLayout *)ref;
    NSLayoutManager *manager = layout->manager;
    NSTextContainer *container = layout->container;
    [manager ensureLayoutForTextContainer:container];
    if (!layout->storage.length || y >= NSMaxY([manager usedRectForTextContainer:container]) + layout->inset) {
        return layout->storage.length;
    }
    CGFloat fraction;
    const NSPoint point = NSMakePoint(x - layout->inset, y - layout->inset);
    const NSUInteger index = [manager characterIndexForPoint:point inTextContainer:container
                       fractionOfDistanceBetweenInsertionPoints:&fraction];
    if (index >= layout->storage.length) return index;
    const NSRange grapheme = [layout->storage.string rangeOfComposedCharacterSequenceAtIndex:index];
    return fraction >= 0.5 ? NSMaxRange(grapheme) : grapheme.location;
}

bool libcocoa_text_layout_first_rect(libcocoa_ref ref, libcocoa_text_range requested,
                                    libcocoa_text_range *actual, libcocoa_text_rect *out)
{
    LibcocoaTextLayout *layout = (__bridge LibcocoaTextLayout *)ref;
    if (!valid_range(layout->storage.length, requested)) return false;
    NSLayoutManager *manager = layout->manager;
    NSTextContainer *container = layout->container;
    [manager ensureLayoutForTextContainer:container];
    NSRect box = caret_at(layout, requested.location);
    *actual = (libcocoa_text_range){requested.location, 0};
    if (requested.length) {
        NSRange glyphs = [manager glyphRangeForCharacterRange:NSMakeRange(requested.location, requested.length)
                                         actualCharacterRange:NULL];
        if (glyphs.length) {
            NSRange line;
            [manager lineFragmentRectForGlyphAtIndex:glyphs.location effectiveRange:&line];
            glyphs = NSIntersectionRange(glyphs, line);
            box = NSOffsetRect([manager boundingRectForGlyphRange:glyphs inTextContainer:container],
                               layout->inset, layout->inset);
            const NSRange covered = [manager characterRangeForGlyphRange:glyphs actualGlyphRange:NULL];
            const NSUInteger end = MIN(NSMaxRange(covered), requested.location + requested.length);
            if (end > requested.location) actual->length = end - requested.location;
        }
    }
    *out = (libcocoa_text_rect){NSMinX(box), NSMinY(box), NSWidth(box), NSHeight(box)};
    return true;
}

void libcocoa_text_layout_draw(libcocoa_ref ref, libcocoa_text_rect dirty, libcocoa_text_range selection,
                               bool highlight_selection, bool show_caret)
{
    LibcocoaTextLayout *layout = (__bridge LibcocoaTextLayout *)ref;
    NSLayoutManager *manager = layout->manager;
    NSTextContainer *container = layout->container;
    const double inset = layout->inset;
    [NSColor.textBackgroundColor setFill];
    NSRectFill(NSMakeRect(dirty.x, dirty.y, dirty.width, dirty.height));
    const bool valid = valid_range(layout->storage.length, selection);
    const NSRange glyphs = [manager glyphRangeForTextContainer:container];
    if (valid && selection.length && highlight_selection) {
        const NSRange range = NSMakeRange(selection.location, selection.length);
        const NSRange highlighted = [manager glyphRangeForCharacterRange:range actualCharacterRange:NULL];
        [NSColor.selectedTextBackgroundColor setFill];
        [manager enumerateEnclosingRectsForGlyphRange:highlighted withinSelectedGlyphRange:highlighted
                                      inTextContainer:container usingBlock:^(NSRect box, BOOL *stop) {
            (void)stop;
            NSRectFill(NSOffsetRect(box, inset, inset));
        }];
    }
    [manager drawGlyphsForGlyphRange:glyphs atPoint:NSMakePoint(inset, inset)];
    if (valid && !selection.length && show_caret) {
        [NSColor.textColor setFill];
        NSRectFill(caret_at(layout, selection.location));
    }
}

size_t libcocoa_utf16_length(const void *utf8, size_t size)
{
    return [[NSString alloc] initWithBytes:utf8 length:size encoding:NSUTF8StringEncoding].length;
}

size_t libcocoa_string_utf16_length(libcocoa_ref string) { return ((__bridge NSString *)string).length; }

size_t libcocoa_string_utf8_offset(libcocoa_ref ref, size_t character)
{
    NSString *string = (__bridge NSString *)ref;
    if (character > string.length) return LIBCOCOA_TEXT_NOT_FOUND;
    return [[string substringToIndex:character] lengthOfBytesUsingEncoding:NSUTF8StringEncoding];
}

libcocoa_text_range libcocoa_string_grapheme(libcocoa_ref ref, size_t character)
{
    NSString *string = (__bridge NSString *)ref;
    if (character >= string.length) return (libcocoa_text_range){LIBCOCOA_TEXT_NOT_FOUND, 0};
    const NSRange range = [string rangeOfComposedCharacterSequenceAtIndex:character];
    return (libcocoa_text_range){range.location, range.length};
}
