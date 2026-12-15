#include <libcocoa/libcocoa.h>
#include <libcocoa/scroll_view.h>
#include <libcocoa/views.h>

#include <math.h>
#include <stdio.h>
#include <stdlib.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

static CGRect visible_rect(libcocoa_ref scroll)
{
    SEL selector = ObjC_selRegisterName("documentVisibleRect");
#if defined(__x86_64__)
    return ((CGRect (*)(id, SEL))objc_msgSend_stret)((id)scroll, selector);
#else
    return ((CGRect (*)(id, SEL))objc_msgSend)((id)scroll, selector);
#endif
}

typedef struct { CGFloat top, left, bottom, right; } EdgeInsets;

static EdgeInsets read_insets(libcocoa_ref scroll, const char *property)
{
    SEL get = sel_registerName(property);
#if defined(__x86_64__)
    return ((EdgeInsets (*)(id, SEL))objc_msgSend_stret)((id)scroll, get);
#else
    return ((EdgeInsets (*)(id, SEL))objc_msgSend)((id)scroll, get);
#endif
}

static BOOL flipped_document(id view, SEL selector)
{
    (void)view;
    (void)selector;
    return YES;
}

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(NSApplication_sharedApplication());
    libcocoa_ref document = libcocoa_view_create(0, 0, 800, 800);
    CHECK(document && !libcocoa_scroll_view_create(NULL, true, true));
    libcocoa_ref scroll = libcocoa_scroll_view_create(document, true, true);
    CHECK(scroll && !libcocoa_scroll_view_create(document, true, true));
    SEL style = sel_registerName("scrollerStyle");
    NSInteger (*get_style)(id, SEL) = (NSInteger (*)(id, SEL))objc_msgSend;
    NSInteger preferred = get_style((id)scroll, style);
    CHECK(!libcocoa_scroll_view_set_scroller_style(document, LIBCOCOA_SCROLL_STYLE_LEGACY));
    CHECK(libcocoa_scroll_view_set_scroller_style(scroll, LIBCOCOA_SCROLL_STYLE_LEGACY));
    CHECK(get_style((id)scroll, style) == 0);
    CHECK(!libcocoa_scroll_view_set_scroller_style(scroll, (libcocoa_scroll_style)99));
    CHECK(get_style((id)scroll, style) == 0);
    CHECK(libcocoa_scroll_view_set_scroller_style(scroll, LIBCOCOA_SCROLL_STYLE_OVERLAY));
    CHECK(get_style((id)scroll, style) == 1);
    CHECK(libcocoa_scroll_view_set_scroller_style(scroll, (libcocoa_scroll_style)preferred));
    CHECK(libcocoa_scroll_view_set_scroller_insets(scroll, 10.5, 7, 9, 1));
    CHECK(!libcocoa_scroll_view_set_scroller_insets(scroll, 0, NAN, 0, 0));
    CHECK(!libcocoa_scroll_view_set_scroller_insets(scroll, 0, 0, -1, 0));
    EdgeInsets inset = read_insets(scroll, "scrollerInsets");
    CHECK(inset.top == 10.5 && inset.left == 7 && inset.bottom == 9 && inset.right == 1);
    CHECK(libcocoa_scroll_view_set_scroller_insets(scroll, 0, 0, 0, 0));
    inset = read_insets(scroll, "scrollerInsets");
    CHECK(inset.top == 0 && inset.left == 0 && inset.bottom == 0 && inset.right == 0);
    CHECK(!libcocoa_scroll_view_set_content_insets(document, 11, 3, 7, 9));
    CHECK(libcocoa_scroll_view_set_content_insets(scroll, 11, 3, 7, 9));
    CHECK(!libcocoa_scroll_view_set_content_insets(scroll, 0, 1, -2, 0));
    CHECK(!((BOOL (*)(id, SEL))objc_msgSend)((id)scroll, sel_registerName("automaticallyAdjustsContentInsets")));
    inset = read_insets(scroll, "contentInsets");
    CHECK(inset.top == 11 && inset.left == 3 && inset.bottom == 7 && inset.right == 9);
    CHECK(libcocoa_scroll_view_set_content_insets(scroll, 0, 0, 0, 0));
    CHECK(!libcocoa_scroll_view_set_scrollers(document, true, true));
    CHECK(libcocoa_scroll_view_set_scrollers(scroll, true, false));
    CHECK(((BOOL (*)(id, SEL))objc_msgSend)((id)scroll, sel_registerName("hasHorizontalScroller")));
    CHECK(!((BOOL (*)(id, SEL))objc_msgSend)((id)scroll, sel_registerName("hasVerticalScroller")));
    CHECK(libcocoa_scroll_view_set_scrollers(scroll, false, true));
    CHECK(!((BOOL (*)(id, SEL))objc_msgSend)((id)scroll, sel_registerName("hasHorizontalScroller")));
    CHECK(((BOOL (*)(id, SEL))objc_msgSend)((id)scroll, sel_registerName("hasVerticalScroller")));
    unsigned long (*get_border)(id, SEL) = (unsigned long (*)(id, SEL))objc_msgSend;
    SEL border = sel_registerName("borderType");
    CHECK(!libcocoa_scroll_view_set_border(document, LIBCOCOA_SCROLL_BORDER_LINE));
    CHECK(libcocoa_scroll_view_set_border(scroll, LIBCOCOA_SCROLL_BORDER_GROOVE));
    CHECK(get_border((id)scroll, border) == 3);
    CHECK(!libcocoa_scroll_view_set_border(scroll, (libcocoa_scroll_border)50));
    CHECK(get_border((id)scroll, border) == 3);
    CHECK(libcocoa_scroll_view_set_border(scroll, LIBCOCOA_SCROLL_BORDER_NONE));
    SEL hides_bars = sel_registerName("autohidesScrollers");
    BOOL (*get_flag)(id, SEL) = (BOOL (*)(id, SEL))objc_msgSend;
    CHECK(!libcocoa_scroll_view_set_autohides_scrollers(document, true));
    CHECK(libcocoa_scroll_view_set_autohides_scrollers(scroll, true));
    CHECK(get_flag((id)scroll, hides_bars));
    CHECK(libcocoa_scroll_view_set_autohides_scrollers(scroll, false));
    CHECK(!get_flag((id)scroll, hides_bars));
    id clip = ((id (*)(id, SEL))objc_msgSend)((id)scroll, sel_registerName("contentView"));
    CHECK(!libcocoa_scroll_view_set_draws_background(document, true));
    CHECK(libcocoa_scroll_view_set_draws_background(scroll, false));
    CHECK(!get_flag(clip, sel_registerName("drawsBackground")));
    CHECK(libcocoa_scroll_view_set_draws_background(scroll, true));
    CHECK(get_flag(clip, sel_registerName("drawsBackground")));
    libcocoa_release(document);

    CGRect first = CGRectMake(10, 10, 20, 20);
    CGRect last = CGRectMake(700, 700, 40, 40);
    libcocoa_scroll_view_reveal(scroll, 10, 10, 20, 20);
    CHECK(CGRectContainsRect(visible_rect(scroll), first));
    CHECK(libcocoa_scroll_view_reveal(scroll, 700, 700, 40, 40));
    CHECK(CGRectContainsRect(visible_rect(scroll), last));
    libcocoa_scroll_rect visible = {77, 0, 0, 0};
    CHECK(!libcocoa_scroll_view_get_visible_rect(NULL, &visible) && visible.x == 77);
    CHECK(!libcocoa_scroll_view_get_visible_rect(scroll, NULL));
    CHECK(libcocoa_scroll_view_get_visible_rect(scroll, &visible));
    CHECK(CGRectEqualToRect(CGRectMake(visible.x, visible.y, visible.width, visible.height), visible_rect(scroll)));
    CHECK(!libcocoa_scroll_view_reveal(scroll, 700, 700, 40, 40));
    CHECK(!libcocoa_scroll_view_reveal(scroll, NAN, 20, 20, 20));
    CHECK(!libcocoa_scroll_view_reveal(scroll, 20, 20, 20, -1));
    CHECK(CGRectContainsRect(visible_rect(scroll), last));
    CHECK(libcocoa_scroll_view_reveal(scroll, 10, 10, 20, 20));
    CHECK(CGRectContainsRect(visible_rect(scroll), first));
    CHECK(!libcocoa_scroll_view_scroll_to(NULL, 0, 0));
    CHECK(libcocoa_scroll_view_scroll_to(scroll, 60, 360));
    CHECK(libcocoa_scroll_view_get_visible_rect(scroll, &visible) && visible.x == 60 && visible.y == 360);
    CHECK(!libcocoa_scroll_view_scroll_to(scroll, NAN, 360));
    CHECK(CGRectGetMinX(visible_rect(scroll)) == 60);
    CHECK(libcocoa_scroll_view_scroll_to(scroll, -800, -800));
    CHECK(CGRectGetMinX(visible_rect(scroll)) == 0 && CGRectGetMinY(visible_rect(scroll)) == 0);
    CHECK(libcocoa_scroll_view_scroll_to(scroll, 4000, 4000));
    CHECK(CGRectGetMaxX(visible_rect(scroll)) == 800 && CGRectGetMaxY(visible_rect(scroll)) == 800);
    CHECK(libcocoa_scroll_view_enable_magnification(scroll, 0.5, 4));
    CHECK(libcocoa_scroll_view_magnification(scroll) == 1);
    CHECK(libcocoa_scroll_view_set_magnification(scroll, 2));
    CHECK(!libcocoa_scroll_view_set_magnification(scroll, 4.1));
    CHECK(!libcocoa_scroll_view_enable_magnification(scroll, 2, 1));
    CHECK(libcocoa_scroll_view_magnification(scroll) == 2);
    CHECK(libcocoa_scroll_view_enable_magnification(scroll, 5, 6));
    CHECK(libcocoa_scroll_view_magnification(scroll) == 5);
    CHECK(libcocoa_scroll_view_enable_magnification(scroll, 0.5, 1.25));
    CHECK(libcocoa_scroll_view_magnification(scroll) == 1.25);
    CHECK(!libcocoa_scroll_view_set_magnification(scroll, NAN));
    CGFloat (*line_distance)(id, SEL) = (CGFloat (*)(id, SEL))objc_msgSend;
    CHECK(!libcocoa_scroll_view_set_line_scroll(NULL, 28, 36));
    CHECK(libcocoa_scroll_view_set_line_scroll(scroll, 28, 36));
    CHECK(!libcocoa_scroll_view_set_line_scroll(scroll, 1, -1));
    CHECK(!libcocoa_scroll_view_set_line_scroll(scroll, INFINITY, 14));
    CHECK(line_distance((id)scroll, sel_registerName("horizontalLineScroll")) == 28);
    CHECK(line_distance((id)scroll, sel_registerName("verticalLineScroll")) == 36);
    CGFloat (*page_distance)(id, SEL) = (CGFloat (*)(id, SEL))objc_msgSend;
    CHECK(!libcocoa_scroll_view_set_page_overlap(NULL, 35, 50));
    CHECK(libcocoa_scroll_view_set_page_overlap(scroll, 35, 50));
    CHECK(!libcocoa_scroll_view_set_page_overlap(scroll, 1, -1));
    CHECK(!libcocoa_scroll_view_set_page_overlap(scroll, INFINITY, 14));
    CHECK(page_distance((id)scroll, sel_registerName("horizontalPageScroll")) == 35);
    CHECK(page_distance((id)scroll, sel_registerName("verticalPageScroll")) == 50);
    CHECK(libcocoa_scroll_view_enable_magnification(scroll, 0.5, 4));
    CHECK(libcocoa_scroll_view_set_magnification(scroll, 1));
    CHECK(libcocoa_scroll_view_scroll_to(scroll, 200, 180));
    CHECK(libcocoa_scroll_view_set_magnification_at(scroll, 2, 280, 240));
    CHECK(!libcocoa_scroll_view_set_magnification_at(scroll, 9, 280, 240));
    CHECK(!libcocoa_scroll_view_set_magnification_at(scroll, 1, INFINITY, 240));
    CHECK(libcocoa_scroll_view_magnification(scroll) == 2);
    CHECK(fabs(CGRectGetMinX(visible_rect(scroll)) - 240) <= 1);
    CHECK(fabs(CGRectGetMinY(visible_rect(scroll)) - 210) <= 1);
    CHECK(libcocoa_scroll_view_set_magnification(scroll, 1));
    CHECK(!libcocoa_scroll_view_magnify_to_fit(scroll, 1, 1, 0, 100));
    CHECK(!libcocoa_scroll_view_magnify_to_fit(scroll, NAN, 1, 100, 100));
    CHECK(libcocoa_scroll_view_magnify_to_fit(scroll, 360, 360, 80, 80));
    CHECK(libcocoa_scroll_view_magnification(scroll) > 1);
    CHECK(fabs(CGRectGetMidX(visible_rect(scroll)) - 400) <= 1);
    CHECK(fabs(CGRectGetMidY(visible_rect(scroll)) - 400) <= 1);
    SEL allows = sel_registerName("allowsMagnification");
    double current = libcocoa_scroll_view_magnification(scroll);
    CHECK(!libcocoa_scroll_view_set_magnification_gestures(NULL, false));
    CHECK(libcocoa_scroll_view_set_magnification_gestures(scroll, false));
    CHECK(!get_flag((id)scroll, allows));
    CHECK(libcocoa_scroll_view_magnification(scroll) == current);
    CHECK(libcocoa_scroll_view_set_magnification(scroll, 1));
    CHECK(libcocoa_scroll_view_set_magnification_gestures(scroll, true));
    CHECK(get_flag((id)scroll, allows));
    SEL predominant = sel_registerName("usesPredominantAxisScrolling");
    CHECK(!libcocoa_scroll_view_set_predominant_axis(NULL, false));
    CHECK(libcocoa_scroll_view_set_predominant_axis(scroll, false));
    CHECK(!get_flag((id)scroll, predominant));
    CHECK(libcocoa_scroll_view_set_predominant_axis(scroll, true));
    CHECK(get_flag((id)scroll, predominant));
    const libcocoa_rgba paper = {0.98, 0.91, 0.73, 1};
    const libcocoa_rgba invalid_paper = {2, 0, 0, 1};
    id (*get_background)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    SEL background_color = sel_registerName("backgroundColor");
    CHECK(!libcocoa_scroll_view_set_background_color(NULL, &paper));
    CHECK(libcocoa_scroll_view_set_draws_background(scroll, false));
    CHECK(libcocoa_scroll_view_set_background_color(scroll, &paper));
    id previous_color = get_background((id)scroll, background_color);
    CHECK(previous_color && !get_flag(clip, sel_registerName("drawsBackground")));
    CHECK(!libcocoa_scroll_view_set_background_color(scroll, &invalid_paper));
    CHECK(get_background((id)scroll, background_color) == previous_color);
    CHECK(libcocoa_scroll_view_set_background_color(scroll, NULL));
    SEL knob_style = sel_registerName("scrollerKnobStyle");
    CHECK(!libcocoa_scroll_view_set_knob_style(NULL, LIBCOCOA_SCROLL_KNOB_LIGHT));
    CHECK(libcocoa_scroll_view_set_knob_style(scroll, LIBCOCOA_SCROLL_KNOB_LIGHT));
    CHECK(!libcocoa_scroll_view_set_knob_style(scroll, (libcocoa_scroll_knob_style)99));
    CHECK(get_style((id)scroll, knob_style) == 2);
    CHECK(libcocoa_scroll_view_set_knob_style(scroll, LIBCOCOA_SCROLL_KNOB_DEFAULT));
    CHECK(get_style((id)scroll, knob_style) == 0);

    libcocoa_ref alternate_doc = libcocoa_view_create(0, 0, 620, 720);
    id (*get_doc)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    SEL document_view = sel_registerName("documentView");
    CHECK(alternate_doc && !libcocoa_scroll_view_set_document(NULL, alternate_doc));
    CHECK(!libcocoa_scroll_view_set_document(scroll, scroll));
    CHECK(!libcocoa_scroll_view_set_document(scroll, libcocoa_string_from_utf8("Not a view")));
    id original_doc = get_doc((id)scroll, document_view);
    CHECK(libcocoa_scroll_view_set_document(scroll, (libcocoa_ref)original_doc));
    CHECK(libcocoa_scroll_view_set_magnification(scroll, 1.25));
    CHECK(libcocoa_scroll_view_set_document(scroll, alternate_doc));
    libcocoa_release(alternate_doc);
    CHECK(get_doc((id)scroll, document_view) == (id)alternate_doc);
    CHECK(libcocoa_scroll_view_magnification(scroll) == 1.25);
    CHECK(libcocoa_scroll_view_set_document(scroll, NULL));
    CHECK(!get_doc((id)scroll, document_view));

    libcocoa_scroll_size viewport = {-1, -1};
    CHECK(!libcocoa_scroll_view_get_content_size(NULL, &viewport));
    CHECK(viewport.width == -1 && viewport.height == -1);
    CHECK(!libcocoa_scroll_view_get_content_size(scroll, NULL));
    libcocoa_ref sized_doc = libcocoa_view_create(0, 0, 800, 800);
    CHECK(sized_doc && libcocoa_scroll_view_set_document(scroll, sized_doc));
    libcocoa_release(sized_doc);
    CHECK(libcocoa_scroll_view_get_content_size(scroll, &viewport));
    CHECK(viewport.width > 0 && viewport.height > 0);
    CHECK(libcocoa_scroll_view_set_magnification(scroll, 2));
    libcocoa_scroll_size zoomed_viewport;
    CHECK(libcocoa_scroll_view_get_content_size(scroll, &zoomed_viewport));
    CHECK(zoomed_viewport.width == viewport.width && zoomed_viewport.height == viewport.height);
    CHECK(libcocoa_scroll_view_set_document(scroll, NULL));

    CHECK(!libcocoa_scroll_view_go_to_edge(scroll, LIBCOCOA_SCROLL_TOP));
    CHECK(libcocoa_scroll_view_set_magnification(scroll, 1));
    libcocoa_ref edge_doc = libcocoa_view_create(0, 0, 800, 800);
    CHECK(libcocoa_scroll_view_set_document(scroll, edge_doc));
    libcocoa_release(edge_doc);
    CHECK(libcocoa_scroll_view_scroll_to(scroll, 60, 360));
    CHECK(!libcocoa_scroll_view_go_to_edge(scroll, (libcocoa_scroll_vertical_edge)99));
    CHECK(libcocoa_scroll_view_go_to_edge(scroll, LIBCOCOA_SCROLL_TOP));
    CHECK(CGRectGetMinX(visible_rect(scroll)) == 60 && CGRectGetMaxY(visible_rect(scroll)) == 800);
    CHECK(libcocoa_scroll_view_go_to_edge(scroll, LIBCOCOA_SCROLL_BOTTOM));
    CHECK(CGRectGetMinX(visible_rect(scroll)) == 60 && CGRectGetMinY(visible_rect(scroll)) == 0);

    Class flipped_class = objc_allocateClassPair(objc_getClass("NSView"), "LibcocoaFlippedScrollDocument", 0);
    CHECK(flipped_class && class_addMethod(flipped_class, sel_registerName("isFlipped"), (IMP)flipped_document,
        OBJC_BOOL_IS_BOOL ? "B@:" : "c@:"));
    objc_registerClassPair(flipped_class);
    id flipped_doc = ((id (*)(Class, SEL))objc_msgSend)(flipped_class, sel_registerName("alloc"));
    flipped_doc = ((id (*)(id, SEL, CGRect))objc_msgSend)(flipped_doc, sel_registerName("initWithFrame:"),
        CGRectMake(0, 0, 800, 800));
    CHECK(libcocoa_scroll_view_set_document(scroll, (libcocoa_ref)flipped_doc));
    libcocoa_release((libcocoa_ref)flipped_doc);
    CHECK(libcocoa_scroll_view_scroll_to(scroll, 65, 350));
    CHECK(libcocoa_scroll_view_go_to_edge(scroll, LIBCOCOA_SCROLL_TOP));
    CHECK(CGRectGetMinX(visible_rect(scroll)) == 65 && CGRectGetMinY(visible_rect(scroll)) == 0);
    CHECK(libcocoa_scroll_view_go_to_edge(scroll, LIBCOCOA_SCROLL_BOTTOM));
    CHECK(CGRectGetMinX(visible_rect(scroll)) == 65 && CGRectGetMaxY(visible_rect(scroll)) == 800);

    SEL elastic_x = sel_registerName("horizontalScrollElasticity");
    SEL elastic_y = sel_registerName("verticalScrollElasticity");
    CHECK(!libcocoa_scroll_view_set_elasticity(NULL, LIBCOCOA_SCROLL_ELASTIC_ALLOWED, LIBCOCOA_SCROLL_ELASTIC_NONE));
    CHECK(libcocoa_scroll_view_set_elasticity(scroll, LIBCOCOA_SCROLL_ELASTIC_ALLOWED, LIBCOCOA_SCROLL_ELASTIC_NONE));
    CHECK(!libcocoa_scroll_view_set_elasticity(scroll, LIBCOCOA_SCROLL_ELASTIC_AUTOMATIC, (libcocoa_scroll_elasticity)99));
    CHECK(get_style((id)scroll, elastic_x) == 2 && get_style((id)scroll, elastic_y) == 1);

    SEL auto_insets = sel_registerName("automaticallyAdjustsContentInsets");
    CHECK(!libcocoa_scroll_view_set_automatic_content_insets(NULL, true));
    CHECK(libcocoa_scroll_view_set_content_insets(scroll, 18, 12, 7, 12));
    CHECK(!get_flag((id)scroll, auto_insets));
    CHECK(libcocoa_scroll_view_set_automatic_content_insets(scroll, true));
    CHECK(get_flag((id)scroll, auto_insets));

    CHECK(!libcocoa_scroll_view_flash_scrollers(NULL));
    CHECK(libcocoa_scroll_view_set_scroller_style(scroll, LIBCOCOA_SCROLL_STYLE_OVERLAY));
    CGRect before_flash = visible_rect(scroll);
    CHECK(libcocoa_scroll_view_flash_scrollers(scroll));
    CHECK(CGRectEqualToRect(visible_rect(scroll), before_flash));

    libcocoa_scroll_size desired = {320, 180};
    libcocoa_scroll_size estimate = {-1, -1};
    CHECK(!libcocoa_scroll_view_frame_size_for_content(desired, false, false, LIBCOCOA_SCROLL_BORDER_NONE,
        (libcocoa_scroll_style)99, &estimate));
    CHECK(!libcocoa_scroll_view_frame_size_for_content((libcocoa_scroll_size){NAN, 20}, true, true,
        LIBCOCOA_SCROLL_BORDER_LINE, LIBCOCOA_SCROLL_STYLE_LEGACY, &estimate));
    CHECK(estimate.width == -1 && estimate.height == -1);
    CHECK(libcocoa_scroll_view_frame_size_for_content(desired, false, false, LIBCOCOA_SCROLL_BORDER_NONE,
        LIBCOCOA_SCROLL_STYLE_OVERLAY, &estimate));
    CHECK(estimate.width == desired.width && estimate.height == desired.height);
    CHECK(libcocoa_scroll_view_frame_size_for_content(desired, true, true, LIBCOCOA_SCROLL_BORDER_LINE,
        LIBCOCOA_SCROLL_STYLE_LEGACY, &estimate));
    CHECK(estimate.width > desired.width && estimate.height > desired.height);
    libcocoa_release(scroll);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
