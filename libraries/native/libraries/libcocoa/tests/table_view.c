#include <libcocoa/libcocoa.h>
#include <libcocoa/table_view.h>

#include <stdio.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

typedef struct {
    libcocoa_ref table;
    unsigned calls;
    ptrdiff_t row;
    bool removeOnCall;
    bool removed;
} Selection;

static void recordSelection(void *context, ptrdiff_t row) {
    Selection *state = context;
    ++state->calls;
    state->row = row;
    if (state->removeOnCall) {
        state->removed = libcocoa_table_set_selection_callback(state->table, NULL, NULL);
    }
}

static void recordActivation(void *context, size_t row) {
    (void)row;
    ++*(unsigned *)context;
}

typedef struct {
    libcocoa_ref table;
    unsigned calls;
    bool ascending;
    bool cleared;
} Sorting;

static void recordSort(void *context, bool ascending) {
    Sorting *sorting = context;
    ++sorting->calls;
    sorting->ascending = ascending;
    if (!ascending) sorting->cleared = libcocoa_table_set_sort_callback(sorting->table, NULL, NULL);
}

static void setSortDescriptor(id document, id descriptor) {
    id array = ((id (*)(id, SEL, id))objc_msgSend)((id)objc_getClass("NSArray"),
        sel_registerName("arrayWithObject:"), descriptor);
    ((void (*)(id, SEL, id))objc_msgSend)(document, sel_registerName("setSortDescriptors:"), array);
}

int main(void) {
    id pool = NSAutoreleasePool_new();
    CHECK(NSApplication_sharedApplication() != nil);
    CHECK(libcocoa_table_create(NULL, 1) == NULL);
    const char *const invalid[] = {"valid", "\xff"};
    CHECK(libcocoa_table_create(invalid, 2) == NULL);
    libcocoa_ref empty = libcocoa_table_create(NULL, 0);
    CHECK(empty != NULL);
    CHECK(libcocoa_table_selected_row(empty) == -1);
    CHECK(!libcocoa_table_copy_selected_texts(NULL));
    libcocoa_ref noSelection = libcocoa_table_copy_selected_texts(empty);
    CHECK(noSelection && libcocoa_array_count(noSelection) == 0);
    libcocoa_release(noSelection);
    CHECK(libcocoa_table_row_count(empty) == 0 && libcocoa_table_row_count(NULL) == 0);
    CHECK(!libcocoa_table_select_row(empty, 0));
    CHECK(!libcocoa_table_reveal_row(empty, 0));
    CHECK(!libcocoa_table_reveal_row(NULL, 0));
    libcocoa_table_row_range emptyRange = libcocoa_table_visible_rows(empty);
    CHECK(emptyRange.first == 0 && emptyRange.count == 0);
    emptyRange = libcocoa_table_visible_rows(NULL);
    CHECK(emptyRange.first == 0 && emptyRange.count == 0);
    libcocoa_release(empty);

    char first[] = "かな 🍐";
    const char *const rows[] = {first, "", "last"};
    id creationPool = NSAutoreleasePool_new();
    libcocoa_ref table = libcocoa_table_create(rows, 3);
    CHECK(libcocoa_table_row_count(table) == 3);
    CHECK(table != NULL);
    NSAutoreleasePool_drain(creationPool);
    memset(first, 'x', sizeof(first) - 1);

    id document = ((id (*)(id, SEL))objc_msgSend)((id)table, ObjC_selRegisterName("documentView"));
    SEL get_style = sel_registerName("style");
    CHECK(!libcocoa_table_set_style(NULL, LIBCOCOA_TABLE_STYLE_INSET));
    if (class_getInstanceMethod(object_getClass(document), get_style)) {
        NSInteger (*style)(id, SEL) = (NSInteger (*)(id, SEL))objc_msgSend;
        CHECK(libcocoa_table_set_style(table, LIBCOCOA_TABLE_STYLE_INSET));
        CHECK(style(document, get_style) == 2);
        CHECK(!libcocoa_table_set_style(table, (libcocoa_table_style)99));
        CHECK(style(document, get_style) == 2);
        CHECK(libcocoa_table_set_style(table, LIBCOCOA_TABLE_STYLE_AUTOMATIC));
    } else {
        CHECK(!libcocoa_table_set_style(table, LIBCOCOA_TABLE_STYLE_INSET));
    }
    SEL type_select = sel_registerName("allowsTypeSelect");
    BOOL (*get_flag)(id, SEL) = (BOOL (*)(id, SEL))objc_msgSend;
    CHECK(!libcocoa_table_set_type_select(NULL, true));
    CHECK(libcocoa_table_set_type_select(table, false) && !get_flag(document, type_select));
    CHECK(libcocoa_table_set_type_select(table, true) && get_flag(document, type_select));
    CHECK(libcocoa_table_set_row_height(table, 32));
    CHECK(!libcocoa_table_set_row_height(table, NAN));
    CHECK(!libcocoa_table_set_row_height(table, 0));
    CHECK(!libcocoa_table_set_row_height(NULL, 32));
    CHECK(((CGFloat (*)(id, SEL))objc_msgSend)(document, sel_registerName("rowHeight")) == 32);
    CGSize (*get_spacing)(id, SEL) = (CGSize (*)(id, SEL))objc_msgSend;
    SEL intercell = sel_registerName("intercellSpacing");
    CGFloat horizontal = get_spacing(document, intercell).width;
    CHECK(libcocoa_table_set_row_spacing(table, 6));
    CHECK(!libcocoa_table_set_row_spacing(table, -1));
    CHECK(!libcocoa_table_set_row_spacing(table, INFINITY));
    CHECK(CGSizeEqualToSize(get_spacing(document, intercell), CGSizeMake(horizontal, 6)));
    CHECK(libcocoa_table_set_row_spacing(table, 0));
    CHECK(CGSizeEqualToSize(get_spacing(document, intercell), CGSizeMake(horizontal, 0)));
    SEL alternating = sel_registerName("usesAlternatingRowBackgroundColors");
    CHECK(!libcocoa_table_set_alternating_rows(NULL, true));
    SEL highlight = sel_registerName("selectionHighlightStyle");
    NSInteger (*get_highlight)(id, SEL) = (NSInteger (*)(id, SEL))objc_msgSend;
    CHECK(!libcocoa_table_set_selection_highlight(NULL, false));
    CHECK(libcocoa_table_set_selection_highlight(table, false));
    CHECK(get_highlight(document, highlight) == -1);
    CHECK(libcocoa_table_set_selection_highlight(table, true));
    CHECK(get_highlight(document, highlight) == 0);
    CHECK(libcocoa_table_set_alternating_rows(table, true));
    CHECK(((BOOL (*)(id, SEL))objc_msgSend)(document, alternating));
    CHECK(libcocoa_table_set_alternating_rows(table, false));
    CHECK(!((BOOL (*)(id, SEL))objc_msgSend)(document, alternating));
    SEL gridMask = sel_registerName("gridStyleMask");
    CHECK(libcocoa_table_set_row_separators(table, LIBCOCOA_TABLE_SOLID_SEPARATORS));
    CHECK(((NSUInteger (*)(id, SEL))objc_msgSend)(document, gridMask) == (1u << 1));
    CHECK(!libcocoa_table_set_row_separators(table, (libcocoa_table_row_separators)9));
    CHECK(((NSUInteger (*)(id, SEL))objc_msgSend)(document, gridMask) == (1u << 1));
    CHECK(libcocoa_table_set_row_separators(table, LIBCOCOA_TABLE_DASHED_SEPARATORS));
    CHECK(((NSUInteger (*)(id, SEL))objc_msgSend)(document, gridMask) == (1u << 3));
    CHECK(libcocoa_table_set_row_separators(table, LIBCOCOA_TABLE_NO_SEPARATORS));
    CHECK(((NSUInteger (*)(id, SEL))objc_msgSend)(document, gridMask) == 0);
    id (*getObject)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    SEL getHeader = sel_registerName("headerView");
    CHECK(!getObject(document, getHeader));
    CHECK(!libcocoa_table_set_column_title(NULL, "Rows"));
    CHECK(!libcocoa_table_set_column_title(table, "\xff"));
    CHECK(!getObject(document, getHeader));
    char columnTitle[] = "果物";
    CHECK(libcocoa_table_set_column_title(table, columnTitle));
    memset(columnTitle, 'x', sizeof(columnTitle) - 1);
    id header = getObject(document, getHeader);
    id columns = getObject(document, sel_registerName("tableColumns"));
    id column = getObject(columns, sel_registerName("firstObject"));
    SEL getTitle = sel_registerName("title");
    const char *name = NSString_UTF8String(getObject(column, getTitle));
    CHECK(header && name && strcmp(name, "果物") == 0);
    CHECK(libcocoa_table_set_column_title(table, ""));
    CHECK(!getObject(document, getHeader));
    CHECK(libcocoa_table_set_column_title(table, "Rows"));
    CHECK(getObject(document, getHeader) == header);
    Sorting sorting = {.table = table};
    CHECK(!libcocoa_table_set_sort_callback(NULL, recordSort, &sorting));
    CHECK(libcocoa_table_set_sort_callback(table, recordSort, &sorting));
    SEL getPrototype = sel_registerName("sortDescriptorPrototype");
    id prototype = getObject(column, getPrototype);
    CHECK(prototype);
    setSortDescriptor(document, prototype);
    CHECK(sorting.calls == 1 && sorting.ascending);
    setSortDescriptor(document, getObject(prototype, sel_registerName("reversedSortDescriptor")));
    CHECK(sorting.calls == 2 && !sorting.ascending && sorting.cleared && !getObject(column, getPrototype));
    setSortDescriptor(document, prototype);
    CHECK(sorting.calls == 2);
    CHECK(libcocoa_table_set_column_title(table, NULL));
    CHECK(!getObject(document, getHeader));
    unsigned activations = 0;
    CHECK(!libcocoa_table_set_activation_callback(NULL, recordActivation, &activations));
    CHECK(libcocoa_table_set_activation_callback(table, recordActivation, &activations));
    SEL getAction = sel_registerName("doubleAction");
    SEL action = ((SEL (*)(id, SEL))objc_msgSend)(document, getAction);
    id target = ((id (*)(id, SEL))objc_msgSend)(document, sel_registerName("target"));
    CHECK(action && target);
    ((void (*)(id, SEL, id))objc_msgSend)(target, action, document);
    CHECK(activations == 0);
    CHECK(libcocoa_table_set_activation_callback(table, NULL, NULL));
    CHECK(!((SEL (*)(id, SEL))objc_msgSend)(document, getAction));
    SEL viewAt = ObjC_selRegisterName("viewAtColumn:row:makeIfNecessary:");
    id view = ((id (*)(id, SEL, NSInteger, NSInteger, BOOL))objc_msgSend)(document, viewAt, 0, 0, YES);
    const char *value = NSString_UTF8String(NSControl_stringValue(view));
    CHECK(value != NULL && strcmp(value, "かな 🍐") == 0);
    view = ((id (*)(id, SEL, NSInteger, NSInteger, BOOL))objc_msgSend)(document, viewAt, 0, 1, YES);
    value = NSString_UTF8String(NSControl_stringValue(view));
    CHECK(value != NULL && strcmp(value, "") == 0);

    libcocoa_ref snapshot = libcocoa_table_copy_row_text(table, 0);
    libcocoa_ref blank = libcocoa_table_copy_row_text(table, 1);
    CHECK(snapshot && strcmp(libcocoa_string_utf8(snapshot), "かな 🍐") == 0);
    CHECK(blank && strcmp(libcocoa_string_utf8(blank), "") == 0);
    CHECK(!libcocoa_table_copy_row_text(table, 3) && !libcocoa_table_copy_row_text(NULL, 0));
    libcocoa_release(blank);

    CHECK(libcocoa_table_selected_row(table) == -1);
    Selection selection = {.table = table};
    CHECK(!libcocoa_table_set_selection_callback(NULL, recordSelection, &selection));
    CHECK(libcocoa_table_set_selection_callback(table, recordSelection, &selection));
    CHECK(libcocoa_table_select_row(table, 0));
    CHECK(selection.calls == 1 && selection.row == 0);
    CHECK(libcocoa_table_selected_row(table) == 0);
    CHECK(libcocoa_table_select_row(table, 2));
    CHECK(libcocoa_table_reveal_row(table, 0));
    CHECK(!libcocoa_table_reveal_row(table, -1));
    CHECK(!libcocoa_table_reveal_row(table, 3));
    CHECK(!libcocoa_table_select_row(table, 3));
    CHECK(!libcocoa_table_select_row(table, -2));
    CHECK(libcocoa_table_selected_row(table) == 2);
    CHECK(selection.calls == 2 && selection.row == 2);
    CHECK(!libcocoa_table_replace_rows(NULL, rows, 3));
    CHECK(!libcocoa_table_replace_rows(table, invalid, 2));
    CHECK(libcocoa_table_row_count(table) == 3);
    CHECK(libcocoa_table_selected_row(table) == 2);
    char oneRow[] = "更新済み 🍐";
    CHECK(libcocoa_table_set_row_text(table, 2, oneRow));
    memset(oneRow, 'x', sizeof(oneRow) - 1);
    CHECK(!libcocoa_table_set_row_text(table, 2, "\xff"));
    CHECK(!libcocoa_table_set_row_text(table, 3, "Outside"));
    libcocoa_ref updated = libcocoa_table_copy_row_text(table, 2);
    CHECK(updated && strcmp(libcocoa_string_utf8(updated), "更新済み 🍐") == 0);
    libcocoa_release(updated);
    CHECK(libcocoa_table_selected_row(table) == 2 && selection.calls == 2);
    char changed[] = "新しい行";
    const char *const next[] = {changed};
    CHECK(libcocoa_table_replace_rows(table, next, 1));
    CHECK(libcocoa_table_row_count(table) == 1);
    CHECK(strcmp(libcocoa_string_utf8(snapshot), "かな 🍐") == 0);
    libcocoa_release(snapshot);
    CHECK(selection.calls == 3 && selection.row == -1);
    memset(changed, 'x', sizeof(changed) - 1);
    CHECK(libcocoa_table_selected_row(table) == -1);
    CHECK(!libcocoa_table_select_row(table, 1));
    view = ((id (*)(id, SEL, NSInteger, NSInteger, BOOL))objc_msgSend)(document, viewAt, 0, 0, YES);
    value = NSString_UTF8String(NSControl_stringValue(view));
    CHECK(value && strcmp(value, "新しい行") == 0);
    selection.removeOnCall = true;
    CHECK(libcocoa_table_select_row(table, 0));
    CHECK(selection.calls == 4 && selection.row == 0 && selection.removed);
    CHECK(libcocoa_table_select_row(table, -1));
    CHECK(selection.calls == 4);
    const char *const more[] = {"1", "2", "3"};
    CHECK(libcocoa_table_replace_rows(table, more, 3));
    const size_t requested[] = {2, 0, 2};
    const size_t bad[] = {1, 3};
    size_t buffer[] = {99, 99, 99};
    CHECK(!libcocoa_table_select_rows(table, requested, 3));
    CHECK(libcocoa_table_set_multiple_selection(table, true));
    CHECK(libcocoa_table_select_rows(table, requested, 3));
    CHECK(libcocoa_table_selected_rows(table, NULL, 0) == 2);
    CHECK(libcocoa_table_selected_rows(table, buffer, 1) == 2 && buffer[0] == 0 && buffer[1] == 99);
    CHECK(!libcocoa_table_select_rows(table, bad, 2));
    CHECK(!libcocoa_table_select_rows(table, NULL, 2));
    CHECK(libcocoa_table_selected_rows(table, buffer, 3) == 2 && buffer[0] == 0 && buffer[1] == 2);
    ptrdiff_t last = libcocoa_table_selected_row(table);
    CHECK(libcocoa_table_set_multiple_selection(table, false));
    CHECK(libcocoa_table_selected_rows(table, buffer, 3) == 1 && buffer[0] == (size_t)last);
    CHECK(libcocoa_table_set_multiple_selection(table, true));
    CHECK(libcocoa_table_select_rows(table, requested, 3));
    libcocoa_ref selectedTexts = libcocoa_table_copy_selected_texts(table);
    CHECK(selectedTexts && libcocoa_array_count(selectedTexts) == 2);
    CHECK(strcmp(libcocoa_string_utf8(libcocoa_array_at(selectedTexts, 0)), "1") == 0);
    CHECK(strcmp(libcocoa_string_utf8(libcocoa_array_at(selectedTexts, 1)), "3") == 0);
    CHECK(libcocoa_table_replace_rows(table, NULL, 0));
    CHECK(strcmp(libcocoa_string_utf8(libcocoa_array_at(selectedTexts, 1)), "3") == 0);
    libcocoa_release(selectedTexts);
    CHECK(libcocoa_table_row_count(table) == 0);
    CHECK(libcocoa_table_selected_rows(table, buffer, 3) == 0);
    CHECK(libcocoa_table_selected_row(table) == -1);
    CHECK(!libcocoa_table_select_row(table, 0));
    const libcocoa_rgba tint_lines_color = {0.65, 0.31, 0.24, 1};
    const libcocoa_rgba tint_lines_invalid = {-1, 0, 0, 1};
    id (*get_tint_lines)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    SEL tint_lines_selector = sel_registerName("gridColor");
    CHECK(!libcocoa_table_set_grid_color(NULL, &tint_lines_color));
    CHECK(libcocoa_table_set_grid_color(table, &tint_lines_color));
    id tint_lines_applied = get_tint_lines(document, tint_lines_selector);
    CHECK(tint_lines_applied && !libcocoa_table_set_grid_color(table, &tint_lines_invalid));
    CHECK(get_tint_lines(document, tint_lines_selector) == tint_lines_applied);
    CHECK(libcocoa_table_set_grid_color(table, NULL));
    CHECK(get_tint_lines(document, tint_lines_selector) ==
        get_tint_lines((id)objc_getClass("NSColor"), sel_registerName("gridColor")));
    CHECK(!libcocoa_table_set_empty_selection_allowed(NULL, false));
    CHECK(libcocoa_table_set_empty_selection_allowed(table, false));
    CHECK(libcocoa_table_selected_row(table) == -1);
    CHECK(libcocoa_table_replace_rows(table, more, 3));
    CHECK(libcocoa_table_selected_row(table) == 0);
    CHECK(libcocoa_table_select_row(table, 2));
    CHECK(!libcocoa_table_select_row(table, -1));
    CHECK(libcocoa_table_selected_row(table) == 2);
    CHECK(libcocoa_table_replace_rows(table, more, 3));
    CHECK(libcocoa_table_selected_row(table) == 0);
    CHECK(libcocoa_table_set_empty_selection_allowed(table, true));
    CHECK(libcocoa_table_select_row(table, -1));
    CHECK(libcocoa_table_selected_row(table) == -1);
    const libcocoa_rgba tint_paper_color = {0.93, 0.88, 0.69, 1};
    const libcocoa_rgba tint_paper_invalid = {-1, 0, 0, 1};
    id (*get_tint_paper)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    SEL tint_paper_selector = sel_registerName("backgroundColor");
    CHECK(!libcocoa_table_set_background_color(NULL, &tint_paper_color));
    CHECK(libcocoa_table_set_background_color(table, &tint_paper_color));
    id tint_paper_applied = get_tint_paper(document, tint_paper_selector);
    CHECK(tint_paper_applied && !libcocoa_table_set_background_color(table, &tint_paper_invalid));
    CHECK(get_tint_paper(document, tint_paper_selector) == tint_paper_applied);
    CHECK(libcocoa_table_set_background_color(table, NULL));
    CHECK(get_tint_paper(document, tint_paper_selector) ==
        get_tint_paper((id)objc_getClass("NSColor"), sel_registerName("controlBackgroundColor")));
    libcocoa_release(table);
    NSAutoreleasePool_drain(pool);
    return EXIT_SUCCESS;
}
