#include <libcocoa/libcocoa.h>
#include <libcocoa/split_view.h>
#include <libcocoa/views.h>
#include <libcocoa/windows.h>

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

static CGRect frame_of(libcocoa_ref view)
{
    SEL frame = ObjC_selRegisterName("frame");
#if defined(__x86_64__)
    return ((CGRect (*)(id, SEL))objc_msgSend_stret)((id)view, frame);
#else
    return ((CGRect (*)(id, SEL))objc_msgSend)((id)view, frame);
#endif
}

static CGFloat extent(libcocoa_ref view, bool side_by_side)
{
    CGSize size = frame_of(view).size;
    return side_by_side ? size.width : size.height;
}

static int check_split(bool side_by_side)
{
    libcocoa_ref window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 380, 260, "Split tests");
    libcocoa_ref parent = libcocoa_window_content(window);
    libcocoa_ref first = libcocoa_view_create(0, 0, 0, 0);
    libcocoa_ref second = libcocoa_view_create(0, 0, 0, 0);
    CHECK(window && parent && first && second);
    CHECK(!libcocoa_split_view_create(first, first, side_by_side));
    CHECK(!libcocoa_split_view_create(first, NULL, side_by_side));
    libcocoa_view_attach(first, parent);
    CHECK(!libcocoa_split_view_create(first, second, side_by_side));
    CHECK(libcocoa_view_parent(first) == parent && !libcocoa_view_parent(second));
    libcocoa_view_detach(first);

    libcocoa_ref split = libcocoa_split_view_create(first, second, side_by_side);
    CHECK(split != NULL);
    CHECK(!libcocoa_split_view_set_holding_priority(first, 0, 420));
    CHECK(libcocoa_split_view_set_holding_priority(split, 0, 420.5f));
    CHECK(!libcocoa_split_view_set_holding_priority(split, SIZE_MAX, 250));
    CHECK(!libcocoa_split_view_set_holding_priority(split, 0, NAN));
    float (*holding)(id, SEL, NSInteger) = (float (*)(id, SEL, NSInteger))objc_msgSend;
    CHECK(holding((id)split, sel_registerName("holdingPriorityForSubviewAtIndex:"), 0) == 420.5f);
    CHECK(libcocoa_split_view_set_holding_priority(split, 0, 250));
    CHECK(libcocoa_view_parent(first) == split && libcocoa_view_parent(second) == split);
    SEL style = sel_registerName("dividerStyle");
    CHECK(!libcocoa_split_view_set_divider_style(first, LIBCOCOA_SPLIT_DIVIDER_THICK));
    CHECK(libcocoa_split_view_set_divider_style(split, LIBCOCOA_SPLIT_DIVIDER_PANE));
    CHECK(((NSInteger (*)(id, SEL))objc_msgSend)((id)split, style) == 3);
    CHECK(!libcocoa_split_view_set_divider_style(split, (libcocoa_split_divider_style)99));
    CHECK(((NSInteger (*)(id, SEL))objc_msgSend)((id)split, style) == 3);
    CHECK(libcocoa_split_view_set_divider_style(split, LIBCOCOA_SPLIT_DIVIDER_THIN));
    CHECK(extent(first, side_by_side) > 0);
    CHECK(fabs(extent(first, side_by_side) - extent(second, side_by_side)) <= 2);
    libcocoa_view_attach_fill(split, parent);
    CHECK(libcocoa_split_view_set_divider_fraction(split, 0.25));
    double first_quarter = extent(first, side_by_side);
    double second_three_quarters = extent(second, side_by_side);
    CHECK(first_quarter > 0 && fabs(first_quarter / (first_quarter + second_three_quarters) - 0.25) < 0.01);
    CHECK(fabs(libcocoa_split_view_divider_fraction(split) - 0.25) < 0.01);
    CHECK(!libcocoa_split_view_set_divider_fraction(split, -0.1));
    CHECK(!libcocoa_split_view_set_divider_fraction(split, NAN));
    CHECK(!libcocoa_split_view_set_divider_fraction(split, 1.1));
    CHECK(extent(first, side_by_side) == first_quarter);
    libcocoa_window_size(window, 500, 320);
    CHECK(libcocoa_split_view_set_divider_fraction(split, 0.65));
    double lead = extent(first, side_by_side);
    double trail = extent(second, side_by_side);
    CHECK(lead > first_quarter && trail > 0 && fabs(lead / (lead + trail) - 0.65) < 0.01);
    CHECK(fabs(libcocoa_split_view_divider_fraction(split) - 0.65) < 0.01);

    CHECK(!libcocoa_split_view_set_side_by_side(first, !side_by_side));
    CHECK(libcocoa_split_view_set_side_by_side(split, !side_by_side));
    CHECK(extent(first, !side_by_side) > 0 && extent(second, !side_by_side) > 0);
    CHECK(fabs(libcocoa_split_view_divider_fraction(split) - 0.65) < 0.01);
    CHECK(libcocoa_view_parent(first) == split && libcocoa_view_parent(second) == split);
    CHECK(libcocoa_split_view_set_side_by_side(split, side_by_side));
    CHECK(fabs(libcocoa_split_view_divider_fraction(split) - 0.65) < 0.01);

    char name[64];
    snprintf(name, sizeof(name), "libcocoa-split-test-%ld", (long)getpid());
    CHECK(!libcocoa_split_view_set_autosave_name(first, name));
    CHECK(libcocoa_split_view_set_autosave_name(split, name));
    CHECK(!libcocoa_split_view_set_autosave_name(split, "\xff"));
    SEL autosave = ObjC_selRegisterName("autosaveName");
    id saved_name = ((id (*)(id, SEL))objc_msgSend)((id)split, autosave);
    CHECK(saved_name && strcmp(NSString_UTF8String(saved_name), name) == 0);
    CHECK(libcocoa_split_view_set_autosave_name(split, NULL));
    CHECK(((id (*)(id, SEL))objc_msgSend)((id)split, autosave) == nil);


    bool collapsed = true;
    CHECK(!libcocoa_split_view_get_pane_collapsed(split, SIZE_MAX, &collapsed) && collapsed);
    CHECK(!libcocoa_split_view_get_pane_collapsed(split, 0, NULL));
    CHECK(libcocoa_split_view_get_pane_collapsed(split, 0, &collapsed) && !collapsed);
    CHECK(libcocoa_view_set_hidden(first, true));
    CHECK(libcocoa_split_view_get_pane_collapsed(split, 0, &collapsed) && collapsed);
    CHECK(libcocoa_view_set_hidden(first, false));
    CHECK(libcocoa_split_view_get_pane_collapsed(split, 0, &collapsed) && !collapsed);

    CHECK(!libcocoa_split_view_set_divider_position(NULL, 96));
    CHECK(!libcocoa_split_view_set_divider_position(split, INFINITY));
    CHECK(!libcocoa_split_view_set_divider_position(split, -10));
    CHECK(libcocoa_split_view_set_divider_position(split, 96));
    CGRect positioned = frame_of(first);
    double divider = side_by_side ? CGRectGetMaxX(positioned) : CGRectGetMaxY(positioned);
    CHECK(fabs(divider - 96) < 1);
    CHECK(!libcocoa_split_view_set_divider_position(split, 4000));
    CHECK(CGRectEqualToRect(frame_of(first), positioned));

    libcocoa_split_divider_range range = {-1, -1};
    CHECK(!libcocoa_split_view_get_divider_range(NULL, &range) && range.minimum == -1 && range.maximum == -1);
    CHECK(!libcocoa_split_view_get_divider_range(split, NULL));
    CHECK(libcocoa_split_view_get_divider_range(split, &range));
    CHECK(range.minimum <= 96 && range.maximum >= 96);
    double old_max = range.maximum;
    libcocoa_window_size(window, 650, 450);
    CHECK(libcocoa_split_view_get_divider_range(split, &range) && range.maximum > old_max + 50);
    libcocoa_view_detach(second);
    CHECK(!libcocoa_split_view_get_divider_range(split, &range));
    CHECK(isnan(libcocoa_split_view_divider_fraction(split)));
    CHECK(!libcocoa_split_view_set_divider_fraction(split, 0.5));
    libcocoa_release(split);
    libcocoa_release(window);
    libcocoa_release(first);
    libcocoa_release(second);
    return EXIT_SUCCESS;
}

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(NSApplication_sharedApplication());
    CHECK(!libcocoa_split_view_set_divider_fraction(NULL, 0.5));
    CHECK(check_split(true) == EXIT_SUCCESS);
    CHECK(check_split(false) == EXIT_SUCCESS);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
