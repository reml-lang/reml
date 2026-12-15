#include <libcocoa/interface.h>
#include <libcocoa/libcocoa.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

typedef struct {
    libcocoa_ref button;
    unsigned calls;
    bool checked;
} Click;

static void changed(void *context)
{
    Click *state = context;
    state->checked = libcocoa_checkbox_checked(state->button);
    ++state->calls;
}

static void click(libcocoa_ref checkbox)
{
    ((void (*)(id, SEL, id))objc_msgSend)((id)checkbox, ObjC_selRegisterName("performClick:"), nil);
}

static id blank_image(double size)
{
    id image = ((id (*)(Class, SEL))objc_msgSend)(objc_getClass("NSImage"), sel_registerName("alloc"));
    return ((id (*)(id, SEL, CGSize))objc_msgSend)(image, sel_registerName("initWithSize:"), CGSizeMake(size, size));
}

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(NSApplication_sharedApplication());
    CHECK(!libcocoa_checkbox_checked(NULL));
    CHECK(!libcocoa_control_checkbox(NULL, true, NULL, NULL));
    CHECK(!libcocoa_control_checkbox("\xff", true, NULL, NULL));

    Click state = {0};
    state.button = libcocoa_control_checkbox("詳細", true, changed, &state);
    CHECK(state.button && libcocoa_checkbox_checked(state.button));
    SEL control_size = sel_registerName("controlSize");
    NSUInteger (*get_size)(id, SEL) = (NSUInteger (*)(id, SEL))objc_msgSend;
    CHECK(!libcocoa_control_set_size(NULL, LIBCOCOA_CONTROL_SIZE_SMALL));
    CHECK(libcocoa_control_set_size(state.button, LIBCOCOA_CONTROL_SIZE_MINI));
    CHECK(get_size((id)state.button, control_size) == 2);
    CHECK(!libcocoa_control_set_size(state.button, (libcocoa_control_size)99));
    CHECK(get_size((id)state.button, control_size) == 2);
    CHECK(libcocoa_control_set_size(state.button, LIBCOCOA_CONTROL_SIZE_REGULAR));
    char title[] = "新しい表示名";
    CHECK(libcocoa_button_set_title(state.button, title));
    memset(title, 'x', sizeof(title) - 1);
    CHECK(!libcocoa_button_set_title(state.button, "\xff"));
    CHECK(!libcocoa_button_set_title(NULL, "Untitled"));
    id actual_title = ((id (*)(id, SEL))objc_msgSend)((id)state.button, sel_registerName("title"));
    CHECK(strcmp(NSString_UTF8String(actual_title), "新しい表示名") == 0);
    CHECK(libcocoa_button_set_key_equivalent(state.button, "r", LIBCOCOA_BUTTON_KEY_OPTION | LIBCOCOA_BUTTON_KEY_COMMAND));
    CHECK(!libcocoa_button_set_key_equivalent(state.button, "rr", 0));
    CHECK(!libcocoa_button_set_key_equivalent(state.button, "x", 32));
    CHECK(!libcocoa_button_set_key_equivalent(state.button, "\xff", 0));
    SEL get_key = sel_registerName("keyEquivalent");
    id (*get_text)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    CHECK(strcmp(NSString_UTF8String(get_text((id)state.button, get_key)), "r") == 0);
    SEL key_mask = sel_registerName("keyEquivalentModifierMask");
    CHECK(((NSUInteger (*)(id, SEL))objc_msgSend)((id)state.button, key_mask) == ((1UL << 19) | (1UL << 20)));
    CHECK(libcocoa_button_set_key_equivalent(state.button, NULL, 0));
    CHECK(strcmp(NSString_UTF8String(get_text((id)state.button, get_key)), "") == 0);
    libcocoa_checkbox_set_checked(state.button, false);
    CHECK(!libcocoa_checkbox_checked(state.button) && state.calls == 0);
    click(state.button);
    CHECK(state.calls == 1 && state.checked);
    click(state.button);
    CHECK(state.calls == 2 && !state.checked);
    libcocoa_checkbox_clear_callback(state.button);
    click(state.button);
    CHECK(libcocoa_checkbox_checked(state.button) && state.calls == 2);
    libcocoa_release(state.button);

    libcocoa_ref passive = libcocoa_control_checkbox("Passive", false, NULL, NULL);
    CHECK(passive);
    click(passive);
    CHECK(libcocoa_checkbox_checked(passive));

    id blank_icon = blank_image(12);
    CHECK(blank_icon && !libcocoa_button_set_image(NULL, (libcocoa_ref)blank_icon));
    CHECK(libcocoa_button_set_image(passive, (libcocoa_ref)blank_icon));
    libcocoa_release((libcocoa_ref)blank_icon);
    CHECK(!libcocoa_button_set_image(passive, libcocoa_string_from_utf8("not an image")));
    CHECK(get_text((id)passive, sel_registerName("image")) == blank_icon);
    CHECK(libcocoa_button_set_image(passive, NULL));
    CHECK(!get_text((id)passive, sel_registerName("image")));

    NSUInteger (*get_style)(id, SEL) = (NSUInteger (*)(id, SEL))objc_msgSend;
    SEL image_position = sel_registerName("imagePosition");
    CHECK(!libcocoa_button_set_image_position(NULL, LIBCOCOA_BUTTON_IMAGE_ABOVE));
    CHECK(libcocoa_button_set_image_position(passive, LIBCOCOA_BUTTON_IMAGE_ABOVE));
    CHECK(get_style((id)passive, image_position) == 5);
    CHECK(!libcocoa_button_set_image_position(passive, (libcocoa_button_image_position)6));
    CHECK(get_style((id)passive, image_position) == 5);

    const libcocoa_rgba button_tint = {0.17, 0.56, 0.35, 1};
    const libcocoa_rgba invalid_tint = {-1, 0, 0, 1};
    CHECK(!libcocoa_button_set_bezel_color(NULL, &button_tint));
    if (class_getInstanceMethod(objc_getClass("NSButton"), sel_registerName("bezelColor"))) {
        CHECK(libcocoa_button_set_bezel_color(passive, &button_tint));
        CHECK(!libcocoa_button_set_bezel_color(passive, &invalid_tint));
        CHECK(get_text((id)passive, sel_registerName("bezelColor")));
        CHECK(libcocoa_button_set_bezel_color(passive, NULL));
        CHECK(!get_text((id)passive, sel_registerName("bezelColor")));
    }

    BOOL (*button_flag)(id, SEL) = (BOOL (*)(id, SEL))objc_msgSend;
    CHECK(!libcocoa_button_set_bordered(NULL, false));
    CHECK(libcocoa_button_set_bordered(passive, false));
    CHECK(!button_flag((id)passive, sel_registerName("isBordered")));
    CHECK(libcocoa_button_set_bordered(passive, true));
    CHECK(button_flag((id)passive, sel_registerName("isBordered")));

    SEL bezel_style = sel_registerName("bezelStyle");
    CHECK(libcocoa_button_set_bezel_style(passive, LIBCOCOA_BUTTON_BEZEL_TOOLBAR));
    CHECK(!libcocoa_button_set_bezel_style(passive, (libcocoa_button_bezel_style)99));
    CHECK(get_style((id)passive, bezel_style) == 11);
    CHECK(libcocoa_button_set_bezel_style(passive, LIBCOCOA_BUTTON_BEZEL_PUSH));
    CHECK(get_style((id)passive, bezel_style) == 1);

    SEL content_tint = sel_registerName("contentTintColor");
    if (class_getInstanceMethod(objc_getClass("NSButton"), content_tint)) {
        CHECK(libcocoa_button_set_content_tint(passive, &button_tint));
        CHECK(!libcocoa_button_set_content_tint(passive, &invalid_tint));
        CHECK(get_text((id)passive, content_tint));
        CHECK(libcocoa_button_set_content_tint(passive, NULL));
        CHECK(!get_text((id)passive, content_tint));
    }

    SEL hugs = sel_registerName("imageHugsTitle");
    if (class_getInstanceMethod(objc_getClass("NSButton"), hugs)) {
        CHECK(!libcocoa_button_set_image_hugs_title(NULL, true));
        CHECK(libcocoa_button_set_image_hugs_title(passive, true));
        CHECK(button_flag((id)passive, hugs));
        CHECK(libcocoa_button_set_image_hugs_title(passive, false));
        CHECK(!button_flag((id)passive, hugs));
    }

    libcocoa_check_state check_state = LIBCOCOA_CHECK_OFF;
    CHECK(!libcocoa_checkbox_get_state(NULL, &check_state) && check_state == LIBCOCOA_CHECK_OFF);
    CHECK(!libcocoa_checkbox_set_state(passive, LIBCOCOA_CHECK_MIXED));
    CHECK(libcocoa_checkbox_set_allows_mixed(passive, true));
    CHECK(libcocoa_checkbox_set_state(passive, LIBCOCOA_CHECK_MIXED));
    CHECK(!libcocoa_checkbox_checked(passive));
    CHECK(libcocoa_checkbox_get_state(passive, &check_state) && check_state == LIBCOCOA_CHECK_MIXED);
    click(passive);
    CHECK(libcocoa_checkbox_get_state(passive, &check_state) && check_state == LIBCOCOA_CHECK_ON);
    CHECK(libcocoa_checkbox_set_state(passive, LIBCOCOA_CHECK_MIXED));
    CHECK(libcocoa_checkbox_set_allows_mixed(passive, false));
    CHECK(libcocoa_checkbox_get_state(passive, &check_state) && check_state == LIBCOCOA_CHECK_OFF);

    Click preview = {0};
    char on_title[] = "Stop";
    CHECK(!libcocoa_control_toggle_button(NULL, on_title, false, NULL, NULL));
    CHECK(!libcocoa_control_toggle_button("Start", "\xff", false, NULL, NULL));
    preview.button = libcocoa_control_toggle_button("Start", on_title, true, changed, &preview);
    CHECK(preview.button && libcocoa_checkbox_checked(preview.button) && preview.calls == 0);
    on_title[0] = 'X';
    CHECK(strcmp(NSString_UTF8String(get_text((id)preview.button, sel_registerName("alternateTitle"))), "Stop") == 0);
    click(preview.button);
    CHECK(preview.calls == 1 && !preview.checked);
    click(preview.button);
    CHECK(preview.calls == 2 && preview.checked);
    libcocoa_release(preview.button);

    libcocoa_ref toggle = libcocoa_control_toggle_button("Start", "Stop", false, NULL, NULL);
    id standard_icon = blank_image(12);
    id alternate_icon = blank_image(10);
    CHECK(toggle && standard_icon && alternate_icon);
    CHECK(libcocoa_button_set_image(toggle, (libcocoa_ref)standard_icon));
    CHECK(libcocoa_button_set_alternate_image(toggle, (libcocoa_ref)alternate_icon));
    libcocoa_release((libcocoa_ref)standard_icon);
    libcocoa_release((libcocoa_ref)alternate_icon);
    CHECK(!libcocoa_button_set_alternate_image(toggle, libcocoa_string_from_utf8("not an image")));
    CHECK(get_text((id)toggle, sel_registerName("alternateImage")) == alternate_icon);
    CHECK(get_text((id)toggle, sel_registerName("image")) == standard_icon);
    CHECK(libcocoa_button_set_alternate_image(toggle, NULL));
    CHECK(!get_text((id)toggle, sel_registerName("alternateImage")));
    CHECK(get_text((id)toggle, sel_registerName("image")) == standard_icon);
    libcocoa_release(toggle);
    libcocoa_release(passive);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
