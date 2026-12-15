#include <libcocoa/libcocoa.h>
#include <libcocoa/search_field.h>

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
    unsigned calls;
    char query[64];
} SearchResult;

static void searched(void *context, const char *query)
{
    SearchResult *result = context;
    ++result->calls;
    snprintf(result->query, sizeof(result->query), "%s", query);
}

static BOOL send_action(id field)
{
    SEL action = ((SEL (*)(id, SEL))objc_msgSend)(field, ObjC_selRegisterName("action"));
    id target = ((id (*)(id, SEL))objc_msgSend)(field, ObjC_selRegisterName("target"));
    return ((BOOL (*)(id, SEL, SEL, id))objc_msgSend)(field, ObjC_selRegisterName("sendAction:to:"), action, target);
}

int main(void)
{
    id pool = NSAutoreleasePool_new();
    CHECK(NSApplication_sharedApplication());
    CHECK(libcocoa_search_field_create("\xff") == NULL);
    libcocoa_ref field = libcocoa_search_field_create("Search");
    CHECK(field);
    CHECK(!libcocoa_search_field_set_callback(NULL, searched, NULL));
    SEL whole = sel_registerName("sendsWholeSearchString");
    SEL immediate = sel_registerName("sendsSearchStringImmediately");
    CHECK(!libcocoa_search_field_set_submit_only(NULL, true));
    CHECK(libcocoa_search_field_set_submit_only(field, true));
    CHECK(((BOOL (*)(id, SEL))objc_msgSend)((id)field, whole));
    CHECK(!((BOOL (*)(id, SEL))objc_msgSend)((id)field, immediate));
    CHECK(libcocoa_search_field_set_submit_only(field, false));
    CHECK(!((BOOL (*)(id, SEL))objc_msgSend)((id)field, whole));
    CHECK(((BOOL (*)(id, SEL))objc_msgSend)((id)field, immediate));

    char heading[] = "最近の検索";
    const libcocoa_recent_search_menu menu = {heading, "None", "Clear"};
    CHECK(!libcocoa_search_field_set_recent_menu(NULL, &menu));
    CHECK(libcocoa_search_field_set_recent_menu(field, &menu));
    memset(heading, 'x', sizeof(heading) - 1);
    id (*get_object)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    SEL get_template = sel_registerName("searchMenuTemplate");
    id templ = get_object((id)field, get_template);
    CHECK(templ);
    id item = ((id (*)(id, SEL, NSInteger))objc_msgSend)(templ, sel_registerName("itemWithTag:"), 1000);
    CHECK(item && strcmp(NSString_UTF8String(get_object(item, sel_registerName("title"))), "最近の検索") == 0);
    const libcocoa_recent_search_menu bad_menu = {"Recent", "\xff", "Clear"};
    CHECK(!libcocoa_search_field_set_recent_menu(field, &bad_menu));
    CHECK(get_object((id)field, get_template) == templ);
    CHECK(libcocoa_search_field_set_recent_menu(field, NULL));
    CHECK(!get_object((id)field, get_template));

    NSInteger (*get_number)(id, SEL) = (NSInteger (*)(id, SEL))objc_msgSend;
    SEL maximum = sel_registerName("maximumRecents");
    CHECK(libcocoa_search_field_set_maximum_recents(field, 2));
    CHECK(get_number((id)field, maximum) == 2);
    CHECK(!libcocoa_search_field_set_maximum_recents(field, 255));
    CHECK(!libcocoa_search_field_set_maximum_recents(field, -2));
    CHECK(get_number((id)field, maximum) == 2);
    CHECK(libcocoa_search_field_set_maximum_recents(field, 0));
    CHECK(get_number((id)field, maximum) == 0);
    CHECK(libcocoa_search_field_set_maximum_recents(field, -1));
    CHECK(get_number((id)field, maximum) == 10);

    SearchResult result = {0};
    CHECK(libcocoa_search_field_set_callback(field, searched, &result));
    NSControl_setStringValue((id)field, NSString_stringWithUTF8String("検索 🍐"));
    CHECK(send_action((id)field));
    CHECK(result.calls == 1 && strcmp(result.query, "検索 🍐") == 0);
    NSControl_setStringValue((id)field, NSString_stringWithUTF8String(""));
    CHECK(send_action((id)field));
    CHECK(result.calls == 2 && result.query[0] == '\0');
    CHECK(libcocoa_search_field_set_callback(field, NULL, NULL));
    CHECK(send_action((id)field) && result.calls == 2);
    libcocoa_release(field);
    NSAutoreleasePool_drain(pool);
    return EXIT_SUCCESS;
}
