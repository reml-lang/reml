#include <libcocoa/libcocoa.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

static id appearance(libcocoa_ref window)
{
    return ((id (*)(id, SEL))objc_msgSend)((id)window, sel_registerName("appearance"));
}

static bool is_named(libcocoa_ref window, const char *name)
{
    id actual = ((id (*)(id, SEL))objc_msgSend)(appearance(window), sel_registerName("name"));
    return libcocoa_string_equal((libcocoa_ref)actual, libcocoa_string_from_utf8(name));
}

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(NSApplication_sharedApplication());
    libcocoa_ref window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 260, 100, "Appearance");
    CHECK(window && !appearance(window));
    CHECK(!libcocoa_window_set_appearance(NULL, LIBCOCOA_APPEARANCE_LIGHT));
    CHECK(libcocoa_window_set_appearance(window, LIBCOCOA_APPEARANCE_LIGHT));
    CHECK(is_named(window, "NSAppearanceNameAqua"));
    CHECK(!libcocoa_window_set_appearance(window, (libcocoa_window_appearance)42));
    CHECK(is_named(window, "NSAppearanceNameAqua"));
    CHECK(libcocoa_window_set_appearance(window, LIBCOCOA_APPEARANCE_SYSTEM));
    CHECK(!appearance(window));
    BOOL (*window_flag)(id, SEL) = (BOOL (*)(id, SEL))objc_msgSend;
    SEL background_drag = sel_registerName("isMovableByWindowBackground");
    CHECK(!libcocoa_window_set_movable_by_background(NULL, true));
    CHECK(libcocoa_window_set_movable_by_background(window, true));
    CHECK(window_flag((id)window, background_drag));
    CHECK(libcocoa_window_set_movable_by_background(window, false));
    CHECK(!window_flag((id)window, background_drag));
    SEL movable = sel_registerName("isMovable");
    CHECK(!libcocoa_window_set_movable(NULL, false));
    CHECK(libcocoa_window_set_movable(window, false));
    CHECK(!window_flag((id)window, movable));
    CHECK(libcocoa_window_set_movable(window, true));
    CHECK(window_flag((id)window, movable));
    SEL separator = sel_registerName("titlebarSeparatorStyle");
    NSInteger (*style)(id, SEL) = (NSInteger (*)(id, SEL))objc_msgSend;
    CHECK(!libcocoa_window_set_titlebar_separator(NULL, LIBCOCOA_TITLEBAR_SEPARATOR_LINE));
    CHECK(libcocoa_window_set_titlebar_separator(window, LIBCOCOA_TITLEBAR_SEPARATOR_LINE));
    CHECK(!libcocoa_window_set_titlebar_separator(window, (libcocoa_titlebar_separator)99));
    CHECK(style((id)window, separator) == 2);
    CHECK(libcocoa_window_set_titlebar_separator(window, LIBCOCOA_TITLEBAR_SEPARATOR_AUTOMATIC));
    CHECK(style((id)window, separator) == 0);
    SEL transparent = sel_registerName("titlebarAppearsTransparent");
    CHECK(!libcocoa_window_set_titlebar_transparent(NULL, true));
    CHECK(libcocoa_window_set_titlebar_transparent(window, true));
    CHECK(window_flag((id)window, transparent));
    CHECK(libcocoa_window_set_titlebar_transparent(window, false));
    CHECK(!window_flag((id)window, transparent));
    NSUInteger (*style_mask)(id, SEL) = (NSUInteger (*)(id, SEL))objc_msgSend;
    SEL mask = sel_registerName("styleMask");
    NSUInteger original = style_mask((id)window, mask);
    CHECK(!libcocoa_window_set_full_size_content(NULL, true));
    CHECK(libcocoa_window_set_full_size_content(window, true));
    CHECK(style_mask((id)window, mask) == (original | (1UL << 15)));
    CHECK(libcocoa_window_set_full_size_content(window, false));
    CHECK(style_mask((id)window, mask) == original);
    libcocoa_release(window);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
