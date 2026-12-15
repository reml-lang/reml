#include <libcocoa/file_drop.h>
#include <libcocoa/libcocoa.h>
#include <libcocoa/pasteboard.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

enum { Copy = 1, Move = 16 };

static libcocoa_ref pasteboard;
static NSUInteger operations = Copy;

static id drag_pasteboard(id object, SEL command)
{
    (void)object;
    (void)command;
    return (id)pasteboard;
}

static NSUInteger drag_operations(id object, SEL command)
{
    (void)object;
    (void)command;
    return operations;
}

typedef struct {
    libcocoa_ref view;
    libcocoa_ref received;
    size_t calls;
    bool accept;
} Drop;

static bool receive(void *context, libcocoa_ref urls)
{
    Drop *drop = context;
    libcocoa_release(drop->received);
    drop->received = libcocoa_retain(urls);
    ++drop->calls;
    return drop->accept && libcocoa_file_drop_view_set_callback(drop->view, NULL, NULL);
}

static libcocoa_ref registered_types(libcocoa_ref view)
{
    return (libcocoa_ref)((id (*)(id, SEL))objc_msgSend)((id)view, sel_registerName("registeredDraggedTypes"));
}

static NSUInteger drag_operation(libcocoa_ref view, const char *selector, id dragging)
{
    return ((NSUInteger (*)(id, SEL, id))objc_msgSend)((id)view, sel_registerName(selector), dragging);
}

static bool drop_operation(libcocoa_ref view, const char *selector, id dragging)
{
    return ((BOOL (*)(id, SEL, id))objc_msgSend)((id)view, sel_registerName(selector), dragging);
}

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(NSApplication_sharedApplication());
    libcocoa_ref view = libcocoa_file_drop_view_create();
    pasteboard = libcocoa_pasteboard_unique();
    CHECK(view && pasteboard);
    CHECK(!libcocoa_array_count(registered_types(view)));
    Drop drop = {.view = view};
    CHECK(!libcocoa_file_drop_view_set_callback(NULL, receive, &drop));
    CHECK(libcocoa_file_drop_view_set_callback(view, receive, &drop));
    CHECK(libcocoa_array_contains(registered_types(view), libcocoa_pasteboard_file_url_type()));

    Class drag = objc_allocateClassPair(objc_getClass("NSObject"), "LibcocoaTestFileDrag", 0);
    CHECK(drag);
    CHECK(class_addMethod(drag, sel_registerName("draggingPasteboard"), (IMP)drag_pasteboard, "@@:"));
    CHECK(class_addMethod(drag, sel_registerName("draggingSourceOperationMask"), (IMP)drag_operations, "Q@:"));
    objc_registerClassPair(drag);
    id dragging = ((id (*)(Class, SEL))objc_msgSend)(drag, sel_registerName("new"));
    CHECK(dragging);

    CHECK(libcocoa_pasteboard_write_text(pasteboard, "plain text"));
    CHECK(!drag_operation(view, "draggingEntered:", dragging));
    CHECK(!drop_operation(view, "prepareForDragOperation:", dragging));
    CHECK(!drop_operation(view, "performDragOperation:", dragging));
    CHECK(drop.calls == 0);

    const char *paths[] = {"/tmp/libcocoa-first", "/tmp/libcocoa second"};
    const libcocoa_ref urls[] = {
        libcocoa_url_from_path(libcocoa_string_from_utf8(paths[0])),
        libcocoa_url_from_path(libcocoa_string_from_utf8(paths[1])),
    };
    CHECK(libcocoa_pasteboard_write_file_urls(pasteboard, libcocoa_array_create(urls, 2)));
    operations = Move;
    CHECK(!drag_operation(view, "draggingUpdated:", dragging));
    CHECK(!drop_operation(view, "performDragOperation:", dragging));
    CHECK(drop.calls == 0);
    operations = Copy | Move;
    CHECK(drag_operation(view, "draggingEntered:", dragging) == Copy);
    CHECK(drag_operation(view, "draggingUpdated:", dragging) == Copy);
    CHECK(drop_operation(view, "prepareForDragOperation:", dragging));
    CHECK(!drop_operation(view, "performDragOperation:", dragging));
    CHECK(drop.calls == 1 && libcocoa_array_count(drop.received) == 2);
    for (size_t index = 0; index < 2; ++index) {
        libcocoa_ref url = libcocoa_array_at(drop.received, index);
        CHECK(libcocoa_url_is_file(url));
        const char *path = libcocoa_string_utf8(libcocoa_url_path(url));
        CHECK(path && strcmp(path, paths[index]) == 0);
    }

    drop.accept = true;
    CHECK(drop_operation(view, "performDragOperation:", dragging));
    CHECK(drop.calls == 2 && libcocoa_array_count(drop.received) == 2);
    CHECK(!libcocoa_array_count(registered_types(view)));
    CHECK(!drag_operation(view, "draggingEntered:", dragging));
    CHECK(!drop_operation(view, "performDragOperation:", dragging));
    CHECK(drop.calls == 2);

    libcocoa_release((libcocoa_ref)dragging);
    libcocoa_release(drop.received);
    libcocoa_pasteboard_release_globally(pasteboard);
    libcocoa_release(view);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
