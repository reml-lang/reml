#include "libcocoa/file_drop.h"
#include "libcocoa/common/types.h"
#include "libcocoa/pasteboard.h"

#include <string.h>

enum { DragOperationNone = 0, DragOperationCopy = 1 };

typedef struct {
    libcocoa_file_drop_callback callback;
    void *context;
} DropRegistration;

static char registration_key;

static libcocoa_ref file_pasteboard_for_drop(id view, id dragging)
{
    if (!objc_getAssociatedObject(view, &registration_key)) {
        return NULL;
    }
    NSUInteger operations = ((NSUInteger (*)(id, SEL))objc_msgSend)(
        dragging, sel_registerName("draggingSourceOperationMask"));
    if (!(operations & DragOperationCopy)) {
        return NULL;
    }
    libcocoa_ref board = (libcocoa_ref)((id (*)(id, SEL))objc_msgSend)(
        dragging, sel_registerName("draggingPasteboard"));
    return libcocoa_array_contains(libcocoa_pasteboard_types(board), libcocoa_pasteboard_file_url_type())
        ? board : NULL;
}

static NSUInteger drag_operation(id view, SEL command, id dragging)
{
    (void)command;
    return file_pasteboard_for_drop(view, dragging) ? DragOperationCopy : DragOperationNone;
}

static BOOL prepare_drop(id view, SEL command, id dragging)
{
    (void)command;
    return file_pasteboard_for_drop(view, dragging) != NULL;
}

static BOOL perform_drop(id view, SEL command, id dragging)
{
    (void)command;
    libcocoa_ref urls = libcocoa_pasteboard_read_file_urls(file_pasteboard_for_drop(view, dragging));
    if (!libcocoa_array_count(urls)) {
        return NO;
    }

    libcocoa_ref data = (libcocoa_ref)objc_getAssociatedObject(view, &registration_key);
    size_t size;
    const void *bytes = libcocoa_data_bytes(data, &size);
    DropRegistration registration;
    if (size != sizeof(registration)) {
        return NO;
    }
    memcpy(&registration, bytes, size);
    return registration.callback(registration.context, urls);
}

static Class file_drop_view_class(void)
{
    static Class cls;
    if (cls) {
        return cls;
    }
    Class candidate = objc_allocateClassPair(objc_getClass("NSView"), "LibcocoaFileDropView", 0);
    if (!candidate) {
        return Nil;
    }
    const char *bool_method = OBJC_BOOL_IS_BOOL ? "B@:@" : "c@:@";
    if (!class_addMethod(candidate, sel_registerName("draggingEntered:"), (IMP)drag_operation, "Q@:@") ||
        !class_addMethod(candidate, sel_registerName("draggingUpdated:"), (IMP)drag_operation, "Q@:@") ||
        !class_addMethod(candidate, sel_registerName("prepareForDragOperation:"), (IMP)prepare_drop, bool_method) ||
        !class_addMethod(candidate, sel_registerName("performDragOperation:"), (IMP)perform_drop, bool_method)) {
        objc_disposeClassPair(candidate);
        return Nil;
    }
    objc_registerClassPair(candidate);
    cls = candidate;
    return cls;
}

libcocoa_ref libcocoa_file_drop_view_create(void)
{
    id view = ((id (*)(Class, SEL))objc_msgSend)(file_drop_view_class(), sel_registerName("alloc"));
    return (libcocoa_ref)((id (*)(id, SEL, CGRect))objc_msgSend)(
        view, sel_registerName("initWithFrame:"), CGRectZero);
}

bool libcocoa_file_drop_view_set_callback(libcocoa_ref view, libcocoa_file_drop_callback callback, void *context)
{
    if (!((BOOL (*)(id, SEL, Class))objc_msgSend)((id)view,
        sel_registerName("isKindOfClass:"), file_drop_view_class())) {
        return false;
    }
    if (!callback) {
        objc_setAssociatedObject((id)view, &registration_key, nil, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
        ((void (*)(id, SEL))objc_msgSend)((id)view, sel_registerName("unregisterDraggedTypes"));
        return true;
    }

    libcocoa_ref type = libcocoa_pasteboard_file_url_type();
    libcocoa_ref types = type ? libcocoa_array_create(&type, 1) : NULL;
    DropRegistration registration = {callback, context};
    libcocoa_ref data = libcocoa_data_create(&registration, sizeof(registration));
    if (!types || !data) {
        return false;
    }
    objc_setAssociatedObject((id)view, &registration_key, (id)data, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    ((void (*)(id, SEL, id))objc_msgSend)((id)view, sel_registerName("registerForDraggedTypes:"), (id)types);
    return true;
}
