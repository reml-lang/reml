#include <libcocoa/libcocoa.h>
#include <libcocoa/tab_view.h>
#include <libcocoa/views.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

static id property(id object, const char *selector)
{
    return ((id (*)(id, SEL))objc_msgSend)(object, sel_registerName(selector));
}

typedef struct {
    libcocoa_ref tabs;
    size_t index;
    unsigned calls;
    bool cleared;
} Selection;

static void record_selection(void *context, size_t index)
{
    Selection *selection = context;
    ++selection->calls;
    selection->index = index;
    if (index == 0) selection->cleared = libcocoa_tab_view_set_selection_callback(selection->tabs, NULL, NULL);
}

static void record_removal(void *context, size_t index)
{
    Selection *selection = context;
    ++selection->calls;
    selection->index = index;
}

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(NSApplication_sharedApplication());
    libcocoa_ref empty = libcocoa_tab_view_create(NULL, 0);
    CHECK(empty && libcocoa_tab_view_selected_index(empty) == -1);
    CHECK(!libcocoa_tab_view_select(empty, 0));
    libcocoa_ref first_page = libcocoa_view_create(0, 0, 40, 20);
    CHECK(first_page);
    CHECK(!libcocoa_tab_view_append(empty, (libcocoa_tab){"Bad", empty}));
    CHECK(!libcocoa_tab_view_append(empty, (libcocoa_tab){"\xff", first_page}));
    CHECK(libcocoa_tab_view_append(empty, (libcocoa_tab){"First Page", first_page}));
    CHECK(libcocoa_tab_view_selected_index(empty) == 0);
    libcocoa_release(first_page);
    libcocoa_release(empty);

    libcocoa_ref first = libcocoa_view_create(0, 0, 100, 60);
    libcocoa_ref second = libcocoa_view_create(0, 0, 100, 60);
    CHECK(first && second);
    const libcocoa_tab duplicate[] = {{"One", first}, {"Two", first}};
    CHECK(!libcocoa_tab_view_create(duplicate, 2));
    const libcocoa_tab malformed[] = {{"One", first}, {"\xff", second}};
    CHECK(!libcocoa_tab_view_create(malformed, 2));
    CHECK(!libcocoa_view_parent(first) && !libcocoa_view_parent(second));

    char label[] = "日本語";
    const libcocoa_tab panes[] = {{label, first}, {"Notes", second}};
    libcocoa_ref tabs = libcocoa_tab_view_create(panes, 2);
    CHECK(tabs && libcocoa_tab_view_selected_index(tabs) == 0);
    libcocoa_release(first);
    libcocoa_release(second);
    memset(label, 'x', sizeof(label) - 1);
    id selected = property((id)tabs, "selectedTabViewItem");
    CHECK((libcocoa_ref)property(selected, "view") == first);
    CHECK(strcmp(NSString_UTF8String(property(selected, "label")), "日本語") == 0);
    char renamed[] = "一覧";
    CHECK(libcocoa_tab_view_set_title(tabs, 0, renamed));
    memset(renamed, 'x', sizeof(renamed) - 1);
    CHECK(!libcocoa_tab_view_set_title(tabs, 0, "\xff"));
    CHECK(!libcocoa_tab_view_set_title(tabs, 2, "Outside"));
    CHECK(!libcocoa_tab_view_set_title(tabs, 0, NULL));
    CHECK(strcmp(NSString_UTF8String(property(selected, "label")), "一覧") == 0);
    CHECK(libcocoa_tab_view_selected_index(tabs) == 0);
    SEL get_position = sel_registerName("tabPosition");
    if (class_getInstanceMethod(object_getClass((id)tabs), get_position)) {
        const libcocoa_tab_position positions[] = {LIBCOCOA_TAB_POSITION_TOP, LIBCOCOA_TAB_POSITION_LEFT,
            LIBCOCOA_TAB_POSITION_BOTTOM, LIBCOCOA_TAB_POSITION_RIGHT};
        for (size_t index = 0; index < sizeof(positions) / sizeof(positions[0]); ++index) {
            CHECK(libcocoa_tab_view_set_position(tabs, positions[index]));
            CHECK(((NSUInteger (*)(id, SEL))objc_msgSend)((id)tabs, get_position) == index + 1);
            CHECK(property((id)tabs, "selectedTabViewItem") == selected);
        }
    } else {
        CHECK(!libcocoa_tab_view_set_position(tabs, LIBCOCOA_TAB_POSITION_BOTTOM));
    }
    CHECK(!libcocoa_tab_view_set_position(tabs, (libcocoa_tab_position)99));
    CHECK(!libcocoa_tab_view_set_truncates_labels(first, true));
    CHECK(libcocoa_tab_view_set_truncates_labels(tabs, true));
    BOOL (*get_flag)(id, SEL) = (BOOL (*)(id, SEL))objc_msgSend;
    SEL truncate = sel_registerName("allowsTruncatedLabels");
    CHECK(get_flag((id)tabs, truncate));
    CHECK(libcocoa_tab_view_set_truncates_labels(tabs, false));
    CHECK(!get_flag((id)tabs, truncate));
    CHECK(property((id)tabs, "selectedTabViewItem") == selected);
    CHECK(!libcocoa_tab_view_set_size(first, LIBCOCOA_CONTROL_SIZE_SMALL));
    CHECK(libcocoa_tab_view_set_size(tabs, LIBCOCOA_CONTROL_SIZE_MINI));
    CHECK(!libcocoa_tab_view_set_size(tabs, (libcocoa_control_size)9));
    CHECK(((NSUInteger (*)(id, SEL))objc_msgSend)((id)tabs, sel_registerName("controlSize")) == 2);
    CHECK(property((id)tabs, "selectedTabViewItem") == selected);
    Selection selection = {.tabs = tabs};
    CHECK(!libcocoa_tab_view_set_selection_callback(NULL, record_selection, &selection));
    CHECK(libcocoa_tab_view_set_selection_callback(tabs, record_selection, &selection));
    CHECK(libcocoa_tab_view_select(tabs, 1));
    CHECK(selection.calls == 1 && selection.index == 1);
    CHECK(libcocoa_tab_view_select(tabs, 1) && selection.calls == 1);
    CHECK(!libcocoa_tab_view_select(tabs, 2));
    CHECK(libcocoa_tab_view_selected_index(tabs) == 1);
    CHECK((libcocoa_ref)property(property((id)tabs, "selectedTabViewItem"), "view") == second);
    CHECK(libcocoa_tab_view_select(tabs, 0));
    CHECK(selection.calls == 2 && selection.index == 0 && selection.cleared);
    CHECK(libcocoa_tab_view_select(tabs, 1) && selection.calls == 2);
    CHECK(!libcocoa_tab_view_append(tabs, (libcocoa_tab){"Duplicate", first}));
    libcocoa_ref preview = libcocoa_view_create(0, 0, 40, 20);
    CHECK(preview);
    char appended_title[] = "追加";
    CHECK(libcocoa_tab_view_append(tabs, (libcocoa_tab){appended_title, preview}));
    CHECK(libcocoa_tab_view_selected_index(tabs) == 1);
    CHECK(libcocoa_tab_view_select(tabs, 2));
    memset(appended_title, 'x', sizeof(appended_title) - 1);
    id appended = property((id)tabs, "selectedTabViewItem");
    CHECK(property(appended, "view") == (id)preview);
    CHECK(strcmp(NSString_UTF8String(property(appended, "label")), "追加") == 0);
    Selection removal = {.tabs = tabs};
    CHECK(libcocoa_tab_view_set_selection_callback(tabs, record_removal, &removal));
    CHECK(!libcocoa_tab_view_remove(tabs, 3));
    CHECK(libcocoa_tab_view_remove(tabs, 0));
    CHECK(libcocoa_tab_view_selected_index(tabs) == 1 && removal.calls == 0);
    CHECK(libcocoa_tab_view_select(tabs, 0) && removal.calls == 1 && removal.index == 0);
    CHECK(libcocoa_tab_view_remove(tabs, 0));
    if (libcocoa_tab_view_selected_index(tabs) < 0) CHECK(libcocoa_tab_view_select(tabs, 0));
    CHECK(libcocoa_tab_view_selected_index(tabs) == 0 && removal.calls == 2 && removal.index == 0);
    CHECK(libcocoa_tab_view_remove(tabs, 0));
    CHECK(libcocoa_tab_view_selected_index(tabs) == -1 && !libcocoa_view_parent(preview));
    CHECK(libcocoa_tab_view_append(tabs, (libcocoa_tab){"Again", preview}));
    CHECK(libcocoa_tab_view_selected_index(tabs) == 0 && removal.calls == 3);
    libcocoa_release(preview);
    libcocoa_release(tabs);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
